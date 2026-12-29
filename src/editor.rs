//! Ugrađeni pregled (F3) i izmena (F4) fajlova kao teksta.

use crate::i18n::t;
use crate::theme::Palette;
use eframe::egui::{self, text_selection::CCursorRange, Align, FontId, Key, Layout, Modifiers, RichText, TextEdit, Ui};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Do ove veličine se koristi pravi editor (selekcija, kopiranje, izmena).
const EDIT_MAX: u64 = 2 * 1024 * 1024;
/// Pregled velikih fajlova: učitava se najviše ovoliko.
const VIEW_MAX: u64 = 64 * 1024 * 1024;

pub enum Out {
    None,
    Close,
    Save,
}

pub struct Editor {
    pub path: PathBuf,
    text: String,
    saved: String,
    /// Veliki fajl: samo pregled po redovima.
    lines: Option<Vec<(usize, usize)>>,
    pub editable: bool,
    crlf: bool,
    notes: Vec<String>,
    find: String,
    find_open: bool,
    find_focus: bool,
    pending_sel: Option<(usize, usize)>,
    focus_text: bool,
    confirm_close: bool,
    pos: (usize, usize),
    /// Kursor i početak selekcije (indeksi znakova).
    cur: usize,
    sel_lo: usize,
    status: Option<String>,
}

