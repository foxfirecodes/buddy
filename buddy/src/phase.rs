//! Phase colors and marks shared by the native client and its secondary windows.
use eframe::egui::{
    self, Color32, FontFamily, FontId, Id, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    pos2, vec2,
};

use std::sync::Arc;

pub const INK: Color32 = Color32::from_rgb(19, 19, 21);
pub const INSET: Color32 = Color32::from_rgb(14, 14, 16);
pub const PANEL: Color32 = Color32::from_rgb(27, 27, 29);
pub const CONTROL: Color32 = Color32::from_rgb(42, 42, 44);
pub const LINE: Color32 = Color32::from_rgb(53, 52, 55);
pub const TEXT: Color32 = Color32::from_rgb(228, 226, 228);
pub const MUTED: Color32 = Color32::from_rgb(200, 198, 200);
pub const ORANGE: Color32 = Color32::from_rgb(242, 101, 34);
pub const ACCENT_INK: Color32 = INK;

fn family(name: &'static str) -> FontFamily {
    FontFamily::Name(name.into())
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes, fallback) in [
        (
            "Schibsted Grotesk",
            include_bytes!("../assets/fonts/SchibstedGrotesk-Bold.ttf").as_slice(),
            FontFamily::Proportional,
        ),
        (
            "Recursive",
            include_bytes!("../assets/fonts/Recursive-Regular.ttf").as_slice(),
            FontFamily::Proportional,
        ),
        (
            "Source Code Pro",
            include_bytes!("../assets/fonts/SourceCodePro-Regular.ttf").as_slice(),
            FontFamily::Monospace,
        ),
        (
            "Material Symbols",
            include_bytes!("../assets/fonts/MaterialSymbolsOutlined.ttf").as_slice(),
            FontFamily::Proportional,
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
        let mut stack = vec![name.to_owned()];
        stack.extend(fonts.families[&fallback].iter().cloned());
        if matches!(name, "Recursive" | "Source Code Pro") {
            fonts.families.insert(fallback, stack);
        } else {
            fonts.families.insert(family(name), stack);
        }
    }
    ctx.set_fonts(fonts);
}

pub fn heading(size: f32) -> FontId {
    FontId::new(size, family("Schibsted Grotesk"))
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn icon(size: f32) -> FontId {
    FontId::new(size, family("Material Symbols"))
}

pub fn style(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, body(14.));
        s.text_styles.insert(Button, body(13.));
        s.text_styles.insert(Heading, heading(21.));
        s.text_styles.insert(Monospace, mono(13.));
        s.spacing.interact_size.y = 32.;
        s.spacing.button_padding = vec2(10., 4.);
        s.spacing.item_spacing = vec2(8., 8.);
        let v = &mut s.visuals;
        v.panel_fill = INK;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1_f32, LINE);
        v.faint_bg_color = INSET;
        v.extreme_bg_color = INSET;
        v.text_edit_bg_color = Some(INSET);
        v.code_bg_color = INSET;
        v.override_text_color = Some(TEXT);
        v.weak_text_color = Some(MUTED);
        v.hyperlink_color = ORANGE;
        v.warn_fg_color = ORANGE;
        v.error_fg_color = Color32::from_rgb(255, 180, 171);
        v.selection.bg_fill = Color32::from_rgb(82, 48, 34);
        v.selection.stroke = Stroke::new(1_f32, ORANGE);
        v.text_cursor.stroke = Stroke::new(1.5_f32, ORANGE);
        v.window_corner_radius = 8.into();
        v.menu_corner_radius = 5.into();
        let widgets = &mut v.widgets;
        for (state, fill, border) in [
            (&mut widgets.noninteractive, PANEL, LINE),
            (&mut widgets.inactive, CONTROL, LINE),
            (&mut widgets.hovered, LINE, ORANGE),
            (&mut widgets.active, LINE, ORANGE),
            (&mut widgets.open, CONTROL, ORANGE),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1_f32, border);
            state.fg_stroke = Stroke::new(1_f32, TEXT);
            state.corner_radius = 4.into();
            state.expansion = 0.;
        }
    });
}

pub fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/phase-icon.png"))
        .expect("embedded Phase icon")
}

pub fn brand_mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(28., 28.), Sense::hover());
    let p = ui.painter();
    let at = |x, y| rect.min + vec2(x, y);
    p.rect_filled(rect.shrink(2.), 3, ORANGE);
    p.rect_filled(Rect::from_min_max(at(7., 2.), at(19., 11.)), 0, INK);
    p.rect_filled(Rect::from_min_max(at(14., 4.), at(17., 9.)), 0, ORANGE);
    p.rect_filled(Rect::from_min_max(at(6., 15.), at(22., 24.)), 1, INK);
    for (y, x) in [(18., 20.), (21., 17.)] {
        p.line_segment([at(8., y), at(x, y)], Stroke::new(1.5_f32, ORANGE));
    }
}

pub fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        brand_mark(ui);
        ui.label(RichText::new("Buddy").font(heading(20.)));
    });
}

pub fn primary(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label).strong().color(ACCENT_INK)).fill(ORANGE)
}

pub fn full_primary(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    let size = vec2(ui.available_width(), 40.);
    ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, primary(label)))
        .inner
}

/// Secondary navigation and dismissals keep their full hit area and focus outline.
pub fn quiet(label: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label).color(MUTED)).frame_when_inactive(false)
}

/// Keep filenames aligned while giving trailing controls room before truncating the path.
pub fn file_row(ui: &mut Ui, filename: impl FnOnce(&mut Ui), trailing: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            trailing(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), filename);
        });
    });
}

