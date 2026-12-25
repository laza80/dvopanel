//! Ugrađeni terminal (donji panel): PTY + vt100 emulacija, crtanje u egui.

use crate::i18n::t;
use crate::theme::Palette;
use eframe::egui::{self, Color32, Event, FontId, Key, Modifiers, Rect, Sense, Ui};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const SCROLLBACK: usize = 5000;

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

pub struct Term {
    parser: Arc<Mutex<vt100::Parser>>,
    master: Box<dyn MasterPty + Send>,
    writer: Writer,
    child: Box<dyn Child + Send + Sync>,
    alive: Arc<AtomicBool>,
    size: (u16, u16),
    /// Folder u koji je terminal poslednji put poslat.
    pub synced: PathBuf,
}

fn nz(v: u16) -> NonZeroU16 {
    NonZeroU16::new(v.max(1)).unwrap()
}

fn shell() -> CommandBuilder {
    #[cfg(windows)]
    {
        let prog = if crate::util::find_in_path("pwsh.exe").is_some() { "pwsh.exe" } else { "powershell.exe" };
        let mut c = CommandBuilder::new(prog);
        c.arg("-NoLogo");
        c
    }
    #[cfg(not(windows))]
    {
        let sh = std::env::var("SHELL").ok().filter(|s| Path::new(s).exists()).unwrap_or_else(|| "/bin/bash".into());
        let mut c = CommandBuilder::new(sh);
        c.env("TERM", "xterm-256color");
        c.env("COLORTERM", "truecolor");
        c
    }
}

