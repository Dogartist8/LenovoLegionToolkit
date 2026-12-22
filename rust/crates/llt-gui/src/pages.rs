//! The contents of each page. Pages only draw and return what the user asked for.

use eframe::egui::{
    self, lerp, pos2, vec2, Align, Color32, ComboBox, Layout, Rect, RichText, Sense, Ui,
    WidgetInfo, WidgetType,
};
use llt_core::{battery::Battery, machine::Machine, rgb, sensors::Reading};

use crate::{
    theme::{palette, semibold},
    widgets::{
        card, card_title, choice_tile, facts, meter, muted, primary_button, ring, segmented, toggle,
    },
    worker::{FeatureRow, Request},
};

const POWER_MODE: &str = "power-mode";

/// Features by the card they appear in. Anything not listed goes under "Other".
const GROUPS: [(&str, &[&str]); 4] = [
    (
        "Battery and charging",
        &["battery", "battery-night-charge", "always-on-usb"],
    ),
    (
        "Keyboard and lights",
        &["fn-lock", "win-key", "ports-backlight"],
    ),
    ("Graphics and display", &["hybrid-mode", "over-drive"]),
    ("Startup", &["instant-boot", "flip-to-start"]),
];

pub fn dashboard(
    ui: &mut Ui,
    features: &[FeatureRow],
    sensors: Option<&Reading>,
    needs_admin: bool,
    busy: bool,
) -> Option<Request> {
    let mut request = None;
    if let Some(row) = features.iter().find(|r| r.feature.name == POWER_MODE) {
        card(ui, |ui| request = power_mode(ui, row, busy));
    }
    if let Some(reading) = sensors {
        sensor_cards(ui, reading);
    }
    if features.is_empty() {
        card(ui, |ui| {
            muted(
                ui,
                if needs_admin {
                    "Restart as administrator to see this laptop's controls."
                } else {
                    "Reading this laptop's controls..."
                },
            );
        });
        return None;
    }

    let listed = |name: &str| name == POWER_MODE || GROUPS.iter().any(|(_, g)| g.contains(&name));
    let mut groups: Vec<(&str, Vec<&FeatureRow>)> = GROUPS
        .iter()
        .map(|(title, names)| {
            let rows = features.iter().filter(|r| names.contains(&r.feature.name));
            (*title, rows.collect())
        })
        .collect();
    let other = features.iter().filter(|r| !listed(r.feature.name));
    groups.push(("Other", other.collect()));

    for (title, rows) in groups.iter().filter(|(_, rows)| !rows.is_empty()) {
        card(ui, |ui| {
            card_title(ui, title);
            for (i, row) in rows.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                request = feature_row(ui, row, busy).or(request.take());
            }
        });
    }
    request
}

fn power_mode(ui: &mut Ui, row: &FeatureRow, busy: bool) -> Option<Request> {
    let p = palette(ui);
    card_title(ui, row.feature.title);
    let mut request = None;
    // Custom mode can be active but not chosen; show it only then.
    let extra = row.current.filter(|c| !row.states.contains(c));
    ui.add_enabled_ui(!busy, |ui| {
        ui.columns(row.states.len() + usize::from(extra.is_some()), |cells| {
            for (ui, state) in cells
                .iter_mut()
                .zip(row.states.iter().copied().chain(extra))
            {
                // The colors of the light in the power button.
                let dot = match state.name {
                    "Quiet" => Color32::from_rgb(0x3D, 0x8B, 0xFF),
                    "Balance" => p.text,
                    "GodMode" => Color32::from_rgb(0xB0, 0x5C, 0xFF),
                    _ => Color32::from_rgb(0xF0, 0x4B, 0x4B),
                };
                let selected = row.current == Some(state);
                if choice_tile(ui, state.label, dot, selected) && !selected {
                    request = Some(Request::SetFeature(row.feature, state.name));
                }
            }
        });
    });
    ui.add_space(2.0);
    muted(ui, row.feature.description);
    request
}

