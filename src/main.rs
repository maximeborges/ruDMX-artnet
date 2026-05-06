#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod artnet;
mod udmx;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crossbeam_channel::bounded;
use serde::{Deserialize, Serialize};

pub const DMX_CHANNELS: usize = 512;

/// Returns `$XDG_CONFIG_HOME/rudmx-artnet/config.json`, falling back to
/// `~/.config/rudmx-artnet/config.json` when the env var is not set.
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".config"))
                .unwrap_or_else(|| PathBuf::from("."))
        });
    base.join("rudmx-artnet").join("config.json")
}

pub struct UniverseData {
    pub channels: [u8; DMX_CHANNELS],
    pub last_seen: Option<Instant>,
    pub packet_count: u64,
}

impl Default for UniverseData {
    fn default() -> Self {
        Self {
            channels: [0; DMX_CHANNELS],
            last_seen: None,
            packet_count: 0,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub mappings: Vec<UniverseMapping>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UniverseMapping {
    pub universe: u16,
    pub dongle_path: String,
}

#[derive(Clone, Debug)]
pub struct DongleInfo {
    pub path: String, // stable port path, e.g. "1-1.2"
    pub serial: String,
}

pub struct SharedState {
    pub universes: HashMap<u16, UniverseData>,
    pub config: AppConfig,
    pub dongles: Vec<DongleInfo>,
    pub artnet_status: String,
    pub log: VecDeque<String>,
}

impl SharedState {
    pub fn log(&mut self, msg: String) {
        eprintln!("{msg}");
        if self.log.len() >= 200 {
            self.log.pop_front();
        }
        self.log.push_back(msg);
    }
}

fn load_config() -> AppConfig {
    let path = config_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn main() -> eframe::Result<()> {
    // Ensure config directory exists before loading or saving
    if let Some(dir) = config_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }

    let state = Arc::new(Mutex::new(SharedState {
        universes: HashMap::new(),
        config: load_config(),
        dongles: Vec::new(),
        artnet_status: "Starting…".into(),
        log: VecDeque::new(),
    }));

    let (tx, rx) = bounded::<(u16, Box<[u8; 512]>)>(64);

    artnet::start_listener(Arc::clone(&state), tx);
    udmx::start_sender(Arc::clone(&state), rx);
    udmx::start_hotplug_watcher(Arc::clone(&state));

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_title("uDMX Art-Net Bridge"),
        ..Default::default()
    };

    eframe::run_native(
        "uDMX Art-Net Bridge",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, state)))),
    )
}
