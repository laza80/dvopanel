use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, TextStyle, Theme};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub pane: Color32,
    pub pane_border: Color32,
    pub accent: Color32,
    pub cursor: Color32,
    pub cursor_inactive: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub dir: Color32,
    pub exec: Color32,
    pub sel_text: Color32,
    pub sel_bg: Color32,
    pub button: Color32,
    pub button_hover: Color32,
    pub input: Color32,
    pub danger: Color32,
    pub archive: Color32,
    pub title: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(0x17, 0x1a, 0x20),
            pane: Color32::from_rgb(0x1f, 0x23, 0x2b),
            pane_border: Color32::from_rgb(0x2c, 0x31, 0x3c),
            accent: Color32::from_rgb(0x4c, 0x8d, 0xff),
            cursor: Color32::from_rgb(0x2b, 0x4f, 0x8f),
            cursor_inactive: Color32::from_rgb(0x34, 0x39, 0x45),
            hover: Color32::from_rgb(0x28, 0x2d, 0x37),
            text: Color32::from_rgb(0xd8, 0xdc, 0xe4),
            weak: Color32::from_rgb(0x84, 0x8c, 0x9c),
            dir: Color32::from_rgb(0x9c, 0xc2, 0xff),
            exec: Color32::from_rgb(0x8f, 0xd8, 0x9a),
            sel_text: Color32::from_rgb(0xff, 0xc2, 0x5c),
            sel_bg: Color32::from_rgb(0x3a, 0x32, 0x22),
            button: Color32::from_rgb(0x29, 0x2e, 0x38),
            button_hover: Color32::from_rgb(0x34, 0x3a, 0x47),
            input: Color32::from_rgb(0x14, 0x17, 0x1c),
            danger: Color32::from_rgb(0xe0, 0x5a, 0x5a),
            archive: Color32::from_rgb(0xc9, 0xa8, 0xff),
            title: Color32::from_rgb(0x12, 0x14, 0x19),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(0xe9, 0xec, 0xf1),
            pane: Color32::from_rgb(0xfb, 0xfc, 0xfd),
            pane_border: Color32::from_rgb(0xd3, 0xd8, 0xe0),
            accent: Color32::from_rgb(0x2f, 0x6f, 0xe8),
            cursor: Color32::from_rgb(0xc9, 0xdb, 0xff),
            cursor_inactive: Color32::from_rgb(0xe2, 0xe6, 0xec),
            hover: Color32::from_rgb(0xf0, 0xf3, 0xf7),
            text: Color32::from_rgb(0x22, 0x26, 0x2e),
            weak: Color32::from_rgb(0x74, 0x7c, 0x8a),
            dir: Color32::from_rgb(0x1d, 0x4f, 0xb5),
            exec: Color32::from_rgb(0x1c, 0x7a, 0x34),
            sel_text: Color32::from_rgb(0xb3, 0x5c, 0x00),
            sel_bg: Color32::from_rgb(0xff, 0xef, 0xd6),
            button: Color32::from_rgb(0xf4, 0xf6, 0xf9),
            button_hover: Color32::from_rgb(0xe3, 0xe8, 0xef),
            input: Color32::from_rgb(0xff, 0xff, 0xff),
            danger: Color32::from_rgb(0xc8, 0x32, 0x32),
            archive: Color32::from_rgb(0x7b, 0x3f, 0xc4),
            title: Color32::from_rgb(0xdc, 0xe0, 0xe7),
        }
    }
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.pane;
    v.extreme_bg_color = p.input;
    v.text_edit_bg_color = Some(p.input);
    v.selection.bg_fill = p.accent.gamma_multiply(0.6);
    v.hyperlink_color = p.accent;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke.color = p.pane_border;
    v.override_text_color = Some(p.text);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.inactive.bg_fill = p.button;
    v.widgets.inactive.weak_bg_fill = p.button;
    v.widgets.hovered.bg_fill = p.button_hover;
    v.widgets.hovered.weak_bg_fill = p.button_hover;
    v.widgets.hovered.bg_stroke.color = p.pane_border;
    v.widgets.active.bg_fill = p.accent.gamma_multiply(0.5);
    v.widgets.active.weak_bg_fill = p.accent.gamma_multiply(0.5);
    v.widgets.noninteractive.bg_stroke.color = p.pane_border;

    let theme = if dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, v);
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(18.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
    });
}

/// Ako postoji KDE-ov podrazumevani font (Noto Sans), koristi njega.
pub fn load_fonts(ctx: &egui::Context) {
    let candidates = [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    let mut fonts = FontDefinitions::default();
    for c in candidates {
        if let Ok(bytes) = std::fs::read(c) {
            fonts
                .font_data
                .insert("system".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "system".into());
            break;
        }
    }
    ctx.set_fonts(fonts);
}
