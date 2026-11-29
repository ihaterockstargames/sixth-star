//! The launcher's look: dusk over the water. A painted evening scene at the
//! top holds the name and the Play button; below it, quiet settings rows on a
//! dusk-blue ground. Coral is for what you act on, gold is the sun's.
//! Headings use Windows' Bahnschrift (a road-sign face), text uses Segoe UI;
//! both are read from the system's font folder, nothing is shipped. Original
//! to this project: no title's name, logo or lettering.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Mesh, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const DUSK: Color32 = rgb(0x13, 0x18, 0x33);
pub const WELL: Color32 = rgb(0x0f, 0x13, 0x2a);
pub const RAISED: Color32 = rgb(0x26, 0x2d, 0x5a);
pub const LINE: Color32 = rgb(0x26, 0x2c, 0x55);
pub const CORAL: Color32 = rgb(0xff, 0x5a, 0x7a);
pub const GOLD: Color32 = rgb(0xff, 0xc1, 0x5e);
pub const INK: Color32 = rgb(0xf2, 0xf3, 0xfb);
pub const MUTED: Color32 = rgb(0x9a, 0xa0, 0xc3);
/// Text on coral and gold.
pub const ON_ACCENT: Color32 = rgb(0x1c, 0x0d, 0x22);
const CHOSEN: Color32 = rgb(0x3a, 0x43, 0x7e);
const SILHOUETTE: Color32 = rgb(0x0d, 0x10, 0x26);

/// Headings, tabs and buttons.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |name: &str, file: &str| match std::fs::read(dir.join(file)) {
        Ok(bytes) => {
            fonts.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            true
        }
        Err(_) => false,
    };
    let body = load("body", "segoeui.ttf");
    let heading = load("heading", "bahnschrift.ttf");
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    if body {
        proportional.insert(0, "body".to_owned());
    }
    let mut display_family = proportional.clone();
    if heading {
        display_family.insert(0, "heading".to_owned());
    }
    fonts.families.insert(FontFamily::Name("display".into()), display_family);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut style = (*ctx.style()).clone();
    use egui::TextStyle;
    style.text_styles = [
        (TextStyle::Heading, display(22.0)),
        (TextStyle::Body, FontId::proportional(14.5)),
        (TextStyle::Button, FontId::proportional(14.5)),
        (TextStyle::Small, FontId::proportional(12.5)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(10.0, 6.0);
    style.spacing.button_padding = Vec2::new(14.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = DUSK;
    v.window_fill = DUSK;
    v.extreme_bg_color = WELL;
    v.faint_bg_color = WELL;
    v.override_text_color = Some(INK);
    v.hyperlink_color = GOLD;
    v.selection.bg_fill = CORAL.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, CORAL);
    let round = CornerRadius::same(6);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = round;
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = rgb(0x31, 0x3a, 0x72);
    v.widgets.hovered.bg_fill = rgb(0x31, 0x3a, 0x72);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MUTED.gamma_multiply(0.5));
    v.widgets.active.weak_bg_fill = CHOSEN;
    v.widgets.active.bg_fill = CHOSEN;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, CORAL);
    v.widgets.open.weak_bg_fill = CHOSEN;
    ctx.set_style(style);
}

