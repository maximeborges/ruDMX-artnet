use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText, ScrollArea, Vec2};

use crate::{DMX_CHANNELS, SharedState, UniverseMapping};

pub struct App {
    pub state: Arc<Mutex<SharedState>>,

    selected_universe: Option<u16>,
    rgb_mode: bool,
    rgb_start: usize,

    new_universe_str: String,
    new_dongle_idx: usize,
    show_log: bool,
    show_display: bool,
    expanded_width: f32,
}

impl App {
    pub fn new(_cc: &eframe::CreationContext, state: Arc<Mutex<SharedState>>) -> Self {
        state.lock().unwrap().dongles = crate::udmx::enumerate_dongles();

        Self {
            state,
            selected_universe: None,
            rgb_mode: false,
            rgb_start: 0,
            new_universe_str: "0".into(),
            new_dongle_idx: 0,
            show_log: false,
            show_display: true,
            expanded_width: 1100.0,
        }
    }

    fn refresh_dongles(&mut self) {
        self.state.lock().unwrap().dongles = crate::udmx::enumerate_dongles();
    }

    fn save_config(&self) {
        let config = self.state.lock().unwrap().config.clone();
        if let Ok(json) = serde_json::to_string_pretty(&config) {
            let _ = std::fs::write(crate::config_path(), json);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));

        // Log strip — always at the very bottom (added first so it claims the lowest slot)
        let mut toggle_log = false;
        egui::TopBottomPanel::bottom("log_strip")
            .exact_height(16.0)
            .resizable(false)
            .show_separator_line(self.show_log)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let resp =
                    ui.allocate_rect(rect, egui::Sense::click())
                        .on_hover_text(if self.show_log {
                            "Hide log"
                        } else {
                            "Show log"
                        });
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, 0.0, ui.visuals().widgets.hovered.bg_fill);
                }
                let color = if resp.hovered() {
                    ui.visuals().widgets.hovered.fg_stroke.color
                } else {
                    ui.visuals().widgets.noninteractive.fg_stroke.color
                };
                // v = log visible (click to collapse down), ^ = log hidden (click to expand up)
                let arrow = if self.show_log { "v" } else { "^" };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    arrow,
                    egui::FontId::proportional(11.0),
                    color,
                );
                if resp.clicked() {
                    toggle_log = true;
                }
            });

        if toggle_log {
            self.show_log = !self.show_log;
        }

        // Log content — stacks above the strip
        if self.show_log {
            egui::TopBottomPanel::bottom("log_content")
                .resizable(true)
                .default_height(140.0)
                .show(ctx, |ui| {
                    ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                        let log: Vec<String> =
                            self.state.lock().unwrap().log.iter().cloned().collect();
                        for msg in &log {
                            ui.label(RichText::new(msg).monospace().size(11.0));
                        }
                    });
                });
        }

        egui::SidePanel::left("config_panel")
            .resizable(true)
            .default_width(240.0)
            .show(ctx, |ui| {
                self.show_config_panel(ui);
            });

        // Display collapse strip — must be added before CentralPanel
        let mut toggle_display = false;
        egui::SidePanel::right("collapse_strip")
            .exact_width(16.0)
            .resizable(false)
            .show_separator_line(self.show_display)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let resp = ui.allocate_rect(rect, egui::Sense::click()).on_hover_text(
                    if self.show_display {
                        "Hide display"
                    } else {
                        "Show display"
                    },
                );
                if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, 0.0, ui.visuals().widgets.hovered.bg_fill);
                }
                let color = if resp.hovered() {
                    ui.visuals().widgets.hovered.fg_stroke.color
                } else {
                    ui.visuals().widgets.noninteractive.fg_stroke.color
                };
                // < = display visible (content is to the left, click to hide)
                // > = display hidden (click to reveal)
                let arrow = if self.show_display { "<" } else { ">" };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    arrow,
                    egui::FontId::proportional(11.0),
                    color,
                );
                if resp.clicked() {
                    toggle_display = true;
                }
            });

        if toggle_display {
            self.show_display = !self.show_display;
            let h = ctx.screen_rect().height();
            if self.show_display {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    self.expanded_width,
                    h,
                )));
            } else {
                self.expanded_width = ctx.screen_rect().width();
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(264.0, h)));
            }
        }

        // CentralPanel must always be last
        if self.show_display {
            egui::CentralPanel::default().show(ctx, |ui| {
                self.show_universe_panel(ui);
            });
        } else {
            egui::CentralPanel::default().show(ctx, |_ui| {});
        }
    }
}

