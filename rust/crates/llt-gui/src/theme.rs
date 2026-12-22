//! Colors, fonts and spacing.

use std::{collections::BTreeMap, sync::Arc};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Style,
    TextStyle, Theme, Ui, Visuals,
};

pub struct Palette {
    pub background: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub border: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Filled controls; readable under white text.
    pub accent: Color32,
    /// Accent for lines and icons on a card.
    pub accent_line: Color32,
    pub good: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

static DARK: Palette = Palette {
    background: Color32::from_rgb(0x12, 0x14, 0x19),
    sidebar: Color32::from_rgb(0x0C, 0x0E, 0x12),
    card: Color32::from_rgb(0x1B, 0x1E, 0x26),
    border: Color32::from_rgb(0x2A, 0x2F, 0x3A),
    control: Color32::from_rgb(0x28, 0x2D, 0x38),
    control_hover: Color32::from_rgb(0x34, 0x3A, 0x48),
    text: Color32::from_rgb(0xE9, 0xEB, 0xF0),
    muted: Color32::from_rgb(0x9D, 0xA4, 0xB4),
    accent: Color32::from_rgb(0x2F, 0x6F, 0xEB),
    accent_line: Color32::from_rgb(0x5B, 0x96, 0xFF),
    good: Color32::from_rgb(0x3F, 0xC3, 0x80),
    warning: Color32::from_rgb(0xF2, 0xB1, 0x3C),
    danger: Color32::from_rgb(0xF2, 0x6B, 0x6B),
};

static LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xF4, 0xF5, 0xF8),
    sidebar: Color32::from_rgb(0xE9, 0xEB, 0xF1),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    border: Color32::from_rgb(0xDB, 0xDF, 0xE7),
    control: Color32::from_rgb(0xE8, 0xEB, 0xF1),
    control_hover: Color32::from_rgb(0xDA, 0xDE, 0xE8),
    text: Color32::from_rgb(0x1A, 0x1D, 0x24),
    muted: Color32::from_rgb(0x59, 0x60, 0x70),
    accent: Color32::from_rgb(0x25, 0x63, 0xEB),
    accent_line: Color32::from_rgb(0x25, 0x63, 0xEB),
    good: Color32::from_rgb(0x1B, 0x7F, 0x4B),
    warning: Color32::from_rgb(0x96, 0x5A, 0x00),
    danger: Color32::from_rgb(0xC0, 0x2B, 0x2B),
};

pub fn palette(ui: &Ui) -> &'static Palette {
    palette_for(ui.visuals().dark_mode)
}

pub fn palette_for(dark: bool) -> &'static Palette {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

/// Glyphs in the icon fonts that ship with Windows.
pub mod icon {
    pub const HOME: &str = "\u{E80F}";
    pub const KEYBOARD: &str = "\u{E765}";
    pub const BATTERY: &str = "\u{E83F}";
    pub const INFO: &str = "\u{E946}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const WARNING: &str = "\u{E7BA}";
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Follows the Windows light or dark setting.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_style_of(Theme::Dark, style(&DARK, Visuals::dark()));
    ctx.set_style_of(Theme::Light, style(&LIGHT, Visuals::light()));
}

/// Uses the fonts installed with Windows, and egui's own where one is missing.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let directory = std::env::var_os("WINDIR")
        .map_or_else(|| "C:\\Windows".into(), std::path::PathBuf::from)
        .join("Fonts");
    for (family, files) in [
        (FontFamily::Proportional, &["segoeui.ttf"][..]),
        (
            FontFamily::Name("semibold".into()),
            &["seguisb.ttf", "segoeui.ttf"],
        ),
        (
            FontFamily::Name("icons".into()),
            &["SegoeIcons.ttf", "segmdl2.ttf"],
        ),
    ] {
        let mut names = Vec::new();
        for file in files {
            if let Ok(bytes) = std::fs::read(directory.join(file)) {
                fonts
                    .font_data
                    .insert((*file).to_owned(), Arc::new(FontData::from_owned(bytes)));
                names.push((*file).to_owned());
                break;
            }
        }
        names.extend(fallback.iter().cloned());
        fonts.families.insert(family, names);
    }
    fonts
}

fn style(p: &Palette, mut visuals: Visuals) -> Style {
    let radius = CornerRadius::same(6);
    visuals.panel_fill = p.background;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.extreme_bg_color = p.control;
    visuals.override_text_color = None;
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.hyperlink_color = p.accent_line;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.danger;
    let w = &mut visuals.widgets;
    for (widget, fill) in [
        (&mut w.noninteractive, p.card),
        (&mut w.inactive, p.control),
        (&mut w.hovered, p.control_hover),
        (&mut w.active, p.control_hover),
        (&mut w.open, p.control_hover),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(1.0_f32, p.text);
        widget.corner_radius = radius;
        widget.expansion = 0.0;
    }
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    // Shows which control has keyboard focus.
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.accent_line);

    let mut style = Style {
        visuals,
        text_styles: BTreeMap::from([
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Heading, semibold(24.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]),
        ..Style::default()
    };
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style
}