/// A band filled top to bottom through `stops` (fraction of the height, colour).
fn vertical_gradient(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for &(t, c) in stops {
        let y = rect.top() + rect.height() * t;
        mesh.colored_vertex(Pos2::new(rect.left(), y), c);
        mesh.colored_vertex(Pos2::new(rect.right(), y), c);
    }
    for i in 0..stops.len().saturating_sub(1) as u32 {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(Shape::mesh(mesh));
}

fn bezier(a: Pos2, c: Pos2, b: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    Pos2::new(u * u * a.x + 2.0 * u * t * c.x + t * t * b.x, u * u * a.y + 2.0 * u * t * c.y + t * t * b.y)
}

/// A curve drawn thick at `a` and thin at `b`.
fn tapered(painter: &egui::Painter, a: Pos2, c: Pos2, b: Pos2, from: f32, to: f32, color: Color32) {
    const N: usize = 12;
    for i in 0..N {
        let (t0, t1) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
        let w = from + (to - from) * t0;
        painter.line_segment([bezier(a, c, b, t0), bezier(a, c, b, t1)], Stroke::new(w, color));
        painter.circle_filled(bezier(a, c, b, t1), w * 0.5, color);
    }
}

/// A palm's silhouette standing at `base`, `h` tall, leaning by `lean`.
fn palm(painter: &egui::Painter, base: Pos2, h: f32, lean: f32) {
    let top = Pos2::new(base.x + lean * h * 0.4, base.y - h);
    let bend = Pos2::new(base.x + lean * h * 0.05, base.y - h * 0.55);
    tapered(painter, base, bend, top, h * 0.055, h * 0.028, SILHOUETTE);
    for (deg, len) in [(-172.0_f32, 0.52_f32), (-148.0, 0.6), (-118.0, 0.42), (-62.0, 0.42), (-32.0, 0.6), (-8.0, 0.52), (150.0, 0.34), (30.0, 0.34)] {
        let a = deg.to_radians();
        let reach = Vec2::new(a.cos(), a.sin()) * len * h;
        let end = top + reach + Vec2::new(0.0, len * h * 0.42);
        let lift = top + reach * 0.55 - Vec2::new(0.0, h * 0.07);
        tapered(painter, top, lift, end, h * 0.03, 1.0, SILHOUETTE);
        // Leaflets hanging from the frond.
        for k in 1..8 {
            let t = k as f32 / 8.0;
            let at = bezier(top, lift, end, t);
            let hang = h * 0.075 * (1.0 - t * 0.6);
            let side = if reach.x < 0.0 { -0.35 } else { 0.35 };
            painter.line_segment([at, at + Vec2::new(side * hang, hang)], Stroke::new(1.6_f32, SILHOUETTE));
        }
    }
}

/// The evening scene across the top; returns its rect for what goes on it.
pub fn hero(ui: &mut Ui, height: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let horizon = rect.top() + height * 0.64;
    let sky = Rect::from_min_max(rect.min, Pos2::new(rect.right(), horizon));
    vertical_gradient(
        &painter,
        sky,
        &[(0.0, rgb(0x14, 0x19, 0x3c)), (0.42, rgb(0x4e, 0x2a, 0x78)), (0.78, rgb(0xd9, 0x4a, 0x7c)), (1.0, rgb(0xff, 0xa2, 0x5e))],
    );
    let sun = Pos2::new(rect.left() + rect.width() * 0.66, horizon + 4.0);
    let r = height * 0.28;
    // A soft glow: many faint rings, so no band shows.
    for k in 0..14 {
        painter.circle_filled(sun, r * (1.75 - k as f32 * 0.05), GOLD.gamma_multiply(0.022));
    }
    painter.circle_filled(sun, r, rgb(0xff, 0xd0, 0x6e));
    let water = Rect::from_min_max(Pos2::new(rect.left(), horizon), rect.max);
    vertical_gradient(&painter, water, &[(0.0, rgb(0x3b, 0x20, 0x5e)), (0.55, rgb(0x1d, 0x1b, 0x45)), (1.0, DUSK)]);
    // The sun on the water.
    for k in 0..8 {
        let y = horizon + 4.0 + k as f32 * 6.5;
        let half = r * (0.95 - k as f32 * 0.11);
        if half <= 2.0 {
            break;
        }
        let shimmer = if k % 2 == 0 { 0.0 } else { r * 0.08 };
        painter.line_segment(
            [Pos2::new(sun.x - half + shimmer, y), Pos2::new(sun.x + half - shimmer, y)],
            Stroke::new(2.2 - k as f32 * 0.18, GOLD.gamma_multiply(0.7 - k as f32 * 0.07)),
        );
    }
    painter.line_segment([Pos2::new(rect.left(), horizon), Pos2::new(rect.right(), horizon)], Stroke::new(1.0_f32, rgb(0xff, 0xd6, 0x9a).gamma_multiply(0.55)));
    // A spit of land on the right, with palms.
    let land_left = rect.left() + rect.width() * 0.80;
    let land_top = horizon - 6.0;
    let points: Vec<Pos2> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let x = land_left + (rect.right() + 30.0 - land_left) * t;
            let y = land_top + 22.0 * (1.0 - (std::f32::consts::PI * t * 0.5).sin());
            Pos2::new(x, y)
        })
        .chain([Pos2::new(rect.right() + 30.0, horizon + 18.0), Pos2::new(land_left, horizon + 18.0)])
        .collect();
    painter.add(Shape::convex_polygon(points, SILHOUETTE, Stroke::NONE));
    palm(&painter, Pos2::new(rect.left() + rect.width() * 0.87, land_top + 8.0), height * 0.5, -0.3);
    palm(&painter, Pos2::new(rect.left() + rect.width() * 0.95, land_top + 3.0), height * 0.4, 0.22);
    rect
}