fn sensor_cards(ui: &mut Ui, reading: &Reading) {
    let p = palette(ui);
    let temperatures: Vec<_> = [
        ("CPU", reading.cpu_temperature),
        ("GPU", reading.gpu_temperature),
        ("Board", reading.motherboard_temperature),
    ]
    .into_iter()
    .filter_map(|(name, t)| Some((name, t?)))
    .collect();
    let fans: Vec<_> = reading
        .fans
        .iter()
        .filter_map(|f| Some((f.name.as_str(), f.rpm?, f.max_rpm)))
        .collect();
    if temperatures.is_empty() && fans.is_empty() {
        return;
    }
    card(ui, |ui| {
        card_title(ui, "Temperatures and fans");
        let fan_meters = |ui: &mut Ui| {
            for (name, rpm, max) in &fans {
                let fraction = max.filter(|m| *m > 0).map(|m| *rpm as f32 / m as f32);
                meter(ui, name, &format!("{rpm} rpm"), fraction, p.accent_line);
            }
        };
        let beside = ui.available_width() - temperatures.len() as f32 * 120.0 >= 200.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            for (name, t) in &temperatures {
                let color = match t {
                    ..80 => p.accent_line,
                    80..95 => p.warning,
                    _ => p.danger,
                };
                let value = format!("{t} °C");
                ring(ui, 104.0, *t as f32 / 100.0, color, &value, name);
            }
            if beside {
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    fan_meters(ui);
                });
            }
        });
        if !beside {
            fan_meters(ui);
        }
    });
}

fn feature_row(ui: &mut Ui, row: &FeatureRow, busy: bool) -> Option<Request> {
    let mut chosen = None;
    let size = vec2(ui.available_width(), 42.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        if row.feature.is_read_only() {
            let value = row.current.map_or("Unknown", |s| s.label);
            ui.label(RichText::new(value).font(semibold(14.0)));
        } else {
            ui.add_enabled_ui(!busy, |ui| chosen = feature_control(ui, row));
        }
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(row.feature.title).size(14.5));
            muted(ui, row.feature.description);
        });
    });
    chosen.map(|name| Request::SetFeature(row.feature, name))
}

fn feature_control(ui: &mut Ui, row: &FeatureRow) -> Option<&'static str> {
    // An unknown state must not look like "Off", so it falls through to the list.
    if let (Some(current), [off, on]) = (row.current, &row.states[..]) {
        if (off.name, on.name) == ("Off", "On") {
            let is_on = current == *on;
            return toggle(ui, is_on, row.feature.title).then_some(if is_on {
                off.name
            } else {
                on.name
            });
        }
    }
    let letters: usize = row.states.iter().map(|s| s.label.len()).sum();
    if row.states.len() <= 3 && letters <= 36 {
        let options = row.states.iter().map(|s| (s.name, s.label.to_owned()));
        return segmented(ui, options, row.current.map(|s| s.name));
    }
    let mut chosen = None;
    ComboBox::from_id_salt(row.feature.name)
        .width(220.0)
        .selected_text(row.current.map_or("Unknown", |s| s.label))
        .show_ui(ui, |ui| {
            for state in &row.states {
                let selected = row.current == Some(*state);
                if ui.selectable_label(selected, state.label).clicked() && !selected {
                    chosen = Some(state.name);
                }
            }
        });
    chosen
}

/// `applied` is what the keyboard shows now; `state` is what is being edited.
pub fn keyboard(
    ui: &mut Ui,
    state: Option<&mut rgb::State>,
    applied: Option<&rgb::State>,
    app_running: bool,
    busy: bool,
) -> Option<Request> {
    let mut request = None;
    if let Some(state) = state {
        ui.add_enabled_ui(!busy, |ui| {
            card(ui, |ui| {
                request = rgb_editor(ui, state, applied, app_running)
            });
        });
    } else {
        card(ui, |ui| {
            card_title(ui, "Backlight");
            muted(ui, "No 4-zone RGB keyboard found.");
        });
    }
    card(ui, |ui| {
        card_title(ui, "More effects");
        muted(
            ui,
            "Ambient light, ripple, disco, swipe and custom effects, from L5P-Keyboard-RGB by 4JX.",
        );
        ui.add_space(6.0);
        let label = if app_running {
            "Effects app is running"
        } else {
            "Open effects app"
        };
        if ui
            .add_enabled(!app_running && !busy, egui::Button::new(label))
            .clicked()
        {
            request = Some(Request::LaunchKeyboardApp);
        }
    });
    request
}

