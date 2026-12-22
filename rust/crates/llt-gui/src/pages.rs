//! The contents of each page. Pages only draw and return what the user asked for.

use eframe::egui::{vec2, Align, Color32, ComboBox, Layout, RichText, Ui};
use llt_core::{battery::Battery, machine::Machine, sensors::Reading};

use crate::{
    theme::{palette, semibold},
    widgets::{card, card_title, choice_tile, facts, meter, muted, ring, segmented, toggle},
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
                    "Extreme" | "GodMode" => Color32::from_rgb(0xB0, 0x5C, 0xFF),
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