pub fn overflow_menu(ui: &mut Ui, label: &str, items: impl FnOnce(&mut Ui)) {
    let button = egui::Button::new("")
        .frame_when_inactive(false)
        .min_size(vec2(44., ui.spacing().interact_size.y));
    let (response, popup) = egui::containers::menu::MenuButton::from_button(button).ui(ui, items);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    let color = if response.hovered() || response.has_focus() || popup.is_some() {
        TEXT
    } else {
        MUTED
    };
    for offset in [-6., 0., 6.] {
        ui.painter()
            .circle_filled(response.rect.center() + vec2(offset, 0.), 1.7, color);
    }
    response.on_hover_text(label);
}

pub fn modal(id: &'static str) -> egui::Modal {
    egui::Modal::new(Id::new(id)).frame(panel().inner_margin(18))
}

pub fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1_f32, LINE))
        .corner_radius(8)
        .inner_margin(20)
}

pub fn well() -> egui::Frame {
    panel().fill(INSET).corner_radius(4).inner_margin(10)
}

pub fn input(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .desired_width(f32::INFINITY)
        .min_size(vec2(0., 38.))
        .margin(egui::Margin::symmetric(10, 6))
        .vertical_align(egui::Align::Center)
}

pub fn tab(label: &str, active: bool) -> egui::Button<'static> {
    if active {
        primary(label).selected(true)
    } else {
        quiet(label)
    }
}

/// Lay out related panels side by side when both have room for their controls.
pub fn split(ui: &mut Ui, left_share: f32, mut column: impl FnMut(&mut Ui, bool)) {
    if ui.available_width() < 660. {
        column(ui, true);
        ui.add_space(8.);
        column(ui, false);
        return;
    }
    let height = ui.clip_rect().height();
    ui.horizontal_top(|ui| {
        let gap = 16.;
        let total = ui.available_width() - gap;
        let left = (total * left_share).round();
        ui.spacing_mut().item_spacing.x = gap;
        for (width, first) in [(left, true), (total - left, false)] {
            ui.allocate_ui_with_layout(
                vec2(width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.x = 8.;
                    column(ui, first);
                },
            );
        }
    });
}

/// An empty track is useful during phases that have no measurable byte total.
pub fn traces(painter: &Painter, rect: Rect, progress: Option<f32>) {
    if !rect.is_positive() {
        return;
    }
    let track = painter.with_clip_rect(rect);
    let end = rect.left() + rect.width() * progress.unwrap_or(0.).clamp(0., 1.);
    let lit = track.with_clip_rect(Rect::from_min_max(rect.min, pos2(end, rect.bottom())));
    let x = rect.left() + rect.width() * 0.43;
    let rise = (rect.height() * 0.37).min(rect.width() * 0.2);
    let pitch = (rect.height() * 0.15).min(3.8);
    for i in -1..=1 {
        let y = rect.center().y + rise * 0.5 + i as f32 * pitch;
        let points = [
            pos2(rect.left(), y),
            pos2(x, y),
            pos2(x + rise * 1.3, y - rise),
            pos2(rect.right(), y - rise),
        ];
        for pair in points.windows(2) {
            track.line_segment([pair[0], pair[1]], Stroke::new(1.6_f32, LINE));
            if progress.is_some() {
                lit.line_segment([pair[0], pair[1]], Stroke::new(1.6_f32, ORANGE));
            }
        }
    }
}

/// The ID fixes the disk's angle and label for this game in tiles and banners.
pub fn disk(painter: &Painter, rect: Rect, id: &str) {
    let p = painter.with_clip_rect(rect);
    p.rect_filled(rect, 7, Color32::from_rgb(0x24, 0x21, 0x20));
    let seed = id
        .chars()
        .fold(5381_u32, |hash, c| hash.wrapping_mul(33) ^ c as u32);
    let side = (rect.width() * 0.4).min(rect.height() * 1.18);
    let center = rect.min + rect.size() * vec2(0.74, 0.54);
    let angle = egui::emath::Rot2::from_angle(((seed % 13) as f32 - 6.).to_radians());
    let point =
        |x: f32, y: f32| -> Pos2 { center + angle * (vec2(x - 50., y - 50.) * (side / 100.)) };
    let plate = |x, y, w, h, color| {
        p.add(Shape::convex_polygon(
            vec![
                point(x, y),
                point(x + w, y),
                point(x + w, y + h),
                point(x, y + h),
            ],
            color,
            Stroke::NONE,
        ));
    };
    let shell = [
        point(1., 1.),
        point(84., 1.),
        point(99., 16.),
        point(99., 98.),
        point(1., 98.),
    ];
    p.add(Shape::convex_polygon(
        shell.to_vec(),
        Color32::from_rgb(0x34, 0x31, 0x31),
        Stroke::new(1_f32, Color32::from_rgb(0x70, 0x67, 0x61)),
    ));
    let slot = Color32::from_gray(23);
    plate(21., 1., 54., 34., slot);
    plate(24., 1., 47., 31., Color32::from_rgb(0x77, 0x72, 0x6e));
    plate(53., 4., 10., 23., slot);
    plate(10., 49., 80., 44., Color32::from_rgb(0xc3, 0xb9, 0xa7));
    plate(10., 48., 80., 7., Color32::from_rgb(0x30, 0x2e, 0x2b));
    let bend = (25 + ((seed >> 8) % 38)) as f32;
    let step = if seed & 1 == 1 { -11. } else { 11. };
    for i in 0..3 {
        let y = 67. + i as f32 * 5.;
        p.add(Shape::line(
            vec![
                point(10., y),
                point(bend, y),
                point(bend + 15., y + step),
                point(90., y + step),
            ],
            Stroke::new((side * 0.02).max(1.), Color32::from_rgb(0xa7, 0x47, 0x20)),
        ));
    }
    plate(4., 88., 4., 5., slot);
    plate(92., 88., 4., 5., slot);
}
