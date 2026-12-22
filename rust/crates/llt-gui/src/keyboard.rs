//! The Keyboard page: the preset list, the editor for the selected preset, and its options.

use eframe::egui::{
    self, lerp, pos2, vec2, Align, Color32, ComboBox, DragValue, Layout, Rect, RichText, Sense,
    TextEdit, Ui, WidgetInfo, WidgetType,
};
use llt_core::{
    effects::{Effect, Kind, Step},
    feature::State,
    l5p,
    lighting::{power_mode_color, Lighting, Preset},
    rgb,
};

use crate::{
    theme::palette,
    widgets::{card, card_title, muted, preset_tile, segmented, toggle},
};

pub struct Status {
    /// Current colors of the running effect.
    pub effect: Option<[rgb::Color; 4]>,
    pub power_mode: Option<&'static State>,
    pub has_temperature: bool,
    /// The separate L5P app is open.
    pub app_running: bool,
}

/// What a menu asked for that the page cannot do by itself.
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    ImportFile,
    ImportL5p,
    Export,
}

/// Edits `lighting` in place; the caller compares it to know whether something changed.
pub fn page(ui: &mut Ui, lighting: Option<&mut Lighting>, status: &Status) -> Option<Action> {
    let Some(lighting) = lighting else {
        card(ui, |ui| {
            card_title(ui, "Backlight");
            muted(ui, "No 4-zone RGB keyboard found.");
        });
        return None;
    };
    let mut action = None;
    if status.app_running {
        let warning = palette(ui).warning;
        card(ui, |ui| {
            ui.colored_label(
                warning,
                "L5P-Keyboard-RGB is open and controls the keyboard. Close it to use this page.",
            );
        });
    }
    card(ui, |ui| action = preset_list(ui, lighting));
    let power = status.power_mode.and_then(|m| power_mode_color(m.name));
    let match_color = lighting.power_color(power);
    card(ui, |ui| {
        action = preset_editor(ui, lighting, status, match_color).or(action);
    });
    card(ui, |ui| {
        match_power_mode(ui, lighting, status);
        ui.separator();
        let about = "Hold the Windows key and press right Alt, while this app is open.";
        option_row(ui, "Shortcut for the next preset", about, |ui| {
            if toggle(ui, lighting.shortcut, "Shortcut for the next preset") {
                lighting.shortcut = !lighting.shortcut;
            }
        });
    });
    action
}

fn preset_list(ui: &mut Ui, lighting: &mut Lighting) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        card_title(ui, "Presets");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.menu_button("Add preset", |ui| {
                ui.set_min_width(210.0);
                if ui.button("New preset").clicked() {
                    lighting.add([Preset {
                        name: format!("Preset {}", lighting.presets.len() + 1),
                        ..Default::default()
                    }]);
                    ui.close_menu();
                }
                let current = lighting.current().cloned();
                let copy = egui::Button::new("Copy of this preset");
                if ui.add_enabled(current.is_some(), copy).clicked() {
                    lighting.add(current);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("From an L5P file...").clicked() {
                    action = Some(Action::ImportFile);
                    ui.close_menu();
                }
                let found = l5p::settings_file().is_some();
                let button = egui::Button::new("Everything saved in L5P");
                if ui
                    .add_enabled(found, button)
                    .on_disabled_hover_text("Nothing found. Close the L5P app first, so it saves.")
                    .clicked()
                {
                    action = Some(Action::ImportL5p);
                    ui.close_menu();
                }
            });
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if preset_tile(ui, "Off", &[], lighting.selected.is_none()) {
            lighting.selected = None;
        }
        for i in 0..lighting.presets.len() {
            let preset = &lighting.presets[i];
            let colors = swatch(&preset.effect);
            if preset_tile(ui, &preset.name, &colors, lighting.selected == Some(i)) {
                lighting.selected = Some(i);
            }
        }
    });
    action
}

