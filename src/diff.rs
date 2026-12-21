//! Poređenje dva fajla po sadržaju (tekst: red po red, binarni: bajt po bajt).

use crate::theme::Palette;
use crate::util::human_size;
use eframe::egui::{self, Align, Align2, Color32, FontId, Key, Layout, RichText, ScrollArea, Sense, Ui};
use similar::{Algorithm, DiffOp};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum RowKind {
    Equal,
    Del,
    Ins,
    Chg,
}

pub struct Row {
    pub l: Option<(usize, String)>,
    pub r: Option<(usize, String)>,
    pub kind: RowKind,
}

pub struct DiffView {
    pub left: PathBuf,
    pub right: PathBuf,
    pub rows: Vec<Row>,
    pub hunks: Vec<usize>,
    pub cur: usize,
    pub message: Option<String>,
    scroll_to: Option<usize>,
    only_changes: bool,
}

const MAX_TEXT: u64 = 64 * 1024 * 1024;

fn is_binary(b: &[u8]) -> bool {
    b[..b.len().min(8192)].contains(&0)
}

fn expand_tabs(s: &str) -> String {
    s.trim_end_matches(['\n', '\r']).replace('\t', "    ")
}

impl DiffView {
    pub fn new(left: PathBuf, right: PathBuf) -> Result<Self, String> {
        let ml = fs::metadata(&left).map_err(|e| format!("{}: {e}", left.display()))?;
        let mr = fs::metadata(&right).map_err(|e| format!("{}: {e}", right.display()))?;
        let mut v = DiffView {
            left: left.clone(),
            right: right.clone(),
            rows: vec![],
            hunks: vec![],
            cur: 0,
            message: None,
            scroll_to: Some(0),
            only_changes: false,
        };
        if ml.len() > MAX_TEXT || mr.len() > MAX_TEXT {
            v.message = Some(binary_compare(&left, &right, ml.len(), mr.len())?);
            return Ok(v);
        }
        let a = fs::read(&left).map_err(|e| format!("{}: {e}", left.display()))?;
        let b = fs::read(&right).map_err(|e| format!("{}: {e}", right.display()))?;
        if is_binary(&a) || is_binary(&b) {
            v.message = Some(if a == b {
                "Fajlovi su identični (binarno poređenje).".into()
            } else {
                let pos = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                format!(
                    "Binarni fajlovi se razlikuju, prva razlika na bajtu {pos}.\nVeličine: {} i {}.",
                    human_size(a.len() as u64),
                    human_size(b.len() as u64)
                )
            });
            return Ok(v);
        }
        let ta = String::from_utf8_lossy(&a);
        let tb = String::from_utf8_lossy(&b);
        let la: Vec<&str> = ta.split_inclusive('\n').collect();
        let lb: Vec<&str> = tb.split_inclusive('\n').collect();
        let ops = similar::capture_diff_slices_deadline(
            Algorithm::Myers,
            &la,
            &lb,
            Some(Instant::now() + Duration::from_secs(3)),
        );
        for op in ops {
            let (_, or, nr) = op.as_tag_tuple();
            match op {
                DiffOp::Equal { .. } => {
                    for (i, j) in or.zip(nr) {
                        v.rows.push(Row {
                            l: Some((i + 1, expand_tabs(la[i]))),
                            r: Some((j + 1, expand_tabs(lb[j]))),
                            kind: RowKind::Equal,
                        });
                    }
                }
                _ => {
                    v.hunks.push(v.rows.len());
                    let n = or.len().max(nr.len());
                    let kind = match op {
                        DiffOp::Delete { .. } => RowKind::Del,
                        DiffOp::Insert { .. } => RowKind::Ins,
                        _ => RowKind::Chg,
                    };
                    for k in 0..n {
                        let l = or.clone().nth(k).map(|i| (i + 1, expand_tabs(la[i])));
                        let r = nr.clone().nth(k).map(|j| (j + 1, expand_tabs(lb[j])));
                        let kind = match (&l, &r, kind) {
                            (Some(_), None, _) => RowKind::Del,
                            (None, Some(_), _) => RowKind::Ins,
                            (_, _, k) => k,
                        };
                        v.rows.push(Row { l, r, kind });
                    }
                }
            }
        }
        if v.hunks.is_empty() {
            v.message = Some(if a == b {
                "Fajlovi su identični.".into()
            } else {
                "Tekst je isti, razlikuju se samo završeci redova ili kodiranje.".into()
            });
        } else {
            v.scroll_to = Some(v.hunks[0]);
        }
        Ok(v)
    }

