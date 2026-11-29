//! The launcher's look: a dark night with a neon sunset across the top,
//! sections as cards, hot pink and cyan for what you act on. Original to
//! this project (no title's name, logo or lettering), with egui's own fonts.

use eframe::egui::{self, Color32, CornerRadius, Mesh, Pos2, Rect, RichText, Stroke, Vec2};

pub const NIGHT: Color32 = Color32::from_rgb(0x10, 0x09, 0x1c);
pub const CARD: Color32 = Color32::from_rgb(0x1d, 0x11, 0x33);
pub const CARD_EDGE: Color32 = Color32::from_rgb(0x4a, 0x24, 0x6e);
pub const PINK: Color32 = Color32::from_rgb(0xff, 0x3d, 0xa5);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x9a, 0x3c);
pub const VIOLET: Color32 = Color32::from_rgb(0x7a, 0x3c, 0xff);
pub const CYAN: Color32 = Color32::from_rgb(0x3c, 0xe6, 0xff);
pub const TEXT: Color32 = Color32::from_rgb(0xf4, 0xea, 0xff);
pub const MUTED: Color32 = Color32::from_rgb(0xb4, 0xa3, 0xcf);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    use egui::{FontFamily::Proportional, FontId, TextStyle};
    style.text_styles = [
        (TextStyle::Heading, FontId::new(24.0, Proportional)),
        (TextStyle::Body, FontId::new(15.0, Proportional)),
        (TextStyle::Button, FontId::new(15.0, Proportional)),
        (TextStyle::Small, FontId::new(12.5, Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, egui::FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = NIGHT;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x0b, 0x06, 0x14);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = CYAN;
    v.selection.bg_fill = PINK.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0_f32, TEXT);
    let round = CornerRadius::same(8);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = round;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_EDGE);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2c, 0x18, 0x4a);
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x2c, 0x18, 0x4a);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x3d, 0x20, 0x66);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PINK);
    v.widgets.active.weak_bg_fill = PINK.gamma_multiply(0.7);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, CYAN);
    ctx.set_style(style);
}

/// A band filled left to right through `colors`, evenly spaced.
fn gradient(painter: &egui::Painter, rect: Rect, colors: &[Color32]) {
    let mut mesh = Mesh::default();
    let n = colors.len().max(2) - 1;
    for (i, &c) in colors.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / n as f32;
        mesh.colored_vertex(Pos2::new(x, rect.top()), c);
        mesh.colored_vertex(Pos2::new(x, rect.bottom()), c.gamma_multiply(0.85));
    }
    for i in 0..n as u32 {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The header: a neon sunset, the name, and a line under it.
pub fn header(ui: &mut egui::Ui, subtitle: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 112.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    gradient(&painter, rect, &[VIOLET, PINK, ORANGE, PINK, VIOLET]);
    // A low sun with bands cut across it.
    let sun = Pos2::new(rect.right() - 120.0, rect.bottom() + 18.0);
    painter.circle_filled(sun, 70.0, Color32::from_rgb(0xff, 0xd2, 0x5a).gamma_multiply(0.9));
    for k in 0..5 {
        let y = rect.bottom() - 8.0 - k as f32 * 11.0;
        painter.line_segment([Pos2::new(sun.x - 75.0, y), Pos2::new(sun.x + 75.0, y)], Stroke::new(3.0 - k as f32 * 0.4, ORANGE));
    }
    // Night creeping in from below.
    let shade = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 26.0), rect.max);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(shade.left_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(shade.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(shade.left_bottom(), NIGHT);
    mesh.colored_vertex(shade.right_bottom(), NIGHT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(egui::Shape::mesh(mesh));
    painter.text(
        Pos2::new(rect.left() + 22.0, rect.top() + 18.0),
        egui::Align2::LEFT_TOP,
        "SIXTH ★ STAR",
        egui::FontId::proportional(40.0),
        Color32::WHITE,
    );
    painter.text(
        Pos2::new(rect.left() + 24.0, rect.top() + 66.0),
        egui::Align2::LEFT_TOP,
        subtitle,
        egui::FontId::proportional(14.0),
        Color32::from_rgb(0x2a, 0x08, 0x30),
    );
    painter.line_segment([Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())], Stroke::new(2.0_f32, CYAN));
}

/// A section as a card with a title in the accent colour.
pub fn card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_EDGE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title.to_uppercase()).color(PINK).strong().size(13.5));
            ui.add_space(4.0);
            body(ui);
        });
    ui.add_space(8.0);
}

/// A field's name, left-aligned in a column of its own.
pub fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.allocate_ui_with_layout(Vec2::new(128.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(128.0);
        ui.label(RichText::new(text).color(MUTED));
    });
}

/// Small, muted text for explanations.
pub fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).small().color(MUTED));
}

/// The big button.
pub fn big_button(ui: &mut egui::Ui, text: &str, fill: Color32, enabled: bool) -> bool {
    let button = egui::Button::new(RichText::new(text).size(18.0).strong().color(Color32::WHITE))
        .fill(fill)
        .corner_radius(CornerRadius::same(10))
        .min_size(Vec2::new(170.0, 40.0));
    ui.add_enabled(enabled, button).clicked()
}
