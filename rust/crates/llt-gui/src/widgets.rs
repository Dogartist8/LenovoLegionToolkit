//! Controls that egui does not have.

use std::f32::consts::{PI, TAU};

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Frame, Margin, Response, RichText,
    Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType,
};

use crate::theme::{icons, palette, semibold};

pub const GAP: f32 = 12.0;

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    let result = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner;
    ui.add_space(GAP - ui.spacing().item_spacing.y);
    result
}

pub fn card_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(15.0)));
    ui.add_space(4.0);
}

pub fn muted(ui: &mut Ui, text: impl Into<String>) {
    let color = palette(ui).muted;
    ui.label(RichText::new(text).color(color).size(13.0));
}

pub fn icon(ui: &mut Ui, glyph: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        icons(18.0),
        color,
    );
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let fill = palette(ui).accent;
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(fill))
}

fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(1.0),
            CornerRadius::same(radius),
            Stroke::new(1.5_f32, palette(ui).accent_line),
            StrokeKind::Outside,
        );
    }
}

/// Fades what is drawn by hand when the surrounding controls are disabled.
fn paint_color(ui: &Ui, color: Color32) -> Color32 {
    if ui.is_enabled() {
        color
    } else {
        color.gamma_multiply(0.5)
    }
}

pub fn navigation_item(ui: &mut Ui, glyph: &str, label: &str, selected: bool) -> bool {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    let painter = ui.painter();
    if selected || response.hovered() {
        painter.rect_filled(rect, 8, if selected { p.card } else { p.control });
    }
    if selected {
        let bar =
            egui::Rect::from_center_size(pos2(rect.left() + 2.0, rect.center().y), vec2(3.0, 18.0));
        painter.rect_filled(bar, 2, p.accent_line);
    }
    let color = if selected { p.text } else { p.muted };
    painter.text(
        pos2(rect.left() + 24.0, rect.center().y),
        Align2::CENTER_CENTER,
        glyph,
        icons(16.0),
        if selected { p.accent_line } else { p.muted },
    );
    painter.text(
        pos2(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        color,
    );
    focus_ring(ui, &response, 8);
    response.clicked()
}

/// Returns true when clicked; the caller owns the state.
pub fn toggle(ui: &mut Ui, on: bool, label: &str) -> bool {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), on, label));
    let t = ui.ctx().animate_bool_responsive(response.id, on);
    let off = if response.hovered() {
        p.control_hover
    } else {
        p.control
    };
    let track = paint_color(ui, off.lerp_to_gamma(p.accent, t));
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    let knob = paint_color(ui, p.muted.lerp_to_gamma(Color32::WHITE, t));
    ui.painter().rect(
        rect,
        11,
        track,
        Stroke::new(1.0_f32, p.border.lerp_to_gamma(p.accent, t)),
        StrokeKind::Inside,
    );
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 7.0, knob);
    focus_ring(ui, &response, 12);
    response.clicked()
}

/// A row of choices with one selected. Returns a choice that was clicked and is not yet current.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    options: impl IntoIterator<Item = (T, String)>,
    current: Option<T>,
) -> Option<T> {
    const PADDING: f32 = 3.0;
    let p = palette(ui);
    let segments: Vec<_> = options
        .into_iter()
        .map(|(value, label)| {
            let selected = current == Some(value);
            let color = if selected { Color32::WHITE } else { p.text };
            let galley = ui.painter().layout_no_wrap(
                label.clone(),
                FontId::proportional(13.0),
                paint_color(ui, color),
            );
            (value, label, selected, galley)
        })
        .collect();
    let width: f32 = segments.iter().map(|(.., g)| g.size().x + 22.0).sum();
    let (outer, group) = ui.allocate_exact_size(vec2(width + 2.0 * PADDING, 32.0), Sense::hover());
    ui.painter()
        .rect_filled(outer, 8, paint_color(ui, p.control));

    let mut chosen = None;
    let mut x = outer.left() + PADDING;
    for (i, (value, label, selected, galley)) in segments.into_iter().enumerate() {
        let size = vec2(galley.size().x + 22.0, outer.height() - 2.0 * PADDING);
        let rect = egui::Rect::from_min_size(pos2(x, outer.top() + PADDING), size);
        x += size.x;
        let response = ui.interact(rect, group.id.with(i), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, &label)
        });
        let fill = if selected {
            Some(p.accent)
        } else {
            response.hovered().then_some(p.control_hover)
        };
        if let Some(fill) = fill {
            ui.painter().rect_filled(rect, 6, paint_color(ui, fill));
        }
        let position = rect.center() - galley.size() / 2.0;
        ui.painter().galley(position, galley, p.text);
        focus_ring(ui, &response, 6);
        if response.clicked() && !selected {
            chosen = Some(value);
        }
    }
    chosen
}