/// Colors that stand for an effect in the list.
fn swatch(effect: &Effect) -> Vec<Color32> {
    if effect.kind.has_colors() {
        return effect.colors.map(screen_color).to_vec();
    }
    match effect.kind {
        Kind::Custom => {
            let first = effect.steps.iter().map(|s| s.colors);
            let bright = first.max_by_key(|c| c.iter().map(|c| c.r.max(c.g).max(c.b)).max());
            bright.map_or(vec![], |c| c.map(screen_color).to_vec())
        }
        Kind::Temperature => vec![
            Color32::from_rgb(0, 200, 0),
            Color32::from_rgb(220, 200, 0),
            Color32::from_rgb(220, 0, 0),
        ],
        Kind::AmbientLight => vec![Color32::from_gray(150)],
        _ => (0..8).map(|i| hue(i as f32 / 8.0)).collect(),
    }
}

fn preset_editor(
    ui: &mut Ui,
    lighting: &mut Lighting,
    status: &Status,
    match_color: Option<rgb::Color>,
) -> Option<Action> {
    let mut action = None;
    if lighting.current().is_some() {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                action = preset_menu(ui, lighting);
                if let Some(preset) = lighting.current_mut() {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(
                            TextEdit::singleline(&mut preset.name)
                                .hint_text("Name")
                                .char_limit(60)
                                .margin(vec2(10.0, 6.0))
                                .desired_width(240.0),
                        );
                    });
                }
            });
        });
        ui.add_space(6.0);
    }
    let index = lighting.selected;
    let Some(preset) = lighting.current_mut() else {
        keyboard_preview(ui, None, false);
        muted(ui, "The backlight is off. Choose or add a preset.");
        return action;
    };
    // Text fields and lists must not carry their state over to another preset.
    ui.push_id(index, |ui| {
        effect_editor(ui, &mut preset.effect, status, match_color);
    });
    action
}

fn preset_menu(ui: &mut Ui, lighting: &mut Lighting) -> Option<Action> {
    let mut action = None;
    let (index, count) = (lighting.selected.unwrap_or(0), lighting.presets.len());
    ui.menu_button("Preset menu", |ui| {
        ui.set_min_width(190.0);
        if ui
            .add_enabled(index > 0, egui::Button::new("Move earlier"))
            .clicked()
        {
            lighting.move_current(false);
            ui.close_menu();
        }
        if ui
            .add_enabled(index + 1 < count, egui::Button::new("Move later"))
            .clicked()
        {
            lighting.move_current(true);
            ui.close_menu();
        }
        if ui.button("Save as an L5P file...").clicked() {
            action = Some(Action::Export);
            ui.close_menu();
        }
        ui.separator();
        // The second step keeps a slip from losing a preset.
        ui.menu_button("Delete", |ui| {
            let danger = palette(ui).danger;
            if ui
                .button(RichText::new("Delete this preset").color(danger))
                .clicked()
            {
                lighting.remove_current();
                ui.close_menu();
            }
        });
    });
    action
}

