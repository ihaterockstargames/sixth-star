//! The launcher's look: a city at dusk over the water at the top, with the
//! name in heavy slanted letters and the actions beside it; below, matte cards
//! on a deep blue-violet ground. Coral is for what you act on, gold is the
//! sun's. Fonts and icons are Windows' own (Segoe UI, Segoe UI Black Italic,
//! Bahnschrift, Segoe Fluent Icons), read from the system's font folder;
//! nothing is shipped. Original to this project: no title's name, logo or
//! lettering.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Mesh, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const GROUND: Color32 = rgb(0x12, 0x10, 0x24);
pub const BAR: Color32 = rgb(0x0e, 0x0c, 0x1c);
pub const CARD: Color32 = rgb(0x1a, 0x16, 0x31);
pub const CARD_EDGE: Color32 = rgb(0x2c, 0x25, 0x4d);
pub const WELL: Color32 = rgb(0x0f, 0x0d, 0x20);
pub const RAISED: Color32 = rgb(0x27, 0x20, 0x48);
pub const LINE: Color32 = rgb(0x2a, 0x23, 0x48);
pub const CORAL: Color32 = rgb(0xf2, 0x4f, 0x8a);
pub const ORANGE: Color32 = rgb(0xf5, 0x8a, 0x5a);
pub const GOLD: Color32 = rgb(0xff, 0xc0, 0x6a);
pub const INK: Color32 = rgb(0xf3, 0xef, 0xfb);
pub const MUTED: Color32 = rgb(0xa3, 0x9b, 0xc4);
pub const GREEN: Color32 = rgb(0x4a, 0xd6, 0x8a);
/// Text on coral.
pub const ON_ACCENT: Color32 = rgb(0x22, 0x0c, 0x1c);
const CHOSEN: Color32 = rgb(0x3b, 0x2f, 0x6c);
const SILHOUETTE: Color32 = rgb(0x0c, 0x0a, 0x1d);

/// Icons of Segoe Fluent Icons / Segoe MDL2 Assets.
pub mod icon {
    pub const FOLDER: &str = "\u{E8B7}";
    pub const STACK: &str = "\u{E81E}";
    pub const PAD: &str = "\u{E7FC}";
    pub const DISPLAY: &str = "\u{E7F4}";
    pub const GAUGE: &str = "\u{EC4A}";
    pub const PROMPT: &str = "\u{E756}";
    pub const INFO: &str = "\u{E946}";
    pub const PLAY: &str = "\u{F5B0}";
    pub const STOP: &str = "\u{E73B}";
    pub const CHIP: &str = "\u{E950}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const SETTINGS: &str = "\u{E713}";
}

/// Headings, tabs and buttons.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

/// The name: heavy and slanted.
pub fn logo(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("logo".into()))
}

