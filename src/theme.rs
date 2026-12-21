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
    /// Puna (neprovidna) boja za dijaloge i menije.
    pub popup: Color32,
}

impl Palette {
    /// Pozadine (prozor, paneli, naslovna traka) sa datom neprozirnošću 0–1; tekst ostaje pun.
    pub fn with_opacity(mut self, a: f32) -> Self {
        let a = a.clamp(0.0, 1.0);
        let f = |c: Color32| {
            let [r, g, b, _] = c.to_srgba_unmultiplied();
            Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
        };
        self.bg = f(self.bg);
        self.pane = f(self.pane);
        self.title = f(self.title);
        self
    }
}

pub fn palette(dark: bool, xmas: bool) -> Palette {
    if xmas {
        return xmas_palette(dark);
    }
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
            popup: Color32::from_rgb(0x1f, 0x23, 0x2b),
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
            popup: Color32::from_rgb(0xfb, 0xfc, 0xfd),
        }
    }
}

pub fn apply(ctx: &egui::Context, dark: bool, xmas: bool) {
    let p = palette(dark, xmas);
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

/// Božićna varijanta: iste površine, topla crvena umesto plave, zeleni folderi, zlatna selekcija.
fn xmas_palette(dark: bool) -> Palette {
    let mut p = palette(dark, false);
    if dark {
        p.bg = Color32::from_rgb(0x16, 0x19, 0x1d);
        p.pane = Color32::from_rgb(0x1e, 0x22, 0x27);
        p.title = Color32::from_rgb(0x12, 0x15, 0x18);
        p.accent = Color32::from_rgb(0xd2, 0x4b, 0x4b);
        p.cursor = Color32::from_rgb(0x5e, 0x26, 0x2b);
        p.cursor_inactive = Color32::from_rgb(0x36, 0x2f, 0x33);
        p.dir = Color32::from_rgb(0x8f, 0xcf, 0x9c);
        p.exec = Color32::from_rgb(0xb5, 0xd8, 0x8c);
        p.sel_text = Color32::from_rgb(0xff, 0xcf, 0x6e);
        p.sel_bg = Color32::from_rgb(0x3a, 0x32, 0x1f);
        p.danger = Color32::from_rgb(0xff, 0x7a, 0x50);
    } else {
        p.bg = Color32::from_rgb(0xec, 0xee, 0xea);
        p.pane = Color32::from_rgb(0xfc, 0xfc, 0xfa);
        p.title = Color32::from_rgb(0xdf, 0xe3, 0xdc);
        p.accent = Color32::from_rgb(0xb3, 0x2d, 0x35);
        p.cursor = Color32::from_rgb(0xf5, 0xd5, 0xd6);
        p.cursor_inactive = Color32::from_rgb(0xe6, 0xe6, 0xe2);
        p.dir = Color32::from_rgb(0x1d, 0x6e, 0x3a);
        p.exec = Color32::from_rgb(0x4a, 0x7a, 0x12);
        p.sel_text = Color32::from_rgb(0xa8, 0x62, 0x00);
        p.sel_bg = Color32::from_rgb(0xfb, 0xee, 0xd2);
        p.danger = Color32::from_rgb(0xd9, 0x5a, 0x20);
    }
    p.popup = p.pane;
    p
}

/// Diskretni ukras naslovne trake: venac sa lampicama i sitan sneg.
pub fn paint_xmas(p: &egui::Painter, rect: egui::Rect, time: f64, dark: bool) {
    use egui::{pos2, Stroke};
    // sneg: tačkice koje polako padaju, pozicije su determinističke
    let flakes = 28;
    for i in 0..flakes {
        let fi = i as f64;
        let seed = (fi * 12.9898).sin() * 43758.5453;
        let fx = seed - seed.floor();
        let speed = 3.0 + 4.0 * ((fi * 7.1).sin().abs());
        let y = ((time * speed + fi * 13.0) % (rect.height() as f64 + 6.0)) as f32 - 3.0;
        let drift = ((time * 0.6 + fi).sin() * 4.0) as f32;
        let x = rect.left() + (fx as f32) * rect.width() + drift;
        let r = 0.8 + ((fi * 3.3).sin().abs() as f32) * 0.9;
        let a = if dark { 70 } else { 120 };
        let c = if dark { Color32::from_white_alpha(a) } else { Color32::from_rgba_unmultiplied(0x9a, 0xa8, 0xb8, a) };
        p.circle_filled(pos2(x, rect.top() + y), r, c);
    }
    // venac: blaga linija uz donju ivicu sa lampicama
    let y0 = rect.bottom() - 4.0;
    let n = ((rect.width() / 46.0) as usize).max(4);
    let step = rect.width() / n as f32;
    let wire = if dark { Color32::from_rgb(0x2e, 0x4a, 0x36) } else { Color32::from_rgb(0x9b, 0xb8, 0x9f) };
    let mut prev = pos2(rect.left(), y0 - 3.0);
    for k in 0..=n * 4 {
        let x = rect.left() + k as f32 * step / 4.0;
        let ph = (k % 4) as f32 / 4.0 * std::f32::consts::TAU;
        let pt = pos2(x, y0 - 3.0 + 2.5 * ph.sin().abs());
        p.line_segment([prev, pt], Stroke::new(1.0, wire));
        prev = pt;
    }
    let colors = [
        Color32::from_rgb(0xe0, 0x4b, 0x4b),
        Color32::from_rgb(0xf2, 0xc1, 0x4e),
        Color32::from_rgb(0x5c, 0xb8, 0x6c),
        Color32::from_rgb(0x6c, 0x9c, 0xe8),
    ];
    for k in 0..n {
        let x = rect.left() + (k as f32 + 0.5) * step;
        let tw = (0.55 + 0.45 * ((time * 1.3 + k as f64 * 1.7).sin())) as f32;
        let c = colors[k % colors.len()];
        p.circle_filled(pos2(x, y0 - 0.5), 5.0, c.gamma_multiply(0.18 * tw));
        p.circle_filled(pos2(x, y0 - 0.5), 2.2, c.gamma_multiply(0.55 + 0.45 * tw));
    }
}

#[cfg(windows)]
const DEFAULT_FONTS: [&str; 3] = ["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\arial.ttf", "C:\\Windows\\Fonts\\tahoma.ttf"];
#[cfg(not(windows))]
const DEFAULT_FONTS: [&str; 5] = [
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

/// Font za liste u panelima (menja se u Podešavanjima, kao i veličina); ostatak interfejsa je fiksan.
pub fn panel_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("panel".into()))
}