    /// Vraća true kad korisnik zatvori prikaz.
    pub fn ui(&mut self, ui: &mut Ui, pal: &Palette) -> bool {
        let mut close = false;
        let (next, prev, esc) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::F8) || i.consume_key(egui::Modifiers::CTRL, Key::ArrowDown),
                i.consume_key(egui::Modifiers::SHIFT, Key::F8) || i.consume_key(egui::Modifiers::CTRL, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        if esc {
            close = true;
        }
        let go = |d: isize, s: &mut Self| {
            if !s.hunks.is_empty() {
                s.cur = (s.cur as isize + d).rem_euclid(s.hunks.len() as isize) as usize;
                s.scroll_to = Some(s.hunks[s.cur]);
            }
        };
        if next {
            go(1, self);
        }
        if prev {
            go(-1, self);
        }

        egui::Frame::new()
            .fill(pal.pane)
            .corner_radius(10)
            .stroke(egui::Stroke::new(1.0, pal.pane_border))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Poređenje sadržaja").strong());
                    if !self.hunks.is_empty() {
                        ui.label(
                            RichText::new(format!("   razlika: {} / {}", self.cur + 1, self.hunks.len())).color(pal.weak),
                        );
                        if ui.button("▲ Prethodna").on_hover_text("Shift+F8").clicked() {
                            go(-1, self);
                        }
                        if ui.button("▼ Sledeća").on_hover_text("F8").clicked() {
                            go(1, self);
                        }
                        ui.toggle_value(&mut self.only_changes, "Samo razlike");
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Zatvori  (Esc)").clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                if let Some(m) = &self.message {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(m).size(16.0));
                        ui.add_space(8.0);
                        ui.label(RichText::new(self.left.display().to_string()).color(pal.weak));
                        ui.label(RichText::new(self.right.display().to_string()).color(pal.weak));
                    });
                    return;
                }
                let w = ui.available_width();
                let half = (w - 6.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.add_sized([half, 18.0], egui::Label::new(RichText::new(self.left.display().to_string()).small().color(pal.weak)).truncate());
                    ui.add_sized([half, 18.0], egui::Label::new(RichText::new(self.right.display().to_string()).small().color(pal.weak)).truncate());
                });

                let idx: Vec<usize> = if self.only_changes {
                    (0..self.rows.len()).filter(|&i| self.rows[i].kind != RowKind::Equal).collect()
                } else {
                    (0..self.rows.len()).collect()
                };
                let row_h = 18.0;
                let mut sa = ScrollArea::both().auto_shrink([false, false]).id_salt("diff");
                if let Some(t) = self.scroll_to.take() {
                    let pos = idx.iter().position(|&i| i >= t).unwrap_or(0);
                    sa = sa.vertical_scroll_offset((pos as f32 * row_h - 80.0).max(0.0));
                }
                let mono = FontId::monospace(13.0);
                let (del, ins, chg) = (
                    Color32::from_rgba_unmultiplied(0xe0, 0x5a, 0x5a, 50),
                    Color32::from_rgba_unmultiplied(0x5a, 0xc8, 0x78, 50),
                    Color32::from_rgba_unmultiplied(0xff, 0xc2, 0x5c, 45),
                );
                let empty = pal.bg.gamma_multiply(0.6);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    sa.show_rows(ui, row_h, idx.len(), |ui, range| {
                        for k in range {
                            let row = &self.rows[idx[k]];
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, row_h), Sense::hover());
                            let p = ui.painter();
                            let lrect = egui::Rect::from_min_size(rect.min, egui::vec2(half, row_h));
                            let rrect = egui::Rect::from_min_size(rect.min + egui::vec2(half + 6.0, 0.0), egui::vec2(half, row_h));
                            for (side, r, txt) in [(0, lrect, &row.l), (1, rrect, &row.r)] {
                                let bg = match (row.kind, txt.is_some(), side) {
                                    (_, false, _) => Some(empty),
                                    (RowKind::Chg, _, _) => Some(chg),
                                    (RowKind::Del, _, 0) => Some(del),
                                    (RowKind::Ins, _, 1) => Some(ins),
                                    _ => None,
                                };
                                if let Some(c) = bg {
                                    p.rect_filled(r, 0.0, c);
                                }
                                if let Some((n, t)) = txt {
                                    let cp = p.with_clip_rect(r.intersect(p.clip_rect()));
                                    cp.text(r.left_center() + egui::vec2(42.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), FontId::monospace(11.5), pal.weak);
                                    cp.text(r.left_center() + egui::vec2(50.0, 0.0), Align2::LEFT_CENTER, t, mono.clone(), pal.text);
                                }
                            }
                        }
                    });
                });
            });
        close
    }
}

fn binary_compare(a: &std::path::Path, b: &std::path::Path, la: u64, lb: u64) -> Result<String, String> {
    use std::io::Read;
    let mut fa = fs::File::open(a).map_err(|e| e.to_string())?;
    let mut fb = fs::File::open(b).map_err(|e| e.to_string())?;
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    let mut off = 0u64;
    loop {
        let na = fa.read(&mut ba).map_err(|e| e.to_string())?;
        let mut nb = 0;
        while nb < na {
            let n = fb.read(&mut bb[nb..na]).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            nb += n;
        }
        if let Some(p) = ba[..na.min(nb)].iter().zip(&bb[..na.min(nb)]).position(|(x, y)| x != y) {
            return Ok(format!("Fajlovi se razlikuju, prva razlika na bajtu {}.", off + p as u64));
        }
        if na != nb || na == 0 {
            break;
        }
        off += na as u64;
    }
    Ok(if la == lb {
        "Fajlovi su identični.".into()
    } else {
        format!("Fajlovi se razlikuju po veličini ({} i {}).", human_size(la), human_size(lb))
    })
}