/// Choosing a preset applies it at once; editing one waits for "Apply".
fn rgb_editor(
    ui: &mut Ui,
    state: &mut rgb::State,
    applied: Option<&rgb::State>,
    app_running: bool,
) -> Option<Request> {
    let p = palette(ui);
    let mut apply = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Backlight").font(semibold(15.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let presets = rgb::Preset::ALL.map(|preset| {
                let name = match preset.number() {
                    0 => "Off".to_owned(),
                    n => format!("Preset {n}"),
                };
                (preset, name)
            });
            if let Some(preset) = segmented(ui, presets, Some(state.selected_preset)) {
                state.selected_preset = preset;
                apply = true;
            }
        });
    });
    ui.add_space(8.0);

    if state.selected_preset == rgb::Preset::Off {
        keyboard_preview(ui, None);
    } else {
        let d = state.presets.entry(state.selected_preset).or_default();
        keyboard_preview(ui, Some(d));
        if d.effect.has_colors() {
            zone_colors(ui, d);
        }
        ui.add_space(8.0);
        egui::Grid::new("settings")
            .min_col_width(88.0)
            .show(ui, |ui| {
                setting(ui, "Effect", |ui| {
                    let name = |effect| rgb::Effect::ALL.iter().find(|(e, _)| *e == effect);
                    ComboBox::from_id_salt("effect")
                        .width(200.0)
                        .selected_text(name(d.effect).map_or("", |(_, n)| n))
                        .show_ui(ui, |ui| {
                            for (effect, name) in rgb::Effect::ALL {
                                ui.selectable_value(&mut d.effect, effect, name);
                            }
                        });
                });
                setting(ui, "Brightness", |ui| {
                    let options = [
                        (rgb::Brightness::Low, "Low".to_owned()),
                        (rgb::Brightness::High, "High".to_owned()),
                    ];
                    if let Some(b) = segmented(ui, options, Some(d.brightness)) {
                        d.brightness = b;
                    }
                });
                if d.effect != rgb::Effect::Static {
                    setting(ui, "Speed", |ui| {
                        let options = rgb::Speed::ALL.map(|s| (s, format!("{s:?}")));
                        if let Some(s) = segmented(ui, options, Some(d.speed)) {
                            d.speed = s;
                        }
                    });
                }
            });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let changed = applied != Some(&*state);
            // The effects app may have replaced these colors, so they can always be sent again.
            ui.add_enabled_ui(changed || app_running, |ui| {
                apply |= primary_button(ui, "Apply").clicked();
            });
            if changed {
                muted(ui, "Changes are not on the keyboard yet.");
            }
        });
    }
    if app_running {
        ui.add_space(4.0);
        ui.colored_label(
            p.warning,
            "The effects app is running and may replace these colors.",
        );
    }
    apply.then(|| Request::ApplyRgb(state.clone()))
}

/// One row of the settings grid.
fn setting(ui: &mut Ui, name: &str, control: impl FnOnce(&mut Ui)) {
    ui.label(name);
    control(ui);
    ui.end_row();
}

fn zone_colors(ui: &mut Ui, d: &mut rgb::Description) {
    ui.columns(4, |cells| {
        for (i, (ui, zone)) in cells.iter_mut().zip(d.zones_mut()).enumerate() {
            ui.vertical_centered(|ui| {
                let mut color = [zone.r, zone.g, zone.b];
                ui.spacing_mut().interact_size = vec2(56.0, 26.0);
                if ui.color_edit_button_srgb(&mut color).changed() {
                    [zone.r, zone.g, zone.b] = color;
                }
                muted(ui, format!("Zone {}", i + 1));
            });
        }
    });
    if ui.button("Use zone 1 for all").clicked() {
        let first = d.zone1;
        for zone in d.zones_mut() {
            *zone = first;
        }
    }
}

/// Key widths of each row, in keys; every row is 18 keys wide.
const ROWS: [&[f32]; 6] = [
    &[1.0; 18],
    &[
        1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.7, 1.0, 1.0, 1.0, 1.3,
    ],
    &[
        1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.2, 1.0, 1.0, 1.0, 1.3,
    ],
    &[
        1.8, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.9, 1.0, 1.0, 1.0, 1.3,
    ],
    &[
        2.3, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.4, 1.0, 1.0, 1.0, 1.3,
    ],
    &[
        1.2, 1.0, 1.0, 1.2, 5.3, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.3,
    ],
];