fn effect_editor(
    ui: &mut Ui,
    effect: &mut Effect,
    status: &Status,
    match_color: Option<rgb::Color>,
) {
    preview(ui, effect, status, match_color);
    if effect.kind.has_colors() && match_color.is_none() {
        ui.add_space(4.0);
        zone_colors(ui, &mut effect.colors, 56.0);
    }
    ui.add_space(8.0);
    settings_grid(ui, |ui| {
        setting(ui, "Effect", |ui| effect_choice(ui, effect));
        setting(ui, "Brightness", |ui| brightness(ui, effect));
        if effect.kind.has_speed() {
            setting(ui, "Speed", |ui| {
                let max = effect.kind.max_speed();
                effect.speed = effect.speed.clamp(1, max);
                ui.add(egui::Slider::new(&mut effect.speed, 1..=max));
            });
        }
        if effect.kind.has_direction() {
            setting(ui, "Direction", |ui| {
                let options = [(false, "Right".to_owned()), (true, "Left".to_owned())];
                if let Some(to_left) = segmented(ui, options, Some(effect.to_left)) {
                    effect.to_left = to_left;
                }
            });
        }
        if effect.kind.has_style() {
            setting(ui, "Style", |ui| {
                let options = [
                    ((false, false), "Move".to_owned()),
                    ((true, false), "Fill".to_owned()),
                    ((true, true), "Fill, then go dark".to_owned()),
                ];
                let current = (effect.fill, effect.fill && effect.gaps);
                if let Some(chosen) = segmented(ui, options, Some(current)) {
                    (effect.fill, effect.gaps) = chosen;
                }
            });
        }
        if effect.kind == Kind::AmbientLight {
            setting(ui, "Vividness", |ui| {
                percent_slider(ui, &mut effect.vividness, 0);
            });
        }
        if effect.kind == Kind::Custom {
            setting(ui, "Repeat", |ui| {
                if toggle(ui, effect.repeat, "Repeat") {
                    effect.repeat = !effect.repeat;
                }
            });
        }
    });
    if effect.kind == Kind::Custom {
        custom_steps(ui, &mut effect.steps);
    }
    ui.add_space(2.0);
    let about = Kind::ALL.iter().find(|(k, ..)| *k == effect.kind);
    let about = about.map_or("", |(.., about)| about);
    let lifetime = if effect.kind.is_built_in() {
        "Stays on when this app is closed."
    } else {
        "Plays while this app is open, also when minimized."
    };
    muted(ui, format!("{about} {lifetime}"));
    if effect.kind == Kind::Temperature && !status.has_temperature {
        let warning = palette(ui).warning;
        ui.colored_label(warning, "The CPU temperature needs administrator rights.");
    }
}

fn effect_choice(ui: &mut Ui, effect: &mut Effect) {
    let name = Kind::ALL.iter().find(|(k, ..)| *k == effect.kind);
    let mut chosen = effect.kind;
    ComboBox::from_id_salt("effect")
        .width(220.0)
        .height(460.0)
        .selected_text(name.map_or("", |(_, name, _)| name))
        .show_ui(ui, |ui| {
            for built_in in [true, false] {
                muted(
                    ui,
                    if built_in {
                        "Played by the keyboard"
                    } else {
                        "Played by this app"
                    },
                );
                for (kind, name, _) in Kind::ALL {
                    if kind.is_built_in() == built_in {
                        ui.selectable_value(&mut chosen, kind, name);
                    }
                }
            }
        });
    if chosen != effect.kind {
        effect.kind = chosen;
        if chosen == Kind::Custom && effect.steps.is_empty() {
            // Something to look at and change.
            let dark = rgb::Color { r: 0, g: 0, b: 0 };
            effect.steps = [effect.colors, [dark; 4]].map(new_step).to_vec();
        }
    }
}

fn brightness(ui: &mut Ui, effect: &mut Effect) {
    if !matches!(effect.kind, Kind::Smooth | Kind::Wave) {
        percent_slider(ui, &mut effect.percent, 1);
        return;
    }
    // The keyboard makes these colors itself, so they cannot be darkened.
    let levels = [rgb::Brightness::Low, rgb::Brightness::High]
        .map(|b| (b.percent(), format!("{}%", b.percent())));
    let level = rgb::Brightness::for_percent(effect.percent).0.percent();
    if let Some(chosen) = segmented(ui, levels, Some(level)) {
        effect.percent = chosen;
    }
    let other = if effect.kind == Kind::Smooth {
        "Color cycle"
    } else {
        "Smooth wave"
    };
    muted(ui, format!("For other levels, use {other}."));
}

fn new_step(colors: [rgb::Color; 4]) -> Step {
    Step {
        colors,
        fade_ms: 500,
        hold_ms: 500,
    }
}