/// A large choice with a colored dot, filling the available width.
pub fn choice_tile(ui: &mut Ui, label: &str, dot: Color32, selected: bool) -> bool {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, label)
    });
    let fill = if response.hovered() && !selected {
        p.control_hover
    } else {
        p.control
    };
    let stroke = if selected {
        Stroke::new(2.0_f32, dot)
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    ui.painter()
        .rect(rect, 8, paint_color(ui, fill), stroke, StrokeKind::Inside);
    ui.painter().circle_filled(
        pos2(rect.center().x, rect.top() + 21.0),
        5.0,
        paint_color(ui, dot),
    );
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 20.0),
        Align2::CENTER_CENTER,
        label,
        if selected {
            semibold(14.0)
        } else {
            FontId::proportional(14.0)
        },
        paint_color(ui, p.text),
    );
    focus_ring(ui, &response, 8);
    response.clicked()
}

/// An open ring filled to `fraction`, with a value in the middle and a caption below it.
pub fn ring(ui: &mut Ui, size: f32, fraction: f32, color: Color32, value: &str, caption: &str) {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Label, true, format!("{caption}: {value}"))
    });
    let width = size * 0.07;
    let radius = size / 2.0 - width;
    let (start, sweep) = (PI * 0.75, TAU * 0.75);
    let arc = |amount: f32, color: Color32| {
        let steps = (amount * 72.0).ceil().max(1.0) as usize;
        let point = |i: usize| {
            let angle = start + sweep * amount * i as f32 / steps as f32;
            rect.center() + radius * vec2(angle.cos(), angle.sin())
        };
        ui.painter().add(Shape::line(
            (0..=steps).map(point).collect(),
            Stroke::new(width, color),
        ));
        for end in [point(0), point(steps)] {
            ui.painter().circle_filled(end, width / 2.0, color);
        }
    };
    arc(1.0, p.control);
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        arc(fraction, color);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        value,
        semibold(size * 0.2),
        p.text,
    );
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - width * 1.5),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(13.0),
        p.muted,
    );
}

/// A name and value above a thin bar.
pub fn meter(ui: &mut Ui, name: &str, value: &str, fraction: Option<f32>, color: Color32) {
    let p = palette(ui);
    ui.horizontal(|ui| {
        ui.label(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).font(semibold(14.0)));
        });
    });
    if let Some(fraction) = fraction {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(rect, 3, p.control);
        let mut filled = rect;
        filled.set_width(rect.width() * fraction.clamp(0.0, 1.0));
        ui.painter().rect_filled(filled, 3, color);
    }
    ui.add_space(6.0);
}

/// Name and value pairs in as many columns as fit.
pub fn facts(ui: &mut Ui, facts: &[(&str, String)]) {
    let columns = ((ui.available_width() / 170.0) as usize).clamp(1, facts.len().max(1));
    for row in facts.chunks(columns) {
        ui.columns(columns, |cells| {
            for (ui, (name, value)) in cells.iter_mut().zip(row) {
                muted(ui, *name);
                ui.label(RichText::new(value).font(semibold(16.0)));
            }
        });
        ui.add_space(8.0);
    }
}

/// A preset in the list: a strip of its colors above its name. Returns true when clicked.
pub fn preset_tile(ui: &mut Ui, name: &str, colors: &[Color32], selected: bool) -> bool {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(122.0, 50.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, name)
    });
    let fill = if response.hovered() && !selected {
        p.control_hover
    } else {
        p.control
    };
    let stroke = if selected {
        Stroke::new(2.0_f32, p.accent_line)
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    ui.painter().rect(rect, 8, fill, stroke, StrokeKind::Inside);
    let strip = egui::Rect::from_min_size(rect.min + vec2(12.0, 11.0), vec2(98.0, 6.0));
    ui.painter().rect_filled(strip, 3, p.border);
    let width = strip.width() / colors.len().max(1) as f32;
    for (i, color) in colors.iter().enumerate() {
        let left = strip.left() + i as f32 * width;
        let part = egui::Rect::from_min_size(pos2(left, strip.top()), vec2(width, 6.0));
        ui.painter().rect_filled(part, 0, *color);
    }
    let mut text = egui::text::LayoutJob::simple_singleline(
        name.to_owned(),
        FontId::proportional(13.0),
        p.text,
    );
    text.wrap = egui::text::TextWrapping::truncate_at_width(98.0);
    let galley = ui.painter().layout_job(text);
    ui.painter()
        .galley(rect.min + vec2(12.0, 24.0), galley, p.text);
    focus_ring(ui, &response, 8);
    response.clicked()
}