/// Fontovi: interfejs uvek koristi sistemski podrazumevani font (Noto Sans / Segoe UI),
/// a liste u panelima `panel` porodicu: izabrani font ili isti podrazumevani.
/// Vraća false ako izabrani font ne može da se učita.
pub fn load_fonts(ctx: &egui::Context, panel: Option<&std::path::Path>) -> bool {
    let mut fonts = FontDefinitions::default();
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut ui_fam = fallback.clone();
    if let Some(b) = DEFAULT_FONTS.iter().find_map(|c| std::fs::read(c).ok()) {
        fonts.font_data.insert("system".into(), Arc::new(FontData::from_owned(b)));
        ui_fam.insert(0, "system".into());
    }
    let mut panel_fam = ui_fam.clone();
    let mut ok = true;
    if let Some(p) = panel {
        match std::fs::read(p) {
            Ok(b) => {
                fonts.font_data.insert("panel".into(), Arc::new(FontData::from_owned(b)));
                panel_fam.insert(0, "panel".into());
            }
            Err(_) => ok = false,
        }
    }
    fonts.families.insert(FontFamily::Proportional, ui_fam);
    fonts.families.insert(FontFamily::Name("panel".into()), panel_fam);
    ctx.set_fonts(fonts);
    ok
}

/// Windows: fontovi iz sistemskog i korisničkog foldera, imena iz samih fajlova.
#[cfg(windows)]
pub fn system_fonts() -> Vec<(String, std::path::PathBuf)> {
    let mut dirs = vec![std::path::PathBuf::from("C:\\Windows\\Fonts")];
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(std::path::PathBuf::from(l).join("Microsoft\\Windows\\Fonts"));
    }
    let mut best: std::collections::BTreeMap<String, (u8, std::path::PathBuf)> = Default::default();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext != "ttf" && ext != "otf" {
                continue;
            }
            let Ok(data) = std::fs::read(&p) else { continue };
            let Ok(face) = ttf_parser::Face::parse(&data, 0) else { continue };
            let name = |id: u16| {
                face.names().into_iter().filter(|n| n.name_id == id).find_map(|n| n.to_string())
            };
            let Some(fam) = name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(ttf_parser::name_id::FAMILY)) else { continue };
            let st = name(ttf_parser::name_id::TYPOGRAPHIC_SUBFAMILY)
                .or_else(|| name(ttf_parser::name_id::SUBFAMILY))
                .unwrap_or_default()
                .to_lowercase();
            let score = if st == "regular" || st == "normal" || st == "book" || st == "roman" { 0 } else if st.contains("bold") || st.contains("italic") { 9 } else { 1 };
            let e = best.entry(fam).or_insert((u8::MAX, Default::default()));
            if score < e.0 {
                *e = (score, p.clone());
            }
        }
    }
    best.into_iter().filter(|(_, (s, _))| *s < 9).map(|(f, (_, p))| (f, p)).collect()
}

/// Fontovi instalirani na sistemu (porodica, fajl regularnog stila), preko fc-list.
#[cfg(not(windows))]
pub fn system_fonts() -> Vec<(String, std::path::PathBuf)> {
    let out = std::process::Command::new("fc-list")
        .args(["--format", "%{family[0]}|%{style[0]}|%{file}\n"])
        .output();
    let Ok(out) = out else { return vec![] };
    let mut best: std::collections::BTreeMap<String, (u8, std::path::PathBuf)> = Default::default();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut it = line.splitn(3, '|');
        let (Some(fam), Some(style), Some(file)) = (it.next(), it.next(), it.next()) else { continue };
        let low = file.to_lowercase();
        if !(low.ends_with(".ttf") || low.ends_with(".otf")) || fam.trim().is_empty() {
            continue;
        }
        let st = style.to_lowercase();
        let score = if st == "regular" || st == "book" || st == "normal" || st == "roman" {
            0
        } else if !st.contains("bold") && !st.contains("italic") && !st.contains("oblique") && !st.contains("light") && !st.contains("thin") {
            1
        } else {
            9
        };
        let e = best.entry(fam.to_string()).or_insert((u8::MAX, Default::default()));
        if score < e.0 {
            *e = (score, std::path::PathBuf::from(file));
        }
    }
    best.into_iter().filter(|(_, (s, _))| *s < 9).map(|(f, (_, p))| (f, p)).collect()
}