fn custom_steps(ui: &mut Ui, steps: &mut Vec<Step>) {
    ui.add_space(6.0);
    let mut remove = None;
    let seconds = |ui: &mut Ui, ms: &mut u32| {
        let mut value = f64::from(*ms) / 1000.0;
        let max = f64::from(Step::MAX_MS) / 1000.0;
        let input = DragValue::new(&mut value)
            .speed(0.02)
            .range(0.0..=max)
            .max_decimals(2)
            .suffix(" s");
        if ui.add(input).changed() {
            *ms = (value * 1000.0).round() as u32;
        }
    };
    egui::Grid::new("steps")
        .num_columns(5)
        .spacing(vec2(14.0, 6.0))
        .show(ui, |ui| {
            for title in ["Step", "Zone colors", "Fade for", "Stay for", ""] {
                muted(ui, title);
            }
            ui.end_row();
            for (i, step) in steps.iter_mut().enumerate() {
                ui.label((i + 1).to_string());
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size = vec2(34.0, 24.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for color in &mut step.colors {
                        color_button(ui, color);
                    }
                });
                seconds(ui, &mut step.fade_ms);
                seconds(ui, &mut step.hold_ms);
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        steps.remove(i);
    }
    ui.add_space(2.0);
    if ui.button("Add step").clicked() {
        // Usually the next step is a variation of the last one.
        let white = [rgb::Color {
            r: 255,
            g: 255,
            b: 255,
        }; 4];
        steps.push(steps.last().cloned().unwrap_or_else(|| new_step(white)));
    }
}

fn match_power_mode(ui: &mut Ui, lighting: &mut Lighting, status: &Status) {
    let about = match_description(lighting, status.power_mode);
    option_row(ui, "Match the power button", &about, |ui| {
        let on = lighting.match_power_mode;
        // It can always be switched off, but not on when the mode is unknown.
        ui.add_enabled_ui(on || status.power_mode.is_some(), |ui| {
            if toggle(ui, on, "Match the power button") {
                lighting.match_power_mode = !on;
            }
        });
        if let Some(color) = status.power_mode.and_then(|m| power_mode_color(m.name)) {
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            let border = palette(ui).border;
            ui.painter()
                .circle(rect.center(), 6.0, screen_color(color), (1.0, border));
        }
    });
}

fn match_description(lighting: &Lighting, mode: Option<&State>) -> String {
    let Some(mode) = mode else {
        return "Reading the power mode needs administrator rights.".into();
    };
    if !lighting.match_power_mode {
        return "Blue in Quiet, white in Balance, red in Performance, purple in Custom.".into();
    }
    match lighting.current() {
        None => "The backlight is off. Choose a preset to see the color.".into(),
        Some(p) if p.effect.kind.has_colors() => format!("Using the color for {}.", mode.label),
        Some(_) => {
            "This effect has its own colors. Choose one with zone colors to see the power mode."
                .into()
        }
    }
}

/// A name and description with a control on the right.
fn option_row(ui: &mut Ui, name: &str, about: &str, control: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), 42.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        control(ui);
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(name).size(14.5));
            muted(ui, about);
        });
    });
}

fn settings_grid(ui: &mut Ui, rows: impl FnOnce(&mut Ui)) {
    egui::Grid::new("settings")
        .min_col_width(88.0)
        .show(ui, rows);
}

/// One row of the settings grid.
fn setting(ui: &mut Ui, name: &str, control: impl FnOnce(&mut Ui)) {
    ui.label(name);
    ui.horizontal(control);
    ui.end_row();
}

fn percent_slider(ui: &mut Ui, percent: &mut u8, min: u8) {
    ui.spacing_mut().slider_width = 200.0;
    ui.add(egui::Slider::new(percent, min..=100).suffix("%"));
}

fn screen_color(c: rgb::Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// Returns true when the color was changed.
fn color_button(ui: &mut Ui, color: &mut rgb::Color) -> bool {
    let mut value = [color.r, color.g, color.b];
    let changed = ui.color_edit_button_srgb(&mut value).changed();
    if changed {
        [color.r, color.g, color.b] = value;
    }
    changed
}

fn zone_colors(ui: &mut Ui, zones: &mut [rgb::Color; 4], width: f32) {
    ui.columns(5, |cells| {
        for (i, ui) in cells.iter_mut().enumerate() {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().interact_size = vec2(width, 26.0);
                if let Some(zone) = zones.get_mut(i) {
                    color_button(ui, zone);
                    muted(ui, format!("Zone {}", i + 1));
                } else {
                    let mut all = zones[0];
                    if color_button(ui, &mut all) {
                        *zones = [all; 4];
                    }
                    muted(ui, "All zones");
                }
            });
        }
    });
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