/// A drawing of the keyboard lit the way the preset will look.
fn keyboard_preview(ui: &mut Ui, lighting: Option<&mut rgb::Description>) {
    let p = palette(ui);
    let width = ui.available_width().min(720.0);
    let height = width * 0.31;
    let (outer, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, "Keyboard preview"));
    let rect = Rect::from_center_size(outer.center(), vec2(width, height));
    let painter = ui.painter();
    painter.rect_filled(rect, 10, Color32::from_rgb(0x0A, 0x0B, 0x0E));
    let keys = rect.shrink(10.0);
    let (unit, row_height) = (keys.width() / 18.0, keys.height() / 6.0);

    let time = ui.input(|i| i.time);
    let unlit = Color32::from_rgb(0x22, 0x25, 0x2D);
    let animated = lighting
        .as_ref()
        .is_some_and(|d| d.effect != rgb::Effect::Static);
    let light = lighting.map(|d| {
        let zones = d.zones_mut().map(|c| Color32::from_rgb(c.r, c.g, c.b));
        (zones, d.effect, d.speed, d.brightness)
    });
    for (y, row) in ROWS.iter().enumerate() {
        let total: f32 = row.iter().sum();
        let mut x = 0.0;
        for key in *row {
            let key_width = key * 18.0 / total;
            let key_rect = Rect::from_min_size(
                pos2(keys.left() + x * unit, keys.top() + y as f32 * row_height),
                vec2(key_width * unit, row_height),
            )
            .shrink(1.5);
            let position = (x + key_width / 2.0) / 18.0;
            x += key_width;
            let color = light.map_or(unlit, |(zones, effect, speed, brightness)| {
                let level = match brightness {
                    rgb::Brightness::Low => 0.6,
                    rgb::Brightness::High => 1.0,
                };
                unlit.lerp_to_gamma(
                    key_color(zones, effect, cycle(speed, time), position),
                    level,
                )
            });
            painter.rect_filled(key_rect, 3, color);
        }
    }
    painter.rect_stroke(rect, 10, (1.0, p.border), egui::StrokeKind::Inside);
    // No point spending power on an animation nobody is looking at.
    if animated && ui.input(|i| i.focused) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// Progress through one round of an effect, 0 to 1. The timing is approximate.
fn cycle(speed: rgb::Speed, time: f64) -> f32 {
    let seconds = match speed {
        rgb::Speed::Slowest => 10.0,
        rgb::Speed::Slow => 7.0,
        rgb::Speed::Fast => 4.0,
        rgb::Speed::Fastest => 2.0,
    };
    (time / seconds).fract() as f32
}

/// `position` runs from 0 at the left edge of the keyboard to 1 at the right.
fn key_color(zones: [Color32; 4], effect: rgb::Effect, cycle: f32, position: f32) -> Color32 {
    let zone = zones[((position * 4.0) as usize).min(3)];
    let hue = |h: f32| Color32::from(egui::ecolor::Hsva::new(h.rem_euclid(1.0), 0.9, 1.0, 1.0));
    match effect {
        rgb::Effect::Static => zone,
        rgb::Effect::Breath => {
            let level = 0.5 - 0.5 * (cycle * std::f32::consts::TAU).cos();
            Color32::BLACK.lerp_to_gamma(zone, lerp(0.1..=1.0, level))
        }
        rgb::Effect::Smooth => hue(cycle),
        rgb::Effect::WaveRTL => hue(position + cycle),
        rgb::Effect::WaveLTR => hue(position - cycle),
    }
}

