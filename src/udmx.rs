use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::Receiver;
use nusb::transfer::{ControlOut, ControlType, Recipient};
use nusb::{DeviceId, DeviceInfo, Interface, MaybeFuture};

use crate::{DongleInfo, SharedState, UniverseMapping};

pub const UDMX_VID: u16 = 0x16C0;
pub const UDMX_PID: u16 = 0x05DC;

fn port_path(info: &DeviceInfo) -> String {
    let bus = info.bus_id();
    let chain = info.port_chain();
    if chain.is_empty() {
        format!("{}-addr{}", bus, info.device_address())
    } else {
        let chain_str = chain.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(".");
        format!("{bus}-{chain_str}")
    }
}

fn device_to_info(info: &DeviceInfo) -> Option<DongleInfo> {
    if info.vendor_id() != UDMX_VID || info.product_id() != UDMX_PID {
        return None;
    }
    let serial = info.serial_number().unwrap_or("").to_string();
    Some(DongleInfo { path: port_path(info), serial })
}

pub fn enumerate_dongles() -> Vec<DongleInfo> {
    let Ok(devices) = nusb::list_devices().wait() else { return Vec::new() };
    devices.filter_map(|d| device_to_info(&d)).collect()
}

pub fn start_hotplug_watcher(state: Arc<Mutex<SharedState>>) {
    std::thread::Builder::new()
        .name("usb-hotplug".into())
        .spawn(move || {
            let watch = match nusb::watch_devices() {
                Ok(w) => w,
                Err(e) => {
                    state.lock().unwrap().log(format!("USB hotplug error: {e}"));
                    return;
                }
            };
            use futures_lite::prelude::*;
            futures_lite::future::block_on(async move {
                let mut watch = watch;
                // Disconnected events carry only DeviceId, so we keep a local map
                // to resolve the path from when the device was connected.
                // Seed with devices that were already connected at startup.
                let mut id_to_path: HashMap<DeviceId, String> = HashMap::new();
                if let Ok(devices) = nusb::list_devices().wait() {
                    for info in devices {
                        if info.vendor_id() == UDMX_VID && info.product_id() == UDMX_PID {
                            id_to_path.insert(info.id(), port_path(&info));
                        }
                    }
                }
                while let Some(event) = watch.next().await {
                    match event {
                        nusb::hotplug::HotplugEvent::Connected(info) => {
                            let id = info.id();
                            let path = port_path(&info);
                            id_to_path.insert(id, path.clone());
                            let Some(dongle) = device_to_info(&info) else { continue };
                            let mut s = state.lock().unwrap();
                            if !s.dongles.iter().any(|d| d.path == dongle.path) {
                                s.log(format!("uDMX dongle connected: {}", dongle.path));
                                s.dongles.push(dongle);
                            }
                        }
                        nusb::hotplug::HotplugEvent::Disconnected(id) => {
                            let Some(path) = id_to_path.remove(&id) else { continue };
                            let mut s = state.lock().unwrap();
                            if s.dongles.iter().any(|d| d.path == path) {
                                s.log(format!("uDMX dongle disconnected: {path}"));
                                s.dongles.retain(|d| d.path != path);
                            }
                        }
                    }
                }
            });
        })
        .unwrap();
}

fn open_dongle(path: &str) -> Result<Interface, String> {
    let devices = nusb::list_devices().wait().map_err(|e| e.to_string())?;
    for info in devices {
        if info.vendor_id() != UDMX_VID || info.product_id() != UDMX_PID {
            continue;
        }
        if port_path(&info) != path {
            continue;
        }
        let device = info.open().wait().map_err(|e| e.to_string())?;
        let interface = device.claim_interface(0).wait().map_err(|e| e.to_string())?;
        return Ok(interface);
    }
    Err(format!("device {path} not found"))
}

fn write_dmx(interface: &Interface, channels: &[u8; 512]) -> Result<(), String> {
    interface
        .control_out(
            ControlOut {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request: 0x02,
                value: 512,
                index: 0,
                data: channels,
            },
            Duration::from_millis(200),
        )
        .wait()
        .map_err(|e| e.to_string())
}

pub fn start_sender(state: Arc<Mutex<SharedState>>, rx: Receiver<(u16, Box<[u8; 512]>)>) {
    std::thread::Builder::new()
        .name("usb-sender".into())
        .spawn(move || {
            let mut handles: HashMap<String, Interface> = HashMap::new();

            loop {
                let Ok((universe, channels)) = rx.recv() else { break };

                let mappings: Vec<UniverseMapping> = {
                    let s = state.lock().unwrap();
                    s.config
                        .mappings
                        .iter()
                        .filter(|m| m.universe == universe)
                        .cloned()
                        .collect()
                };

                for mapping in &mappings {
                    let path = mapping.dongle_path.clone();

                    if !handles.contains_key(&path) {
                        match open_dongle(&path) {
                            Ok(h) => {
                                handles.insert(path.clone(), h);
                            }
                            Err(e) => {
                                state.lock().unwrap().log(format!("USB open {path}: {e}"));
                                continue;
                            }
                        }
                    }

                    if let Some(interface) = handles.get(&path) {
                        if let Err(e) = write_dmx(interface, &channels) {
                            state.lock().unwrap().log(format!("USB write {path}: {e}"));
                            handles.remove(&path);
                        }
                    }
                }
            }
        })
        .unwrap();
}