/// Odgovara na upit pozicije kursora (ESC[6n) — ConPTY na Windows-u ga šalje pri pokretanju.
fn answer_queries(data: &[u8], parser: &Mutex<vt100::Parser>, w: &Writer) {
    let n = data.windows(4).filter(|x| x == b"\x1b[6n").count();
    for _ in 0..n {
        let (r, c) = parser.lock().unwrap().screen().cursor_position();
        let _ = w.lock().unwrap().write_all(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
    }
    if data.windows(3).any(|x| x == b"\x1b[c") || data.windows(4).any(|x| x == b"\x1b[0c") {
        let _ = w.lock().unwrap().write_all(b"\x1b[?62;22c");
    }
}

impl Term {
    pub fn new(dir: &Path, rows: u16, cols: u16, ctx: &egui::Context) -> Result<Term, String> {
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())?;
        let mut cmd = shell();
        cmd.cwd(dir);
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer: Writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(|e| e.to_string())?));
        let parser = Arc::new(Mutex::new(vt100::Parser::new(nz(rows), nz(cols), SCROLLBACK)));
        let alive = Arc::new(AtomicBool::new(true));
        {
            let (parser, alive, ctx, w) = (parser.clone(), alive.clone(), ctx.clone(), writer.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 16384];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            parser.lock().unwrap().process(&buf[..n]);
                            answer_queries(&buf[..n], &parser, &w);
                            ctx.request_repaint();
                        }
                    }
                }
                alive.store(false, Ordering::Relaxed);
                ctx.request_repaint();
            });
        }
        Ok(Term { parser, master: pair.master, writer, child, alive, size: (rows, cols), synced: dir.to_path_buf() })
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn send(&self, b: &[u8]) {
        let mut w = self.writer.lock().unwrap();
        let _ = w.write_all(b);
        let _ = w.flush();
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        if (rows, cols) == self.size || rows == 0 || cols == 0 {
            return;
        }
        self.size = (rows, cols);
        self.parser.lock().unwrap().set_size(nz(rows), nz(cols));
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }

    /// Da li ljuska čeka komandu (u prvom planu nije neki drugi program).
    pub fn idle(&self) -> bool {
        #[cfg(unix)]
        {
            match (self.master.process_group_leader(), self.child.process_id()) {
                (Some(pg), Some(pid)) => pg as u32 == pid,
                _ => true,
            }
        }
        #[cfg(not(unix))]
        {
            true
        }
    }

    /// Prebacuje ljusku u dati folder (samo ako ne radi neki drugi program).
    pub fn sync_dir(&mut self, dir: &Path) {
        if self.synced == dir || !self.alive() || !self.idle() {
            return;
        }
        self.synced = dir.to_path_buf();
        let p = dir.to_string_lossy().replace('\'', if cfg!(windows) { "''" } else { "'\\''" });
        // Ctrl+U briše započetu liniju; razmak na početku = ne ide u istoriju (bash/zsh)
        let cmd = if cfg!(windows) {
            format!("\x1b cd -LiteralPath '{p}'\r")
        } else {
            format!("\x15 cd -- '{p}'\r")
        };
        self.send(cmd.as_bytes());
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// Tekst ekrana (za kopiranje).
    pub fn contents(&self) -> String {
        self.parser.lock().unwrap().screen().contents()
    }

    /// Obrađuje tastaturu kad terminal ima fokus. Događaji se uklanjaju iz ulaza.
    pub fn handle_input(&mut self, ctx: &egui::Context) {
        let app_cursor = self.parser.lock().unwrap().screen().application_cursor();
        let bracketed = self.parser.lock().unwrap().screen().bracketed_paste();
        let mut out: Vec<u8> = Vec::new();
        let mut copy = false;
        ctx.input_mut(|i| {
            let mods = i.modifiers;
            i.events.retain(|e| {
                match e {
                    Event::Text(s) => {
                        // obično kucanje ili AltGr (Ctrl+Alt); samo Alt ide kao ESC+slovo
                        if mods.ctrl == mods.alt {
                            out.extend_from_slice(s.as_bytes());
                        }
                    }
                    Event::Copy => {
                        if mods.shift {
                            copy = true;
                        } else {
                            out.push(0x03);
                        }
                    }
                    Event::Cut => out.push(0x18),
                    Event::Paste(s) => {
                        if bracketed {
                            out.extend_from_slice(b"\x1b[200~");
                        }
                        out.extend_from_slice(s.replace("\r\n", "\r").replace('\n', "\r").as_bytes());
                        if bracketed {
                            out.extend_from_slice(b"\x1b[201~");
                        }
                    }
                    Event::Key { key, pressed: true, modifiers, .. } => {
                        if let Some(b) = key_bytes(*key, *modifiers, app_cursor) {
                            out.extend_from_slice(&b);
                        } else {
                            // Ctrl+Shift+V i Ctrl+V stižu kao Paste; ostale tastere puštamo
                            return true;
                        }
                    }
                    Event::Key { .. } => {}
                    _ => return true,
                }
                false
            });
        });
        if copy {
            ctx.copy_text(self.contents().trim_end().to_string());
        }
        if !out.is_empty() {
            self.parser.lock().unwrap().screen_mut().set_scrollback(0);
            self.send(&out);
        }
    }

    /// Crta terminal u dati prostor i vraća odgovor (klik = fokus).
    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, focused: bool, font_size: f32) -> egui::Response {
        let font = FontId::monospace(font_size);
        let cw = ui.painter().layout_no_wrap("M".into(), font.clone(), pal.text).size().x.max(1.0);
        let ch = (font_size * 1.3).round();
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let inner = rect.shrink2(egui::vec2(6.0, 4.0));
        let cols = ((inner.width() / cw).floor() as u16).max(10);
        let rows = ((inner.height() / ch).floor() as u16).max(2);
        self.resize(rows, cols);

        // točkić = istorija ekrana
        if resp.hovered() {
            let dy: f32 = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        Event::MouseWheel { unit, delta, modifiers, .. } if !modifiers.ctrl => Some(match unit {
                            egui::MouseWheelUnit::Point => delta.y / ch,
                            egui::MouseWheelUnit::Line => delta.y,
                            egui::MouseWheelUnit::Page => delta.y * rows as f32,
                        }),
                        _ => None,
                    })
                    .sum()
            });
            if dy != 0.0 {
                let mut p = self.parser.lock().unwrap();
                let alt = p.screen().alternate_screen();
                let lines = dy.round() as i32;
                if alt {
                    drop(p);
                    let seq: &[u8] = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                    for _ in 0..lines.unsigned_abs().min(10) {
                        self.send(seq);
                    }
                } else if lines != 0 {
                    let cur = p.screen().scrollback() as i32;
                    p.screen_mut().set_scrollback((cur + lines * 3).max(0) as usize);
                }
            }
        }

        let painter = ui.painter_at(rect);
        let p = self.parser.lock().unwrap();
        let s = p.screen();
        let def_fg = pal.text;
        for r in 0..rows {
            let y = inner.top() + r as f32 * ch;
            let mut c = 0u16;
            while c < cols {
                let Some(cell) = s.cell(r, c) else { break };
                let (mut fg, mut bg) = (color(cell.fgcolor(), def_fg, true, cell.bold()), color(cell.bgcolor(), Color32::TRANSPARENT, false, false));
                if cell.inverse() {
                    let f = if fg == Color32::TRANSPARENT { pal.pane } else { fg };
                    fg = if bg == Color32::TRANSPARENT { pal.pane.to_opaque() } else { bg };
                    bg = f;
                }
                if cell.dim() {
                    fg = fg.gamma_multiply(0.6);
                }
                let w = if cell.is_wide() { 2 } else { 1 };
                let x = inner.left() + c as f32 * cw;
                let cr = Rect::from_min_size(egui::pos2(x, y), egui::vec2(cw * w as f32, ch));
                if bg != Color32::TRANSPARENT {
                    painter.rect_filled(cr, 0.0, bg);
                }
                let txt = cell.contents();
                if !txt.is_empty() && txt != " " {
                    painter.text(egui::pos2(x, y + ch * 0.5), egui::Align2::LEFT_CENTER, txt, font.clone(), fg);
                }
                if cell.underline() {
                    painter.hline(cr.x_range(), cr.bottom() - 1.5, egui::Stroke::new(1.0, fg));
                }
                c += w;
            }
        }
        // kursor
        if s.scrollback() == 0 && !s.hide_cursor() && self.alive() {
            let (r, c) = s.cursor_position();
            let cr = Rect::from_min_size(egui::pos2(inner.left() + c as f32 * cw, inner.top() + r as f32 * ch), egui::vec2(cw, ch));
            if focused {
                painter.rect_filled(cr, 1.0, pal.accent.gamma_multiply(0.75));
                if let Some(cell) = s.cell(r, c) {
                    let txt = cell.contents();
                    if !txt.is_empty() {
                        painter.text(egui::pos2(cr.left(), cr.center().y), egui::Align2::LEFT_CENTER, txt, font.clone(), Color32::WHITE);
                    }
                }
            } else {
                painter.rect_stroke(cr.shrink(0.5), 1.0, egui::Stroke::new(1.0, pal.weak), egui::StrokeKind::Inside);
            }
        }
        if s.scrollback() > 0 {
            let txt = format!("↑ {}", s.scrollback());
            painter.text(rect.right_top() + egui::vec2(-8.0, 4.0), egui::Align2::RIGHT_TOP, txt, FontId::proportional(11.5), pal.weak);
        }
        drop(p);
        if !self.alive() {
            painter.text(
                rect.center_bottom() - egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_BOTTOM,
                t("Ljuska je završila rad. Pritisni Enter za novu."),
                FontId::proportional(12.5),
                pal.weak,
            );
        }
        resp
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        self.kill();
    }
}

