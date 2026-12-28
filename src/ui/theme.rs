//! Classic desktop look, in the spirit of CAD tools and older IDEs: light grey
//! chrome, white work surfaces, the system's own UI font, thin bevel-free
//! borders and a blue selection. Monospace is kept for numbers and netlists.

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

/// Window chrome: menu bar, toolbars, side panels.
pub const BG: Color32 = Color32::from_gray(0xf0);
pub const PANEL: Color32 = BG;
/// Work surfaces: the breadboard, edit fields, cards.
pub const PAPER: Color32 = Color32::WHITE;
/// Rules and borders.
pub const EDGE: Color32 = Color32::from_gray(0xb4);
/// Faint marks: silkscreen, grid.
pub const LOW: Color32 = Color32::from_gray(0x9a);
pub const DIM: Color32 = Color32::from_gray(0x5f);
pub const TEXT: Color32 = Color32::from_gray(0x1a);
/// Emphasis (strongest contrast against the background).
pub const HI: Color32 = Color32::BLACK;
/// Selection and focus, the familiar system blue.
pub const SEL: Color32 = Color32::from_rgb(0x00, 0x66, 0xcc);
/// Simulated numbers and "all good".
pub const ACCENT: Color32 = Color32::from_rgb(0x0a, 0x7a, 0x3c);
/// Faults and warnings.
pub const ALERT: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);

/// The platform's UI font, if one is where we expect it. Otherwise egui's built-in sans.
fn system_font() -> Option<Vec<u8>> {
    [
        r"C:\Windows\Fonts\segoeui.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ]
    .iter()
    .find_map(|p| std::fs::read(p).ok())
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Some(bytes) = system_font() {
        fonts.font_data.insert("system".into(), Arc::new(egui::FontData::from_owned(bytes)));
        // egui's own fonts stay behind it for symbols like ✔ ✖ ⚠.
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system".into());
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(15.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Small, FontId::proportional(11.0)),
        ]
        .into();
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PAPER;
        v.extreme_bg_color = PAPER;
        v.faint_bg_color = Color32::from_gray(0xf7);
        v.code_bg_color = PAPER;
        v.override_text_color = None;
        v.hyperlink_color = SEL;
        v.window_corner_radius = 2.into();
        v.menu_corner_radius = 2.into();
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_shadow = egui::Shadow { offset: [1, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(40) };
        v.popup_shadow = v.window_shadow;
        v.selection.bg_fill = Color32::from_rgb(0xcc, 0xe4, 0xf7);
        v.selection.stroke = Stroke::new(1.0, SEL);
        v.text_edit_bg_color = Some(PAPER);

        // Buttons in the Windows 10 / GTK manner: flat grey face, grey border,
        // blue border and tint on hover, deeper tint while pressed.
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = BG;
        w.noninteractive.weak_bg_fill = BG;
        w.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.bg_fill = Color32::from_gray(0xe1);
        w.inactive.weak_bg_fill = Color32::from_gray(0xe1);
        w.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(0xad));
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.bg_fill = Color32::from_rgb(0xe5, 0xf1, 0xfb);
        w.hovered.weak_bg_fill = Color32::from_rgb(0xe5, 0xf1, 0xfb);
        w.hovered.bg_stroke = Stroke::new(1.0, SEL);
        w.hovered.fg_stroke = Stroke::new(1.0, HI);
        w.active.bg_fill = Color32::from_rgb(0xcc, 0xe4, 0xf7);
        w.active.weak_bg_fill = Color32::from_rgb(0xcc, 0xe4, 0xf7);
        w.active.bg_stroke = Stroke::new(1.0, SEL);
        w.active.fg_stroke = Stroke::new(1.0, HI);
        w.open.bg_fill = Color32::from_rgb(0xcc, 0xe4, 0xf7);
        w.open.weak_bg_fill = Color32::from_rgb(0xcc, 0xe4, 0xf7);
        w.open.bg_stroke = Stroke::new(1.0, SEL);
        w.open.fg_stroke = Stroke::new(1.0, HI);
        for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            wv.corner_radius = 2.into();
            wv.expansion = 0.0;
        }
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.interact_size.y = 22.0;
    });
}

/// Group heading, like the caption of a classic group box.
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(egui::RichText::new(text).font(FontId::proportional(12.0)).color(TEXT).strong());
    ui.add_space(2.0);
}

/// A bordered box with slightly rounded corners.
pub fn card(fill: Color32, stroke: Color32) -> egui::Frame {
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(2).inner_margin(8)
}

/// Solid status tag (white text on a signal color), so FAULT / WARN / PASS read by
/// shape and fill as well as hue.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(color)
        .corner_radius(2)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(egui::RichText::new(text).font(FontId::proportional(11.5)).color(Color32::WHITE).strong()))
        .response
}

/// Hollow tag for states that aren't a verdict (empty board, sim not run).
pub fn badge_outline(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(2)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(egui::RichText::new(text).font(FontId::proportional(11.5)).color(color).strong()))
        .response
}
