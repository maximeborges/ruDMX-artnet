use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::Sender;

use crate::SharedState;

const ARTNET_HEADER: &[u8; 8] = b"Art-Net\0";

pub fn parse_artdmx(buf: &[u8]) -> Option<(u16, &[u8])> {
    if buf.len() < 18 { return None; }
    if &buf[..8] != ARTNET_HEADER { return None; }
    // OpCode 0x5000 in little-endian
    if buf[8] != 0x00 || buf[9] != 0x50 { return None; }
    // Byte 14: SubUni (lower 8), byte 15: Net (upper 7)
    let universe = ((buf[15] as u16) << 8) | (buf[14] as u16);
    let length = (((buf[16] as usize) << 8) | buf[17] as usize).min(512);
    if buf.len() < 18 + length { return None; }
    Some((universe, &buf[18..18 + length]))
}

pub fn start_listener(state: Arc<Mutex<SharedState>>, tx: Sender<(u16, Box<[u8; 512]>)>) {
    std::thread::Builder::new()
        .name("artnet-listener".into())
        .spawn(move || {
            let socket = match UdpSocket::bind("0.0.0.0:6454") {
                Ok(s) => {
                    state.lock().unwrap().artnet_status =
                        "Listening on port 6454".into();
                    s
                }
                Err(e) => {
                    state.lock().unwrap().artnet_status =
                        format!("Bind failed: {e}");
                    return;
                }
            };
            socket.set_read_timeout(Some(Duration::from_millis(100))).ok();

            let mut buf = [0u8; 1024];
            loop {
                match socket.recv_from(&mut buf) {
                    Ok((len, _)) => {
                        if let Some((universe, data)) = parse_artdmx(&buf[..len]) {
                            let copy_len = data.len();
                            let mut channels = Box::new([0u8; 512]);
                            channels[..copy_len].copy_from_slice(data);
                            {
                                let mut s = state.lock().unwrap();
                                let entry = s.universes.entry(universe).or_default();
                                entry.channels[..copy_len].copy_from_slice(data);
                                entry.last_seen = Some(std::time::Instant::now());
                                entry.packet_count += 1;
                            }
                            let _ = tx.try_send((universe, channels));
                        }
                    }
                    Err(_) => {}
                }
            }
        })
        .unwrap();
}