fn key_bytes(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let csi = |s: &str| -> Vec<u8> { format!("\x1b[{s}").into_bytes() };
    // modifikator za strelice: 2=Shift 3=Alt 5=Ctrl
    let modn = 1 + (m.shift as u8) + 2 * (m.alt as u8) + 4 * (m.ctrl as u8);
    let arrow = |c: char| -> Vec<u8> {
        if modn > 1 {
            format!("\x1b[1;{modn}{c}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if modn > 1 { format!("\x1b[{n};{modn}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() }
    };
    let b = match key {
        Key::Enter => vec![b'\r'],
        Key::Backspace => {
            if m.ctrl { vec![0x08] } else if m.alt { vec![0x1b, 0x7f] } else { vec![0x7f] }
        }
        Key::Tab => {
            if m.shift { csi("Z") } else { vec![b'\t'] }
        }
        Key::Escape => vec![0x1b],
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => arrow('H'),
        Key::End => arrow('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => b"\x1bOP".to_vec(),
        Key::F2 => b"\x1bOQ".to_vec(),
        Key::F3 => b"\x1bOR".to_vec(),
        Key::F4 => b"\x1bOS".to_vec(),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        _ => {
            if m.ctrl && !m.shift && !m.alt {
                // Ctrl+slovo → kontrolni znak (Ctrl+C/X/V stižu kao Copy/Cut/Paste)
                let name = key.name();
                if name.len() == 1 {
                    let ch = name.as_bytes()[0].to_ascii_lowercase();
                    if ch.is_ascii_lowercase() {
                        return Some(vec![ch & 0x1f]);
                    }
                }
                match key {
                    Key::OpenBracket => return Some(vec![0x1b]),
                    Key::Backslash => return Some(vec![0x1c]),
                    Key::CloseBracket => return Some(vec![0x1d]),
                    Key::Space => return Some(vec![0x00]),
                    _ => {}
                }
            }
            if m.alt && !m.ctrl {
                // Alt+slovo → ESC + slovo
                let name = key.name();
                if name.len() == 1 {
                    let mut ch = name.as_bytes()[0].to_ascii_lowercase();
                    if m.shift {
                        ch = ch.to_ascii_uppercase();
                    }
                    return Some(vec![0x1b, ch]);
                }
            }
            return None;
        }
    };
    Some(b)
}

const ANSI: [(u8, u8, u8); 16] = [
    (0x1e, 0x22, 0x2a),
    (0xe0, 0x6c, 0x75),
    (0x98, 0xc3, 0x79),
    (0xe5, 0xc0, 0x7b),
    (0x61, 0xaf, 0xef),
    (0xc6, 0x78, 0xdd),
    (0x56, 0xb6, 0xc2),
    (0xc8, 0xcc, 0xd4),
    (0x5c, 0x63, 0x70),
    (0xff, 0x7b, 0x86),
    (0xb5, 0xe8, 0x90),
    (0xff, 0xd6, 0x8a),
    (0x82, 0xc4, 0xff),
    (0xe0, 0x9c, 0xf0),
    (0x7f, 0xd8, 0xe4),
    (0xf0, 0xf2, 0xf5),
];

fn color(c: vt100::Color, default: Color32, fg: bool, bold: bool) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => {
            let i = if fg && bold && i < 8 { i + 8 } else { i };
            idx_color(i)
        }
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

fn idx_color(i: u8) -> Color32 {
    if i < 16 {
        let (r, g, b) = ANSI[i as usize];
        return Color32::from_rgb(r, g, b);
    }
    if i >= 232 {
        let v = 8 + (i - 232) * 10;
        return Color32::from_rgb(v, v, v);
    }
    let i = i - 16;
    let lv = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
    Color32::from_rgb(lv(i / 36), lv((i / 6) % 6), lv(i % 6))
}