impl Editor {
    pub fn open(path: &Path, want_edit: bool) -> Result<Editor, String> {
        let md = std::fs::metadata(path).map_err(|e| e.to_string())?;
        if md.is_dir() {
            return Err(t("Izabrana stavka je folder.").into());
        }
        let size = md.len();
        let mut buf = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(VIEW_MAX).read_to_end(&mut buf))
            .map_err(|e| e.to_string())?;
        let mut notes = Vec::new();
        let binary = buf.iter().take(65536).any(|&b| b == 0);
        let (mut text, utf8) = match String::from_utf8(buf) {
            Ok(s) => (s, true),
            Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), false),
        };
        if binary {
            // NUL i ostali kontrolni znakovi bi pokvarili prikaz
            text = text
                .chars()
                .map(|c| if c.is_control() && c != '\n' && c != '\t' && c != '\r' { '·' } else { c })
                .collect();
            notes.push(t("Binarni fajl — prikazan kao tekst, samo za čitanje.").into());
        } else if !utf8 {
            notes.push(t("Fajl nije u UTF-8 kodiranju — neki znakovi su zamenjeni, samo za čitanje.").into());
        }
        let truncated = size > VIEW_MAX;
        if truncated {
            notes.push(crate::tr!("Prikazano je prvih {} od {}.", crate::util::human_size(VIEW_MAX), crate::util::human_size(size)));
        }
        let crlf = text.contains("\r\n");
        if crlf {
            text = text.replace("\r\n", "\n");
        }
        let big = size > EDIT_MAX;
        let mut editable = want_edit && !binary && utf8 && !truncated && !big;
        if want_edit && big && !binary {
            notes.push(crate::tr!("Fajl je veći od {} — otvoren samo za čitanje.", crate::util::human_size(EDIT_MAX)));
        }
        if want_edit && md.permissions().readonly() && cfg!(windows) {
            editable = false;
            notes.push(t("Fajl je označen samo za čitanje.").into());
        }
        let lines = big.then(|| {
            let mut v = Vec::new();
            let mut s = 0;
            for (i, b) in text.bytes().enumerate() {
                if b == b'\n' {
                    v.push((s, i));
                    s = i + 1;
                }
            }
            v.push((s, text.len()));
            v
        });
        Ok(Editor {
            path: path.to_path_buf(),
            saved: text.clone(),
            text,
            lines,
            editable,
            crlf,
            notes,
            find: String::new(),
            find_open: false,
            find_focus: false,
            pending_sel: None,
            focus_text: true,
            confirm_close: false,
            pos: (1, 1),
            cur: 0,
            sel_lo: 0,
            status: None,
        })
    }

    pub fn dirty(&self) -> bool {
        self.editable && self.text != self.saved
    }

    /// Sadržaj za upis (sa originalnim krajevima redova).
    pub fn bytes(&self) -> Vec<u8> {
        if self.crlf { self.text.replace('\n', "\r\n").into_bytes() } else { self.text.clone().into_bytes() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn mark_saved(&mut self, text: String, msg: &str) {
        self.saved = text;
        self.status = Some(msg.to_string());
    }

    pub fn set_status(&mut self, msg: Option<&str>) {
        self.status = msg.map(String::from);
    }

    fn find_next(&mut self, back: bool) {
        if self.find.is_empty() {
            return;
        }
        let hay = self.text.to_lowercase();
        let needle = self.find.to_lowercase();
        // lowercase može da promeni dužinu (retko); tada tražimo u originalu
        let (hay, needle) = if hay.len() == self.text.len() { (hay, needle) } else { (self.text.clone(), self.find.clone()) };
        let cur = self.byte_at_char(self.cur).min(hay.len());
        let lo = self.byte_at_char(self.sel_lo).min(hay.len());
        let found = if back {
            hay[..lo].rfind(&needle).or_else(|| hay.rfind(&needle))
        } else {
            hay.get(cur..).and_then(|s| s.find(&needle)).map(|i| i + cur).or_else(|| hay.find(&needle))
        };
        match found {
            Some(b) => {
                let a = self.text[..b].chars().count();
                let n = self.text[b..b + needle.len()].chars().count();
                self.pending_sel = Some((a, a + n));
                self.sel_lo = a;
                self.cur = a + n;
                self.focus_text = true;
                self.status = None;
            }
            None => self.status = Some(crate::tr!("Nije pronađeno: „{}”", self.find)),
        }
    }

    fn byte_at_char(&self, c: usize) -> usize {
        self.text.char_indices().nth(c).map(|(b, _)| b).unwrap_or(self.text.len())
    }

    /// `blocked`: iznad editora je dijalog, pa prečice pripadaju njemu.
    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette, blocked: bool) -> Out {
        let mut out = Out::None;
        let (save, esc, find, next, prev) = if blocked { Default::default() } else { ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::CTRL, Key::S),
                i.consume_key(Modifiers::NONE, Key::Escape),
                i.consume_key(Modifiers::CTRL, Key::F),
                i.consume_key(Modifiers::NONE, Key::F3),
                i.consume_key(Modifiers::SHIFT, Key::F3),
            )
        }) };
        if save && self.dirty() {
            out = Out::Save;
        }
        if find {
            self.find_open = true;
            self.find_focus = true;
        }
        if next {
            if self.find.is_empty() {
                self.find_open = true;
                self.find_focus = true;
            } else {
                self.find_next(false);
            }
        }
        if prev {
            self.find_next(true);
        }
        if esc {
            if self.confirm_close {
                self.confirm_close = false;
            } else if self.find_open && self.find_focus_has(ui) {
                self.find_open = false;
                self.focus_text = true;
            } else if self.dirty() {
                self.confirm_close = true;
            } else {
                return Out::Close;
            }
        }

        egui::Frame::new()
            .fill(pal.pane)
            .corner_radius(10)
            .stroke(egui::Stroke::new(1.0, pal.pane_border))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                // zaglavlje
                ui.horizontal(|ui| {
                    let title = if self.editable { t("Izmena") } else { t("Pregled") };
                    ui.label(RichText::new(title).strong());
                    let mut name = self.path.display().to_string();
                    if self.dirty() {
                        name.push_str("  ●");
                    }
                    ui.label(RichText::new(name).color(pal.weak));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t("Zatvori  (Esc)")).clicked() {
                            if self.dirty() {
                                self.confirm_close = true;
                            } else {
                                out = Out::Close;
                            }
                        }
                        if self.editable && ui.add_enabled(self.dirty(), egui::Button::new(t("Sačuvaj  (Ctrl+S)"))).clicked() {
                            out = Out::Save;
                        }
                        if ui.button(t("Traži  (Ctrl+F)")).clicked() {
                            self.find_open = !self.find_open;
                            self.find_focus = self.find_open;
                        }
                    });
                });
                for n in &self.notes {
                    ui.label(RichText::new(format!("ⓘ {n}")).color(pal.archive).small());
                }
                if self.confirm_close {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("Izmene nisu sačuvane.")).color(pal.danger));
                        if ui.button(t("Sačuvaj i zatvori")).clicked() {
                            out = Out::Save;
                            self.confirm_close = false;
                            self.status = Some("close".into());
                        }
                        if ui.button(t("Odbaci izmene")).clicked() {
                            out = Out::Close;
                        }
                        if ui.button(t("Otkaži")).clicked() {
                            self.confirm_close = false;
                        }
                    });
                }
                if self.find_open {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(t("Traži:"));
                        let r = ui.add(TextEdit::singleline(&mut self.find).id(egui::Id::unique("ed_find")).desired_width(260.0));
                        if self.find_focus {
                            r.request_focus();
                            self.find_focus = false;
                        }
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            self.find_next(false);
                        }
                        if ui.button("▼").on_hover_text("F3").clicked() {
                            self.find_next(false);
                        }
                        if ui.button("▲").on_hover_text("Shift+F3").clicked() {
                            self.find_next(true);
                        }
                    });
                }
                ui.add_space(4.0);
                let status_h = 20.0;
                let h = ui.available_height() - status_h;
                let font = FontId::monospace(13.5);
                if let Some(lines) = &self.lines {
                    // veliki fajl: brzi prikaz po redovima
                    let rh = 18.0;
                    egui::ScrollArea::both().max_height(h).auto_shrink([false, false]).show_rows(ui, rh, lines.len(), |ui, range| {
                        for i in range {
                            let (a, b) = lines[i];
                            ui.horizontal(|ui| {
                                ui.add_sized([60.0, rh], egui::Label::new(RichText::new(format!("{}", i + 1)).font(font.clone()).color(pal.weak)));
                                ui.label(RichText::new(&self.text[a..b]).font(font.clone()).color(pal.text));
                            });
                        }
                    });
                } else {
                    let id = egui::Id::unique("ed_text");
                    egui::ScrollArea::both().id_salt("ed_scroll").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
                        let w = ui.available_width();
                        macro_rules! te {
                            ($buf:expr) => {
                                TextEdit::multiline($buf)
                                    .id(id)
                                    .font(font.clone())
                                    .code_editor()
                                    .lock_focus(true)
                                    .desired_width(w)
                                    .desired_rows(((h / 18.0) as usize).max(4))
                                    .frame(egui::Frame::NONE)
                                    .show(ui)
                            };
                        }
                        let o = if self.editable {
                            te!(&mut self.text)
                        } else {
                            let mut s: &str = &self.text;
                            te!(&mut s)
                        };
                        if let Some(cr) = o.cursor_range {
                            let c: usize = cr.primary.index.into();
                            self.cur = c;
                            self.sel_lo = c.min(cr.secondary.index.into());
                            let before: String = self.text.chars().take(c).collect();
                            let row = before.matches('\n').count() + 1;
                            let col = before.rsplit('\n').next().map(|l| l.chars().count()).unwrap_or(0) + 1;
                            self.pos = (row, col);
                        }
                        if let Some((a, b)) = self.pending_sel.take() {
                            if let Some(mut st) = TextEdit::load_state(ui.ctx(), id) {
                                st.cursor.set_char_range(Some(CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
                                st.store(ui.ctx(), id);
                            }
                            o.response.request_focus();
                        } else if self.focus_text {
                            o.response.request_focus();
                        }
                        self.focus_text = false;
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tr!("Red {}, kolona {}", self.pos.0, self.pos.1)).small().color(pal.weak));
                    ui.label(RichText::new(if self.crlf { "CRLF" } else { "LF" }).small().color(pal.weak));
                    ui.label(RichText::new("UTF-8").small().color(pal.weak));
                    if let Some(s) = &self.status {
                        if s != "close" {
                            ui.label(RichText::new(s).small().color(pal.accent));
                        }
                    }
                });
            });
        out
    }

    fn find_focus_has(&self, ui: &Ui) -> bool {
        ui.ctx().memory(|m| m.has_focus(egui::Id::unique("ed_find")))
            || ui.ctx().memory(|m| m.focused().is_some_and(|f| f != egui::Id::unique("ed_text")))
    }

    /// Da li treba zatvoriti posle uspešnog čuvanja ("Sačuvaj i zatvori").
    pub fn close_after_save(&self) -> bool {
        self.status.as_deref() == Some("close")
    }
}