/// Button lettering: heavy and slanted, always Windows' own.
pub fn button(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("button".into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    // The name's letters: a font of the user's own beside the launcher
    // (`logo-font.otf` or `.ttf`; none is shipped), else Segoe UI Black Italic.
    let own = std::env::current_exe().ok().and_then(|exe| {
        ["logo-font.otf", "logo-font.ttf"].iter().map(|f| exe.with_file_name(f)).find_map(|p| std::fs::read(p).ok())
    });
    let mut load = |name: &str, files: &[&str]| {
        for file in files {
            if let Ok(bytes) = std::fs::read(dir.join(file)) {
                fonts.font_data.insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };
    let body = load("body", &["segoeui.ttf"]);
    let heading = load("heading", &["seguisb.ttf", "bahnschrift.ttf"]);
    let glyphs = load("glyphs", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let system_heavy = own.is_none() && load("heavy", &["seguibli.ttf", "seguibl.ttf"]);
    let buttons = load("buttons", &["seguibli.ttf", "seguibl.ttf"]);
    let heavy = match own {
        Some(bytes) => {
            fonts.font_data.insert("heavy".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            true
        }
        None => system_heavy,
    };
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    if body {
        proportional.insert(0, "body".to_owned());
    }
    let base = proportional.clone();
    let with = |first: Option<&str>| {
        let mut list = base.clone();
        if let Some(f) = first {
            list.insert(0, f.to_owned());
        }
        list
    };
    fonts.families.insert(FontFamily::Name("display".into()), with(heading.then_some("heading")));
    fonts.families.insert(FontFamily::Name("logo".into()), with(heavy.then_some("heavy")));
    fonts.families.insert(FontFamily::Name("icons".into()), with(glyphs.then_some("glyphs")));
    fonts.families.insert(FontFamily::Name("button".into()), with(buttons.then_some("buttons")));
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut style = (*ctx.style()).clone();
    use egui::TextStyle;
    style.text_styles = [
        (TextStyle::Heading, display(20.0)),
        (TextStyle::Body, FontId::proportional(14.5)),
        (TextStyle::Button, FontId::proportional(14.5)),
        (TextStyle::Small, FontId::proportional(12.5)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(10.0, 6.0);
    style.spacing.button_padding = Vec2::new(14.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = GROUND;
    v.window_fill = CARD;
    v.extreme_bg_color = WELL;
    v.faint_bg_color = WELL;
    v.override_text_color = Some(INK);
    v.hyperlink_color = GOLD;
    v.selection.bg_fill = CORAL.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0_f32, CORAL);
    let round = CornerRadius::same(7);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = round;
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_fill = WELL;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.hovered.weak_bg_fill = rgb(0x33, 0x2a, 0x5c);
    v.widgets.hovered.bg_fill = rgb(0x33, 0x2a, 0x5c);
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

/// A band filled left to right from `a` to `b`.
fn horizontal_gradient(painter: &egui::Painter, rect: Rect, a: Color32, b: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), a);
    mesh.colored_vertex(rect.right_top(), b);
    mesh.colored_vertex(rect.left_bottom(), a);
    mesh.colored_vertex(rect.right_bottom(), b);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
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
    tapered(painter, base, bend, top, h * 0.05, h * 0.026, SILHOUETTE);
    for (deg, len) in [(-172.0_f32, 0.52_f32), (-148.0, 0.6), (-118.0, 0.42), (-62.0, 0.42), (-32.0, 0.6), (-8.0, 0.52), (150.0, 0.34), (30.0, 0.34)] {
        let a = deg.to_radians();
        let reach = Vec2::new(a.cos(), a.sin()) * len * h;
        let end = top + reach + Vec2::new(0.0, len * h * 0.42);
        let lift = top + reach * 0.55 - Vec2::new(0.0, h * 0.07);
        tapered(painter, top, lift, end, h * 0.028, 1.0, SILHOUETTE);
        for k in 1..8 {
            let t = k as f32 / 8.0;
            let at = bezier(top, lift, end, t);
            let hang = h * 0.075 * (1.0 - t * 0.6);
            let side = if reach.x < 0.0 { -0.35 } else { 0.35 };
            painter.line_segment([at, at + Vec2::new(side * hang, hang)], Stroke::new(1.6_f32, SILHOUETTE));
        }
    }
}

/// A small pseudo-random number from `n`, the same every frame.
fn noise(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

/// A skyline of towers along the horizon between `x0` and `x1`, with lit windows.
fn skyline(painter: &egui::Painter, x0: f32, x1: f32, horizon: f32, height: f32) {
    let body = rgb(0x17, 0x12, 0x30);
    let mut x = x0;
    let mut n = 0u32;
    while x < x1 {
        n += 1;
        let w = 14.0 + noise(n) * 22.0;
        let tall = height * (0.18 + noise(n * 7 + 3).powf(1.6) * 0.62);
        let r = Rect::from_min_max(Pos2::new(x, horizon - tall), Pos2::new((x + w).min(x1), horizon));
        painter.rect_filled(r, 0.0, body);
        // Lit windows: a few rows of small marks, some of them out.
        let mut wy = r.top() + 5.0;
        let mut row = 0u32;
        while wy < r.bottom() - 4.0 {
            let mut wx = r.left() + 3.0;
            let mut col = 0u32;
            while wx < r.right() - 4.0 {
                if noise(n * 131 + row * 17 + col * 3) > 0.55 {
                    painter.rect_filled(Rect::from_min_size(Pos2::new(wx, wy), Vec2::new(2.0, 2.5)), 0.0, GOLD.gamma_multiply(0.45));
                }
                wx += 5.0;
                col += 1;
            }
            wy += 6.0;
            row += 1;
        }
        x += w + 2.0 + noise(n * 5) * 6.0;
    }
}

/// The evening scene across the top; returns its rect for what goes on it.
pub fn hero(ui: &mut Ui, height: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let horizon = rect.top() + height * 0.70;
    let sky = Rect::from_min_max(rect.min, Pos2::new(rect.right(), horizon));
    vertical_gradient(
        &painter,
        sky,
        &[(0.0, rgb(0x15, 0x11, 0x34)), (0.40, rgb(0x46, 0x22, 0x66)), (0.75, rgb(0xb0, 0x3e, 0x74)), (1.0, rgb(0xe8, 0x86, 0x62))],
    );
    let sun = Pos2::new(rect.left() + rect.width() * 0.60, horizon + 2.0);
    let r = height * 0.24;
    for k in 0..14 {
        painter.circle_filled(sun, r * (1.75 - k as f32 * 0.05), GOLD.gamma_multiply(0.018));
    }
    painter.circle_filled(sun, r, rgb(0xff, 0xc8, 0x70));
    // The city: two layers of towers, the far one fainter.
    skyline(&painter, rect.left() + rect.width() * 0.66, rect.right() - rect.width() * 0.06, horizon, height * 0.55);
    let water = Rect::from_min_max(Pos2::new(rect.left(), horizon), rect.max);
    vertical_gradient(&painter, water, &[(0.0, rgb(0x3a, 0x1f, 0x58)), (0.5, rgb(0x1f, 0x17, 0x3e)), (1.0, GROUND)]);
    for k in 0..9 {
        let y = horizon + 4.0 + k as f32 * 6.0;
        let half = r * (0.95 - k as f32 * 0.1);
        if half <= 2.0 {
            break;
        }
        let shimmer = if k % 2 == 0 { 0.0 } else { r * 0.08 };
        painter.line_segment(
            [Pos2::new(sun.x - half + shimmer, y), Pos2::new(sun.x + half - shimmer, y)],
            Stroke::new(2.0 - k as f32 * 0.16, GOLD.gamma_multiply(0.55 - k as f32 * 0.05)),
        );
    }
    painter.line_segment([Pos2::new(rect.left(), horizon), Pos2::new(rect.right(), horizon)], Stroke::new(1.0_f32, rgb(0xff, 0xd6, 0x9a).gamma_multiply(0.4)));
    // Palms at both ends.
    palm(&painter, Pos2::new(rect.left() + rect.width() * 0.43, horizon + 10.0), height * 0.62, 0.25);
    palm(&painter, Pos2::new(rect.right() - rect.width() * 0.035, horizon + 14.0), height * 0.8, -0.3);
    palm(&painter, Pos2::new(rect.right() - rect.width() * 0.10, horizon + 12.0), height * 0.55, 0.2);
    // A fade into the page so the cards below sit on it.
    let fade = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 40.0), rect.max);
    vertical_gradient(&painter, fade, &[(0.0, Color32::TRANSPARENT), (1.0, GROUND)]);
    // Left side darker, for the words and buttons.
    let shade = Rect::from_min_max(rect.min, Pos2::new(rect.left() + rect.width() * 0.55, rect.bottom()));
    horizontal_gradient(&painter, shade, GROUND.gamma_multiply(0.75), Color32::TRANSPARENT);
    rect
}

/// The name, heavy and slanted, behind a coral stroke.
pub fn wordmark(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size * 6.6, size * 1.15), Sense::hover());
    let painter = ui.painter();
    // The stroke: a slanted bar before the name.
    let h = size * 0.95;
    let x = rect.left() + 2.0;
    let y = rect.top() + size * 0.12;
    let bar = vec![
        Pos2::new(x + h * 0.32, y),
        Pos2::new(x + h * 0.32 + size * 0.16, y),
        Pos2::new(x + size * 0.16, y + h),
        Pos2::new(x, y + h),
    ];
    painter.add(Shape::convex_polygon(bar, CORAL, Stroke::NONE));
    let at = Pos2::new(rect.left() + size * 0.55, rect.top());
    // A soft dark edge under the letters, then the letters.
    painter.text(at + Vec2::new(2.0, 3.0), egui::Align2::LEFT_TOP, "Sixth Star", logo(size), Color32::from_black_alpha(140));
    painter.text(at, egui::Align2::LEFT_TOP, "Sixth Star", logo(size), INK);
}

/// Spaced capitals, as a line under the name.
pub fn tagline(ui: &mut Ui, text: &str) {
    let spaced: String = text.chars().flat_map(|c| [c, '\u{2009}']).collect();
    ui.label(RichText::new(spaced).font(display(13.0)).color(INK.gamma_multiply(0.8)));
}

/// A pill with an icon, for what the build is.
pub fn chip(ui: &mut Ui, glyph: &str, text: &str) {
    egui::Frame::new()
        .fill(Color32::from_black_alpha(90))
        .stroke(Stroke::new(1.0_f32, INK.gamma_multiply(0.25)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(glyph).font(icons(16.0)).color(INK));
                ui.label(RichText::new(text).color(INK));
            });
        });
}

