#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(debug_assertions)]
mod demo;
mod pages;
mod theme;
mod widgets;
mod worker;

use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, ScrollArea, Ui};
use llt_core::{battery::Battery, machine::Machine, rgb, sensors::Reading};
use theme::{icon, palette, semibold};
use widgets::{card, muted, navigation_item, primary_button};
use worker::{Event, FeatureRow, Request};

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([940.0, 720.0])
        .with_min_inner_size([720.0, 480.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "Lenovo Legion Toolkit (Rust)",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            #[cfg(debug_assertions)]
            demo::apply_theme(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Dashboard,
    Keyboard,
    Battery,
    About,
}

impl Page {
    const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::Dashboard, icon::HOME, "Dashboard"),
        (Self::Keyboard, icon::KEYBOARD, "Keyboard"),
        (Self::Battery, icon::BATTERY, "Battery"),
        (Self::About, icon::INFO, "About"),
    ];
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
    /// What the keyboard was last set to, and what is being sent to it.
    rgb_applied: Option<rgb::State>,
    rgb_pending: Option<rgb::State>,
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
            let repaint = || ctx.request_repaint();
            #[cfg(debug_assertions)]
            if demo::is_enabled() {
                return demo::run(&request_rx, &event_tx, repaint);
            }
            worker::run(&request_rx, &event_tx, repaint);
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
            rgb_applied: None,
            rgb_pending: None,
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
                Event::Rgb(s) => {
                    self.rgb_applied = s.clone();
                    self.rgb = s;
                }
                Event::Features(f) => self.features = f,
                Event::Sensors(s) => self.sensors = Some(s),
                Event::Battery(b) => self.battery = b,
                Event::KeyboardAppRunning(r) => self.keyboard_app_running = r,
                Event::NeedsAdmin => {
                    self.needs_admin = true;
                    self.rgb_pending = None;
                }
                Event::Error(e) => {
                    self.error = Some(e);
                    self.rgb_pending = None;
                }
                Event::Done => {
                    self.busy = false;
                    // Still set only if the request did not fail.
                    if let Some(state) = self.rgb_pending.take() {
                        self.rgb_applied = Some(state);
                    }
                }
            }
        }
    }

    fn send(&mut self, request: Request) {
        self.error = None;
        if let Request::ApplyRgb(state) = &request {
            self.rgb_pending = Some(state.clone());
        }
        self.busy = self.requests.send(request).is_ok();
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Legion Toolkit").font(semibold(17.0)));
        muted(ui, "Rust port");
        ui.add_space(16.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for (page, glyph, name) in Page::ALL {
            if navigation_item(ui, glyph, name, self.page == page) {
                self.page = page;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            if let Some(b) = &self.battery {
                let source = if b.on_ac { "plugged in" } else { "on battery" };
                muted(ui, format!("{}%, {source}", b.percent));
            }
            if let Some(m) = &self.machine {
                ui.label(&m.model);
            }
        });
    }

    fn banners(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        if self.needs_admin {
            let mut restart = false;
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::icon(ui, icon::SHIELD, p.warning);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        restart = primary_button(ui, "Restart as administrator").clicked();
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label("Some controls and sensors need administrator rights.");
                        });
                    });
                });
            });
            if restart {
                match restart_elevated() {
                    Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
        let mut dismissed = false;
        if let Some(error) = &self.error {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::icon(ui, icon::WARNING, p.danger);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        dismissed = ui.button("Dismiss").clicked();
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(error).wrap());
                        });
                    });
                });
            });
        }
        if dismissed {
            self.error = None;
        }
    }

    fn page(&mut self, ui: &mut Ui) {
        let request = match self.page {
            Page::Dashboard => pages::dashboard(
                ui,
                &self.features,
                self.sensors.as_ref(),
                self.needs_admin,
                self.busy,
            ),
            Page::Keyboard => pages::keyboard(
                ui,
                self.rgb.as_mut(),
                self.rgb_applied.as_ref(),
                self.keyboard_app_running,
                self.busy,
            ),
            Page::Battery => {
                pages::battery(ui, self.battery.as_ref());
                None
            }
            Page::About => {
                pages::about(ui, self.machine.as_ref());
                None
            }
        };
        if let Some(request) = request {
            self.send(request);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        let dark = ctx.style().visuals.dark_mode;
        let p = theme::palette_for(dark);
        egui::SidePanel::left("navigation")
            .resizable(false)
            .exact_width(200.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.sidebar).inner_margin(Margin::same(16)))
            .show(ctx, |ui| self.sidebar(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.background))
            .show(ctx, |ui| {
                // Each page keeps its own scroll position.
                ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin::symmetric(24, 18))
                            .show(ui, |ui| {
                                let title = Page::ALL.iter().find(|(p, ..)| *p == self.page);
                                ui.heading(title.map_or("", |(_, _, name)| name));
                                ui.add_space(8.0);
                                self.banners(ui);
                                self.page(ui);
                            });
                    });
            });
    }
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
