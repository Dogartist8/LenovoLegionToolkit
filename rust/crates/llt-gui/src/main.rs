#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod worker;

use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, Button, ComboBox, Grid, ProgressBar, RichText, ScrollArea, Ui};
use llt_core::{battery::Battery, machine::Machine, rgb, sensors::Reading};
use worker::{Event, FeatureRow, Request};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 620.0])
            .with_min_inner_size([560.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Lenovo Legion Toolkit (Rust)",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Dashboard,
    Keyboard,
    Battery,
    About,
}

struct App {
    requests: Sender<Request>,
    events: Receiver<Event>,
    page: Page,
    machine: Option<Machine>,
    features: Vec<FeatureRow>,
    sensors: Option<Reading>,
    battery: Option<Battery>,
    rgb: Option<rgb::State>,
    keyboard_app_running: bool,
    needs_admin: bool,
    error: Option<String>,
    /// A change is being applied; controls are disabled until the worker reports back.
    busy: bool,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let (requests, request_rx) = channel();
        let (event_tx, events) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            worker::run(&request_rx, &event_tx, || ctx.request_repaint());
        });
        Self {
            requests,
            events,
            page: Page::Dashboard,
            machine: None,
            features: Vec::new(),
            sensors: None,
            battery: None,
            rgb: None,
            keyboard_app_running: false,
            needs_admin: false,
            error: None,
            busy: false,
        }
    }

    fn receive(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Machine(m) => self.machine = Some(m),
                Event::Rgb(s) => self.rgb = s,
                Event::Features(f) => self.features = f,
                Event::Sensors(s) => self.sensors = Some(s),
                Event::Battery(b) => self.battery = b,
                Event::KeyboardAppRunning(r) => self.keyboard_app_running = r,
                Event::NeedsAdmin => self.needs_admin = true,
                Event::Error(e) => self.error = Some(e),
                Event::Done => self.busy = false,
            }
        }
    }

    fn send(&mut self, request: Request) {
        self.error = None;
        self.busy = self.requests.send(request).is_ok();
    }

    fn banners(&mut self, ui: &mut Ui) {
        if self.needs_admin {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Lenovo's hardware controls need administrator rights.",
                );
                if ui.button("Restart as administrator").clicked() {
                    match restart_elevated() {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            });
        }
        let mut dismissed = false;
        if let Some(error) = &self.error {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(ui.visuals().error_fg_color, error);
                dismissed = ui.small_button("Dismiss").clicked();
            });
        }
        if dismissed {
            self.error = None;
        }
    }

    fn dashboard(&mut self, ui: &mut Ui) {
        if let Some(s) = &self.sensors {
            ui.heading("Sensors");
            Grid::new("sensors")
                .num_columns(2)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for (name, value) in [
                        ("CPU", s.cpu_temperature),
                        ("GPU", s.gpu_temperature),
                        ("Motherboard", s.motherboard_temperature),
                    ] {
                        if let Some(v) = value {
                            ui.label(name);
                            ui.label(format!("{v} °C"));
                            ui.end_row();
                        }
                    }
                    for fan in &s.fans {
                        let Some(rpm) = fan.rpm else { continue };
                        ui.label(&fan.name);
                        match fan.max_rpm {
                            Some(max) if max > 0 => ui.add(
                                ProgressBar::new(rpm as f32 / max as f32)
                                    .desired_width(200.0)
                                    .text(format!("{rpm} rpm")),
                            ),
                            _ => ui.label(format!("{rpm} rpm")),
                        };
                        ui.end_row();
                    }
                });
            ui.add_space(16.0);
        }

        ui.heading("Controls");
        if self.features.is_empty() {
            ui.weak(if self.needs_admin {
                "Not available without administrator rights."
            } else {
                "Loading..."
            });
            return;
        }
        let mut request = None;
        for row in &self.features {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 220.0);
                    ui.label(RichText::new(row.feature.title).strong());
                    ui.weak(row.feature.description);
                });
                let current = row.current.map_or("Unknown", |s| s.label);
                ui.add_enabled_ui(!self.busy && !row.feature.is_read_only(), |ui| {
                    ComboBox::from_id_salt(row.feature.name)
                        .width(200.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for state in &row.states {
                                let selected = row.current == Some(*state);
                                if ui.selectable_label(selected, state.label).clicked() && !selected
                                {
                                    request = Some(Request::SetFeature(row.feature, state.name));
                                }
                            }
                        });
                });
            });
            ui.separator();
        }
        if let Some(request) = request {
            self.send(request);
        }
    }

    fn keyboard(&mut self, ui: &mut Ui) {
        ui.heading("Presets");
        let mut request = None;
        if let Some(state) = &mut self.rgb {
            ui.add_enabled_ui(!self.busy, |ui| request = rgb_editor(ui, state));
            if self.keyboard_app_running {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "The effects app is running and may overwrite these colors.",
                );
            }
        } else {
            ui.weak("No 4-zone RGB keyboard found.");
        }

        ui.add_space(16.0);
        ui.heading("Effects");
        ui.label(
            "Ambient light, ripple, disco, swipe and custom effects from L5P-Keyboard-RGB by 4JX.",
        );
        let label = if self.keyboard_app_running {
            "Effects app is running"
        } else {
            "Open effects app"
        };
        if ui
            .add_enabled(!self.keyboard_app_running && !self.busy, Button::new(label))
            .clicked()
        {
            request = Some(Request::LaunchKeyboardApp);
        }
        if let Some(request) = request {
            self.send(request);
        }
    }

    fn battery(&self, ui: &mut Ui) {
        ui.heading("Battery");
        let Some(b) = &self.battery else {
            ui.weak("No battery found.");
            return;
        };
        ui.add(ProgressBar::new(f32::from(b.percent) / 100.0).text(format!("{}%", b.percent)));
        ui.add_space(8.0);
        let wh = |mwh: u32| format!("{:.1} Wh", f64::from(mwh) / 1000.0);
        let mut rows = vec![(
            "Power",
            if b.on_ac { "Plugged in" } else { "On battery" }.to_owned(),
        )];
        if let Some(rate) = b.rate_mw {
            rows.push(("Rate", format!("{:.1} W", f64::from(rate) / 1000.0)));
        }
        rows.push(("Current charge", wh(b.charge_mwh)));
        rows.push(("Full charge", wh(b.full_charge_mwh)));
        rows.push(("Design capacity", wh(b.design_mwh)));
        if let Some(h) = b.health() {
            rows.push(("Health", format!("{h:.1}%")));
        }
        rows.push(("Cycles", b.cycles.to_string()));
        if let Some(t) = b.temperature_c {
            rows.push(("Temperature", format!("{t:.1} °C")));
        }
        if let Some((y, m, d)) = b.manufactured {
            rows.push(("Manufactured", format!("{y}-{m:02}-{d:02}")));
        }
        table(ui, "battery", &rows);
    }

    fn about(&self, ui: &mut Ui) {
        ui.heading("About");
        ui.label(format!(
            "Lenovo Legion Toolkit, Rust port {}",
            env!("CARGO_PKG_VERSION")
        ));
        ui.add_space(8.0);
        if let Some(m) = &self.machine {
            table(
                ui,
                "machine",
                &[
                    ("Vendor", m.vendor.clone()),
                    ("Model", m.model.clone()),
                    ("Machine type", m.machine_type.clone()),
                    ("BIOS", m.bios.clone()),
                ],
            );
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(130.0)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                for (page, name) in [
                    (Page::Dashboard, "Dashboard"),
                    (Page::Keyboard, "Keyboard"),
                    (Page::Battery, "Battery"),
                    (Page::About, "About"),
                ] {
                    ui.selectable_value(&mut self.page, page, RichText::new(name).size(15.0));
                    ui.add_space(4.0);
                }
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            self.banners(ui);
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| match self.page {
                    Page::Dashboard => self.dashboard(ui),
                    Page::Keyboard => self.keyboard(ui),
                    Page::Battery => self.battery(ui),
                    Page::About => self.about(ui),
                });
        });
    }
}