/// The main action: matte coral to orange, an icon and sign lettering.
pub fn primary(ui: &mut Ui, glyph: &str, text: &str, enabled: bool) -> Response {
    let size = Vec2::new(230.0, 52.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter();
    let hover = enabled && response.hovered();
    let (a, b) = if enabled { (CORAL, ORANGE) } else { (RAISED, RAISED) };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), a);
    mesh.colored_vertex(rect.right_top(), b);
    mesh.colored_vertex(rect.left_bottom(), a);
    mesh.colored_vertex(rect.right_bottom(), b);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    // Rounded corners: a rounded rect under the mesh's square one would show; so the mesh is
    // clipped by drawing the rounded rect in the end colour and the mesh inset by the radius.
    painter.rect_filled(rect, CornerRadius::same(9), a.lerp_to_gamma(b, 0.5));
    let inner = rect.shrink2(Vec2::new(9.0, 0.0));
    let mut m = Mesh::default();
    m.colored_vertex(inner.left_top(), a);
    m.colored_vertex(inner.right_top(), b);
    m.colored_vertex(inner.left_bottom(), a);
    m.colored_vertex(inner.right_bottom(), b);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    painter.add(Shape::mesh(m));
    painter.rect_filled(Rect::from_min_max(rect.left_top(), Pos2::new(inner.left(), rect.bottom())), CornerRadius { nw: 9, sw: 9, ne: 0, se: 0 }, a);
    painter.rect_filled(Rect::from_min_max(Pos2::new(inner.right(), rect.top()), rect.right_bottom()), CornerRadius { nw: 0, sw: 0, ne: 9, se: 9 }, b);
    if hover {
        painter.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.5_f32, INK.gamma_multiply(0.7)), egui::StrokeKind::Inside);
    }
    let ink = if enabled { Color32::WHITE } else { MUTED };
    let glyph_w = 30.0;
    let label = painter.layout_no_wrap(text.to_owned(), button(21.0), ink);
    let shadow = painter.layout_no_wrap(text.to_owned(), button(21.0), Color32::from_black_alpha(70));
    let total = glyph_w + label.size().x;
    let start = rect.center().x - total / 2.0;
    let mid = rect.center().y;
    painter.text(Pos2::new(start, mid), egui::Align2::LEFT_CENTER, glyph, icons(19.0), ink);
    let at = Pos2::new(start + glyph_w, mid - label.size().y / 2.0);
    painter.galley(at + Vec2::new(1.0, 1.5), shadow, Color32::from_black_alpha(70));
    painter.galley(at, label, ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A second action beside the main one: the same size and lettering as the
/// main one, dark and outlined.
pub fn secondary(ui: &mut Ui, glyph: &str, text: &str, enabled: bool) -> Response {
    let size = Vec2::new(250.0, 52.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter();
    let hover = enabled && response.hovered();
    painter.rect_filled(rect, CornerRadius::same(9), if hover { Color32::from_black_alpha(150) } else { Color32::from_black_alpha(110) });
    painter.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0_f32, INK.gamma_multiply(if hover { 0.6 } else { 0.3 })), egui::StrokeKind::Inside);
    let ink = if enabled { INK } else { MUTED };
    let glyph_w = 30.0;
    let label = painter.layout_no_wrap(text.to_owned(), button(18.0), ink);
    let total = glyph_w + label.size().x;
    let start = rect.center().x - total / 2.0;
    let mid = rect.center().y;
    painter.text(Pos2::new(start, mid), egui::Align2::LEFT_CENTER, glyph, icons(18.0), ink);
    painter.galley(Pos2::new(start + glyph_w, mid - label.size().y / 2.0), label, ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A plain button for cards and rows.
pub fn small(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).color(INK)).fill(RAISED).min_size(Vec2::new(0.0, 30.0)))
}