/// Tabs as words with a coral bar under the chosen one.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, items: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 28.0;
        for &(value, name) in items {
            let chosen = *current == value;
            let text = RichText::new(name).font(display(17.0)).color(if chosen { INK } else { MUTED });
            let response = ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                *current = value;
            }
            let y = response.rect.bottom() + 7.0;
            let bar = [Pos2::new(response.rect.left(), y), Pos2::new(response.rect.right(), y)];
            if chosen {
                ui.painter().line_segment(bar, Stroke::new(3.0_f32, CORAL));
            } else if response.hovered() {
                ui.painter().line_segment(bar, Stroke::new(2.0_f32, MUTED.gamma_multiply(0.5)));
            }
        }
    });
    ui.add_space(9.0);
    divider(ui);
}

pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, LINE);
}

/// A section's heading inside a tab.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(text).font(display(19.0)).color(INK));
    ui.add_space(2.0);
}

/// One setting: what it is on the left, its control on the right.
pub fn row(ui: &mut Ui, title: &str, description: &str, control: impl FnOnce(&mut Ui)) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let words = (ui.available_width() * 0.48).clamp(220.0, 400.0);
        ui.vertical(|ui| {
            ui.set_width(words);
            ui.label(RichText::new(title).color(INK));
            if !description.is_empty() {
                ui.label(RichText::new(description).small().color(MUTED));
            }
        });
        ui.add_space(24.0);
        control(ui);
    });
    ui.add_space(10.0);
    divider(ui);
}

/// Small muted text.
pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).small().color(MUTED));
}

/// The main action: coral, sign lettering.
pub fn primary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let button = egui::Button::new(RichText::new(text).font(display(19.0)).color(ON_ACCENT))
        .fill(CORAL)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(164.0, 44.0));
    ui.add_enabled(enabled, button).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A second action beside the main one: outlined.
pub fn secondary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let button = egui::Button::new(RichText::new(text).font(display(16.0)).color(INK))
        .fill(Color32::from_white_alpha(14))
        .stroke(Stroke::new(1.0_f32, INK.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(0.0, 44.0));
    ui.add_enabled(enabled, button)
}

/// A plain button for settings rows.
pub fn small(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).color(INK)).min_size(Vec2::new(0.0, 28.0)))
}

/// A switch for on/off settings.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    let track = Color32::from_rgb(mix(RAISED.r(), CORAL.r()), mix(RAISED.g(), CORAL.g()), mix(RAISED.b(), CORAL.b()));
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), track);
    if response.hovered() {
        painter.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, INK.gamma_multiply(0.4)), egui::StrokeKind::Outside);
    }
    let x = rect.left() + 12.0 + (rect.width() - 24.0) * t;
    painter.circle_filled(Pos2::new(x, rect.center().y), 9.0, if *on { ON_ACCENT } else { INK });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A choice of a few: the chosen one is lit.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str, bool)]) {
    egui::Frame::new().fill(WELL).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for &(v, name, enabled) in items {
                let chosen = *value == v;
                let colour = if chosen { INK } else if enabled { MUTED } else { MUTED.gamma_multiply(0.45) };
                let button = egui::Button::new(RichText::new(name).color(colour))
                    .fill(if chosen { CHOSEN } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(56.0, 28.0));
                if ui.add_enabled(enabled, button).clicked() {
                    *value = v;
                }
            }
        });
    });
}