/// A drawing of the keyboard. `lighting` is the brightness and the color at each position, from 0
/// at the left edge to 1 at the right.
fn keyboard_preview(ui: &mut Ui, lighting: Option<(u8, &dyn Fn(f32) -> Color32)>, animated: bool) {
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

    let unlit = Color32::from_rgb(0x22, 0x25, 0x2D);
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
            let color = lighting.map_or(unlit, |(percent, color)| {
                // Eyes see half the light as more than half as bright.
                let level = (f32::from(percent) / 100.0).powf(0.7);
                let lit = Color32::BLACK.lerp_to_gamma(color(position), level);
                // A dark key still shows its own surface.
                let channel = |i: usize| lit[i].max(unlit[i]);
                Color32::from_rgb(channel(0), channel(1), channel(2))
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

/// Shows a running effect as it is, and imitates the keyboard's own effects.
fn preview(ui: &mut Ui, effect: &Effect, status: &Status, match_color: Option<rgb::Color>) {
    if !effect.kind.is_built_in() {
        let shown = status.effect.map(|zones| zones.map(screen_color));
        let color = |position| shown.map_or(Color32::BLACK, |zones| zones[zone_at(position)]);
        keyboard_preview(ui, Some((effect.percent, &color)), true);
        return;
    }
    let zones = match_color
        .map_or(effect.colors, |c| [c; 4])
        .map(screen_color);
    let cycle = cycle(effect.speed, ui.input(|i| i.time));
    let color = |position| key_color(zones, effect.kind, effect.to_left, cycle, position);
    let animated = effect.kind != Kind::Static;
    keyboard_preview(ui, Some((effect.percent, &color)), animated);
}

/// Progress through one round of a built-in effect, 0 to 1. The timing is approximate.
fn cycle(speed: u8, time: f64) -> f32 {
    let seconds = match speed {
        ..=1 => 10.0,
        2 => 7.0,
        3 => 4.0,
        _ => 2.0,
    };
    (time / seconds).fract() as f32
}

fn zone_at(position: f32) -> usize {
    ((position * 4.0) as usize).min(3)
}

fn hue(h: f32) -> Color32 {
    egui::ecolor::Hsva::new(h.rem_euclid(1.0), 0.9, 1.0, 1.0).into()
}

/// `position` runs from 0 at the left edge of the keyboard to 1 at the right.
fn key_color(zones: [Color32; 4], kind: Kind, to_left: bool, cycle: f32, position: f32) -> Color32 {
    let zone = zones[zone_at(position)];
    match kind {
        Kind::Breath => {
            let level = 0.5 - 0.5 * (cycle * std::f32::consts::TAU).cos();
            Color32::BLACK.lerp_to_gamma(zone, lerp(0.1..=1.0, level))
        }
        Kind::Smooth => hue(cycle),
        Kind::Wave if to_left => hue(position + cycle),
        Kind::Wave => hue(position - cycle),
        _ => zone,
    }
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
            let color = key_color(ZONES, Kind::Static, false, 0.0, position);
            assert_eq!(color, ZONES[zone], "at {position}");
        }
    }

    #[test]
    fn waves_move_the_way_they_are_named() {
        let at = |to_left, cycle, position| key_color(ZONES, Kind::Wave, to_left, cycle, position);
        assert_eq!(at(true, 0.0, 0.5), at(true, 0.25, 0.25));
        assert_eq!(at(false, 0.0, 0.25), at(false, 0.25, 0.5));
    }

    #[test]
    fn every_effect_has_a_swatch() {
        for (kind, name, _) in Kind::ALL {
            let steps = vec![new_step(Effect::default().colors)];
            let effect = Effect {
                kind,
                steps,
                ..Default::default()
            };
            assert!(!swatch(&effect).is_empty(), "{name}");
        }
    }
}