impl App {
    fn show_config_panel(&mut self, ui: &mut egui::Ui) {
        // Status
        let (status, universe_count) = {
            let s = self.state.lock().unwrap();
            (s.artnet_status.clone(), s.universes.len())
        };
        let status_color = if status.starts_with("Listening") {
            Color32::GREEN
        } else {
            Color32::RED
        };
        ui.colored_label(status_color, &status);
        ui.label(format!("Active universes: {universe_count}"));

        ui.separator();

        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("USB Dongles");
            if ui.button("Refresh").clicked() {
                self.refresh_dongles();
            }

            let (dongles, mappings) = {
                let s = self.state.lock().unwrap();
                (s.dongles.clone(), s.config.mappings.clone())
            };

            if dongles.is_empty() {
                ui.weak("No uDMX dongles found");
            } else {
                for d in &dongles {
                    let label = if d.serial.is_empty() {
                        d.path.clone()
                    } else {
                        format!("{} [{}]", d.serial, d.path)
                    };
                    ui.label(label);
                }
            }

            ui.separator();
            ui.heading("Universe -> Dongle");

            let mut remove_idx = None;
            for (i, m) in mappings.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("U{} -> {}", m.universe, m.dongle_path));
                    if ui.small_button("x").clicked() {
                        remove_idx = Some(i);
                    }
                });
            }
            if let Some(idx) = remove_idx {
                self.state.lock().unwrap().config.mappings.remove(idx);
                self.save_config();
            }

            ui.separator();
            ui.label("Add mapping:");
            ui.horizontal(|ui| {
                ui.label("Universe:");
                ui.text_edit_singleline(&mut self.new_universe_str);
            });

            if !dongles.is_empty() {
                let selected_label = dongles
                    .get(self.new_dongle_idx)
                    .map(|d| d.path.clone())
                    .unwrap_or_else(|| "—".into());
                egui::ComboBox::new("dongle_combo", "Dongle")
                    .selected_text(&selected_label)
                    .show_ui(ui, |ui| {
                        for (i, d) in dongles.iter().enumerate() {
                            ui.selectable_value(&mut self.new_dongle_idx, i, &d.path);
                        }
                    });

                if ui.button("Add").clicked() {
                    if let Ok(universe) = self.new_universe_str.trim().parse::<u16>() {
                        if let Some(dongle) = dongles.get(self.new_dongle_idx) {
                            let mapping = UniverseMapping {
                                universe,
                                dongle_path: dongle.path.clone(),
                            };
                            {
                                let mut s = self.state.lock().unwrap();
                                s.config.mappings.retain(|m| m.universe != universe);
                                s.config.mappings.push(mapping);
                            }
                            self.save_config();
                        }
                    }
                }
            } else {
                ui.weak("No dongles available");
            }
        }); // ScrollArea
    }

    fn show_universe_panel(&mut self, ui: &mut egui::Ui) {
        let active_universes: Vec<u16> = {
            let s = self.state.lock().unwrap();
            let mut v: Vec<u16> = s.universes.keys().copied().collect();
            v.sort_unstable();
            v
        };

        if self.selected_universe.is_none() {
            let candidate = {
                let s = self.state.lock().unwrap();
                s.config.mappings.first().map(|m| m.universe)
            }
            .or_else(|| active_universes.first().copied());
            self.selected_universe = candidate;
        }

        ui.horizontal(|ui| {
            ui.label("Universe:");
            egui::ComboBox::new("universe_combo", "")
                .selected_text(
                    self.selected_universe
                        .map(|u| u.to_string())
                        .unwrap_or_else(|| "—".into()),
                )
                .show_ui(ui, |ui| {
                    for &u in &active_universes {
                        ui.selectable_value(&mut self.selected_universe, Some(u), u.to_string());
                    }
                });

            if let Some(universe) = self.selected_universe {
                let last_seen = {
                    let s = self.state.lock().unwrap();
                    s.universes.get(&universe).and_then(|d| d.last_seen)
                };
                let elapsed = last_seen.map(|t| t.elapsed());
                match elapsed {
                    Some(d) if d.as_secs() >= 5 => {
                        let secs = d.as_secs();
                        let text = if secs < 60 {
                            format!("No data since {secs}s ago")
                        } else {
                            format!("No data since {}m{}s ago", secs / 60, secs % 60)
                        };
                        ui.label(RichText::new(text).color(Color32::YELLOW).small());
                    }
                    None => {
                        ui.label(RichText::new("no data").color(Color32::YELLOW).small());
                    }
                    _ => {}
                }
            }

            ui.separator();
            ui.checkbox(&mut self.rgb_mode, "RGB pixels");
            if self.rgb_mode {
                ui.label("Start ch:");
                ui.add(egui::DragValue::new(&mut self.rgb_start).range(0..=509));
            }
        });

        ui.separator();

        let Some(universe) = self.selected_universe else {
            ui.centered_and_justified(|ui| {
                ui.label("No universe selected — waiting for Art-Net packets…");
            });
            return;
        };

        let channels: [u8; 512] = {
            let s = self.state.lock().unwrap();
            s.universes
                .get(&universe)
                .map(|d| d.channels)
                .unwrap_or([0; 512])
        };

        if self.rgb_mode {
            ui.label(
                RichText::new(format!(
                    "RGB strip — {} pixels (ch {}–{})",
                    (DMX_CHANNELS - self.rgb_start) / 3,
                    self.rgb_start + 1,
                    self.rgb_start + ((DMX_CHANNELS - self.rgb_start) / 3) * 3,
                ))
                .small(),
            );
            self.show_rgb_strip(ui, &channels);
            ui.separator();
        }

        self.show_channel_grid(ui, &channels);
    }

    fn show_rgb_strip(&self, ui: &mut egui::Ui, channels: &[u8; 512]) {
        let start = self.rgb_start;
        let pixel_size = 22.0;
        let pixel_count = (DMX_CHANNELS - start) / 3;

        ScrollArea::vertical()
            .id_salt("rgb_scroll")
            .max_height(180.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    for i in 0..pixel_count {
                        let ch = start + i * 3;
                        let r = channels[ch];
                        let g = channels[ch + 1];
                        let b = channels[ch + 2];

                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(pixel_size), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(rect, 2.0, Color32::from_rgb(r, g, b));
                        // border for dark pixels
                        ui.painter().rect_stroke(
                            rect,
                            2.0,
                            egui::Stroke::new(0.5, Color32::from_gray(60)),
                        );
                        resp.on_hover_text(format!(
                            "Pixel {} (ch {}/{}/{})\nR={r} G={g} B={b}",
                            i + 1,
                            ch + 1,
                            ch + 2,
                            ch + 3
                        ));
                    }
                });
            });
    }

    fn show_channel_grid(&self, ui: &mut egui::Ui, channels: &[u8; 512]) {
        const COLS: usize = 16;

        ScrollArea::vertical().id_salt("ch_scroll").show(ui, |ui| {
            egui::Grid::new("ch_grid")
                .min_col_width(56.0)
                .max_col_width(56.0)
                .spacing([1.0, 1.0])
                .show(ui, |ui| {
                    for (i, &val) in channels.iter().enumerate() {
                        let brightness = (val as f32 / 255.0 * 180.0 + 40.0) as u8;
                        let fg = if val > 140 {
                            Color32::BLACK
                        } else {
                            Color32::WHITE
                        };
                        let bg = Color32::from_gray(brightness.saturating_sub(40));

                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(54.0, 18.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 1.0, bg);
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{:3}:{:3}", i + 1, val),
                            egui::FontId::monospace(10.0),
                            fg,
                        );
                        resp.on_hover_text(format!("Channel {} = {val} (0x{val:02X})", i + 1));

                        if (i + 1) % COLS == 0 {
                            ui.end_row();
                        }
                    }
                });
        });
    }
}