pub fn battery(ui: &mut Ui, battery: Option<&Battery>) {
    let p = palette(ui);
    let Some(b) = battery else {
        card(ui, |ui| muted(ui, "No battery found."));
        return;
    };
    let wh = |mwh: u32| format!("{:.1} Wh", f64::from(mwh) / 1000.0);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            let color = match b.percent {
                _ if b.on_ac => p.good,
                0..=10 => p.danger,
                11..=20 => p.warning,
                _ => p.good,
            };
            let fraction = f32::from(b.percent) / 100.0;
            ring(
                ui,
                150.0,
                fraction,
                color,
                &format!("{}%", b.percent),
                "Charge",
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(14.0);
                ui.label(RichText::new(power_status(b)).font(semibold(18.0)));
                muted(
                    ui,
                    format!("{} of {}", wh(b.charge_mwh), wh(b.full_charge_mwh)),
                );
                ui.add_space(12.0);
                if let Some(h) = b.health() {
                    let color = if h < 60.0 { p.warning } else { p.good };
                    let fraction = Some(h as f32 / 100.0);
                    meter(ui, "Battery health", &format!("{h:.1}%"), fraction, color);
                }
            });
        });
    });
    let mut rows = Vec::new();
    if let Some(rate) = b.rate_mw {
        let name = if rate > 0 {
            "Charging power"
        } else {
            "Power draw"
        };
        let watts = f64::from(rate.unsigned_abs()) / 1000.0;
        rows.push((name, format!("{watts:.1} W")));
    }
    rows.push(("Full charge", wh(b.full_charge_mwh)));
    rows.push(("Design capacity", wh(b.design_mwh)));
    rows.push(("Charge cycles", b.cycles.to_string()));
    if let Some(t) = b.temperature_c {
        rows.push(("Temperature", format!("{t:.1} °C")));
    }
    if let Some((y, m, d)) = b.manufactured {
        rows.push(("Manufactured", format!("{y}-{m:02}-{d:02}")));
    }
    card(ui, |ui| {
        card_title(ui, "Details");
        facts(ui, &rows);
    });
}

fn power_status(b: &Battery) -> &'static str {
    match (b.on_ac, b.rate_mw) {
        (true, Some(1..)) => "Charging",
        (true, _) => "Plugged in",
        (false, _) => "On battery",
    }
}

pub fn about(ui: &mut Ui, machine: Option<&Machine>) {
    if let Some(m) = machine {
        card(ui, |ui| {
            card_title(ui, "This laptop");
            facts(
                ui,
                &[
                    ("Model", m.model.clone()),
                    ("Machine type", m.machine_type.clone()),
                    ("BIOS", m.bios.clone()),
                    ("Vendor", m.vendor.clone()),
                ],
            );
        });
    }
    card(ui, |ui| {
        card_title(ui, "Lenovo Legion Toolkit, Rust port");
        muted(ui, format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.add_space(4.0);
        ui.label(
            "The Rust port does not do everything the original app does yet. Features that are \
             missing here, such as fan curves and automation, still work there.",
        );
        ui.add_space(4.0);
        muted(ui, "Keyboard effects: L5P-Keyboard-RGB by 4JX (GPL-3.0).");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONES: [Color32; 4] = [Color32::RED, Color32::GREEN, Color32::BLUE, Color32::WHITE];

    #[test]
    fn keys_take_the_color_of_their_zone() {
        for (position, zone) in [
            (0.0, 0),
            (0.24, 0),
            (0.26, 1),
            (0.6, 2),
            (0.99, 3),
            (1.0, 3),
        ] {
            let color = key_color(ZONES, rgb::Effect::Static, 0.0, position);
            assert_eq!(color, ZONES[zone], "at {position}");
        }
    }

    #[test]
    fn waves_move_the_way_they_are_named() {
        let at = |effect, cycle, position| key_color(ZONES, effect, cycle, position);
        let (rtl, ltr) = (rgb::Effect::WaveRTL, rgb::Effect::WaveLTR);
        assert_eq!(at(rtl, 0.0, 0.5), at(rtl, 0.25, 0.25));
        assert_eq!(at(ltr, 0.0, 0.25), at(ltr, 0.25, 0.5));
    }

    #[test]
    fn status_tells_charging_from_plugged_in() {
        let status = |on_ac, rate_mw| {
            power_status(&Battery {
                on_ac,
                rate_mw,
                ..Default::default()
            })
        };
        assert_eq!(status(true, Some(5000)), "Charging");
        assert_eq!(status(true, Some(0)), "Plugged in");
        assert_eq!(status(true, None), "Plugged in");
        assert_eq!(status(false, Some(-9000)), "On battery");
    }
}