/// An icon button (a glyph alone).
pub fn icon_button(ui: &mut Ui, glyph: &str, tip: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(glyph).font(icons(15.0)).color(INK)).fill(RAISED).min_size(Vec2::new(34.0, 30.0)))
        .on_hover_text(tip)
}

/// Progress: a track with a coral-to-orange fill.
pub fn progress_bar(ui: &mut Ui, fraction: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), Color32::from_white_alpha(22));
    let w = rect.width() * fraction.clamp(0.0, 1.0);
    if w > 0.0 {
        let fill = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
        painter.rect_filled(fill, CornerRadius::same(4), CORAL.lerp_to_gamma(ORANGE, fraction.clamp(0.0, 1.0)));
    }
}

/// The tabs, in a panel of their own, each with an icon; a coral bar under the chosen one.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, items: &[(T, &str, &str)]) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_EDGE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(18, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 34.0;
                for &(value, glyph, name) in items {
                    let chosen = *current == value;
                    let colour = if chosen { INK } else { MUTED };
                    let mut job = egui::text::LayoutJob::default();
                    job.append(glyph, 0.0, egui::TextFormat { font_id: icons(17.0), color: if chosen { CORAL } else { colour }, valign: egui::Align::Center, ..Default::default() });
                    job.append(name, 10.0, egui::TextFormat { font_id: display(16.0), color: colour, valign: egui::Align::Center, ..Default::default() });
                    let response = ui.add(egui::Label::new(job).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        *current = value;
                    }
                    let y = response.rect.bottom() + 9.0;
                    let bar = [Pos2::new(response.rect.left(), y), Pos2::new(response.rect.right(), y)];
                    if chosen {
                        ui.painter().line_segment(bar, Stroke::new(3.0_f32, CORAL));
                    } else if response.hovered() {
                        ui.painter().line_segment(bar, Stroke::new(2.0_f32, MUTED.gamma_multiply(0.5)));
                    }
                }
            });
        });
}

pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, LINE);
}

/// A card: an icon, a title and a line under it, then its body.
pub fn card(ui: &mut Ui, glyph: &str, title: &str, description: &str, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, CARD_EDGE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(glyph).font(icons(24.0)).color(CORAL));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).font(display(17.0)).color(INK));
                    if !description.is_empty() {
                        ui.label(RichText::new(description).small().color(MUTED));
                    }
                });
            });
            ui.add_space(10.0);
            body(ui);
        });
    ui.add_space(12.0);
}

/// One setting inside a card: what it is on the left, its control on the right.
pub fn row(ui: &mut Ui, title: &str, description: &str, control: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let words = (ui.available_width() * 0.5).clamp(220.0, 420.0);
        ui.vertical(|ui| {
            ui.set_width(words);
            ui.label(RichText::new(title).color(INK));
            if !description.is_empty() {
                ui.label(RichText::new(description).small().color(MUTED));
            }
        });
        ui.add_space(20.0);
        control(ui);
    });
    ui.add_space(8.0);
    divider(ui);
}

/// Small muted text.
pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).small().color(MUTED));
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

/// A choice of a few, as wide segments; the chosen one coral.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str, bool)]) {
    egui::Frame::new().fill(WELL).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(CornerRadius::same(9)).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for &(v, name, enabled) in items {
                let chosen = *value == v;
                let colour = if chosen { ON_ACCENT } else if enabled { INK.gamma_multiply(0.85) } else { MUTED.gamma_multiply(0.45) };
                let button = egui::Button::new(RichText::new(name).font(display(15.0)).color(colour))
                    .fill(if chosen { CORAL } else { Color32::TRANSPARENT })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(72.0, 32.0));
                if ui.add_enabled(enabled, button).clicked() {
                    *value = v;
                }
            }
        });
    });
}

/// A label/value pair in an info table.
pub fn fact(ui: &mut Ui, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(110.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(110.0);
            ui.label(RichText::new(name).color(MUTED));
        });
        ui.add(egui::Label::new(RichText::new(value).color(INK)).truncate());
    });
}