fn table(ui: &mut Ui, id: &str, rows: &[(&str, String)]) {
    Grid::new(id)
        .num_columns(2)
        .spacing([24.0, 6.0])
        .show(ui, |ui| {
            for (name, value) in rows {
                ui.label(*name);
                ui.label(value);
                ui.end_row();
            }
        });
}

/// Choosing a preset applies it at once; editing one waits for "Apply".
fn rgb_editor(ui: &mut Ui, state: &mut rgb::State) -> Option<Request> {
    let mut apply = false;
    ui.horizontal(|ui| {
        for preset in rgb::Preset::ALL {
            let name = match preset.number() {
                0 => "Off".to_owned(),
                n => format!("Preset {n}"),
            };
            apply |= ui
                .selectable_value(&mut state.selected_preset, preset, name)
                .changed();
        }
    });
    if state.selected_preset != rgb::Preset::Off {
        let d = state.presets.entry(state.selected_preset).or_default();
        Grid::new("rgb")
            .num_columns(2)
            .spacing([24.0, 8.0])
            .show(ui, |ui| {
                ui.label("Effect");
                let current = rgb::Effect::ALL
                    .iter()
                    .find(|(e, _)| *e == d.effect)
                    .map_or("", |(_, n)| n);
                ComboBox::from_id_salt("effect")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (effect, name) in rgb::Effect::ALL {
                            ui.selectable_value(&mut d.effect, effect, name);
                        }
                    });
                ui.end_row();

                ui.label("Brightness");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.brightness, rgb::Brightness::Low, "Low");
                    ui.selectable_value(&mut d.brightness, rgb::Brightness::High, "High");
                });
                ui.end_row();

                if d.effect != rgb::Effect::Static {
                    ui.label("Speed");
                    ui.horizontal(|ui| {
                        for speed in rgb::Speed::ALL {
                            ui.selectable_value(&mut d.speed, speed, format!("{speed:?}"));
                        }
                    });
                    ui.end_row();
                }
                if d.effect.has_colors() {
                    ui.label("Zones, left to right");
                    ui.horizontal(|ui| {
                        for zone in d.zones_mut() {
                            let mut color = [zone.r, zone.g, zone.b];
                            if ui.color_edit_button_srgb(&mut color).changed() {
                                [zone.r, zone.g, zone.b] = color;
                            }
                        }
                    });
                    ui.end_row();
                }
            });
        apply |= ui.button("Apply").clicked();
    }
    apply.then(|| Request::ApplyRgb(state.clone()))
}

fn restart_elevated() -> std::io::Result<()> {
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let exe = HSTRING::from(std::env::current_exe()?.as_path());
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            &exe,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values above 32 mean success.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(std::io::Error::other("could not restart as administrator"))
    }
}
