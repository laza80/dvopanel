use crate::archive::{self, PackFormat};
use crate::i18n::t;
use crate::diff::DiffView;
use crate::drives::{self, Drive};
use crate::ops::{self, Job, JobKind, OpError, Policy, Progress, RootMode};
use crate::pane::{Activation, Cmd, Pane, PaneOut};
use crate::search;
use crate::update::{self, Updater};
use crate::theme::{self, palette, Palette};
use crate::util::{self, expand, human_size};
use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Context, CursorIcon, Event, Frame, Id, Key, Layout,
    Margin, Modal, Modifiers, Panel, PointerButton, ProgressBar, Rect, ResizeDirection, RichText,
    Sense, Stroke, TextEdit, Ui, ViewportCommand,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

enum Dialog {
    None,
    CopyMove { mv: bool, sources: Vec<PathBuf>, dest: String, focus: bool },
    ExtractTo { archive: PathBuf, items: Vec<String>, base: String, total: u64, dest: String, focus: bool },
    Delete { sources: Vec<PathBuf>, permanent: bool },
    Mkdir { parent: PathBuf, name: String, focus: bool },
    Pack { sources: Vec<PathBuf>, dir: String, name: String, format: PackFormat, focus: bool },
    Unpack { archives: Vec<PathBuf>, dest: String, subfolder: bool, overwrite: bool },
    Conflict { job: Job, conflicts: Vec<PathBuf> },
    NeedRoot { job: Job },
    SudoPass { job: Job, pw: String, error: Option<String>, focus: bool },
    Message { title: String, text: String, retry_root: Option<Job> },
    /// Program bez prava izvršavanja: ponuda da se označi i pokrene.
    MakeExec { file: PathBuf },
    Update { version: String },
    Settings,
}

enum Act {
    Keep,
    Close,
    Submit(Job),
    SubmitMany(Vec<Job>),
    Root(Job),
    Sudo(Job, String),
}

struct Running {
    prog: Arc<Progress>,
    job: Job,
    root: Option<RootMode>,
}

enum ClipSrc {
    Files(Vec<PathBuf>),
    Archive { file: PathBuf, items: Vec<String>, base: String, total: u64 },
}

/// Stavke koje se prevlače mišem.
struct Drag {
    from: usize,
    src: ClipSrc,
    count: usize,
    first: String,
    /// Shift je držan u poslednjem frejmu prevlačenja (premesti umesto kopiraj).
    shift: bool,
}

struct Clip {
    cut: bool,
    src: ClipSrc,
    text: String,
}

#[derive(Default)]
struct SearchUi {
    open: bool,
    focus: bool,
    root: String,
    name: String,
    content: String,
    case: bool,
    hidden: bool,
    subdirs: bool,
    state: Option<Arc<search::State>>,
    sel: Option<usize>,
}

pub struct App {
    ctx: Context,
    panes: [Pane; 2],
    active: usize,
    drives: Vec<Drive>,
    drives_at: Instant,
    bookmarks: Vec<PathBuf>,
    show_hidden: bool,
    dark: bool,
    xmas: bool,
    dialog: Dialog,
    running: Option<Running>,
    queue: Vec<Job>,
    /// Čuvanje iz editora preko administratora: (privremeni fajl, sačuvan tekst, zatvori posle).
    editor_save: Option<(PathBuf, String, bool)>,
    clip: Option<Clip>,
    search: SearchUi,
    diff: Option<DiffView>,
    /// Ugrađeni pregled/izmena fajla.
    editor: Option<crate::editor::Editor>,
    home: PathBuf,
    has_pkexec: bool,
    saved_state: String,
    updater: Updater,
    update_checked: u64,
    zoom: f32,
    font: Option<PathBuf>,
    font_list: Option<Vec<(String, PathBuf)>>,
    last_zoom: Option<Instant>,
    /// Ugrađeni terminal (donji panel).
    term: Option<crate::term::Term>,
    term_open: bool,
    term_focus: bool,
    term_rect: egui::Rect,
    /// Providnost pozadine 0–100 %.
    transparency: u8,
    /// Prozor je otvoren kao providan (menja se tek posle restarta).
    transparent_window: bool,
    blur_ok: bool,
    /// Stanje KDE zamućenja (uključeno, jačina), pročitano kad se otvore Podešavanja.
    kde_blur: Option<Option<(bool, u8)>>,
    drag: Option<Drag>,
}

pub fn state_file() -> PathBuf {
    if crate::platform::IS_WINDOWS {
        if let Some(a) = std::env::var_os("APPDATA") {
            return PathBuf::from(a).join("Dvopanel").join("state");
        }
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| util::home().join(".config"));
    base.join("dvopanel").join("state")
}

/// Podrazumevana providnost: 3 % na Linux-u; na Windows-u 0 dok se ne potvrdi da radi.
pub const DEFAULT_TRANSPARENCY: u8 = if cfg!(windows) { 0 } else { 3 };
/// Najveća providnost (više od toga nije upotrebljivo).
pub const MAX_TRANSPARENCY: u8 = 20;

/// Providnost iz podešavanja (čita se pre otvaranja prozora).
pub fn startup_transparency() -> u8 {
    std::fs::read_to_string(state_file())
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("transparency=").and_then(|v| v.trim().parse::<u8>().ok()))
        })
        .unwrap_or(DEFAULT_TRANSPARENCY)
        .min(MAX_TRANSPARENCY)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let home = util::home();
        let (mut left, mut right, mut hidden, mut dark) = (home.clone(), home.clone(), false, true);
        let mut xmas = false;
        let mut zoom = 1.0f32;
        let mut transparency = DEFAULT_TRANSPARENCY;
        let mut font: Option<PathBuf> = None;
        let mut lang = crate::i18n::Lang::En;
        let mut bookmarks = Vec::new();
        let mut update_checked = 0u64;
        if let Ok(s) = fs::read_to_string(state_file()) {
            for line in s.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k {
                        "left" => left = PathBuf::from(v),
                        "right" => right = PathBuf::from(v),
                        "hidden" => hidden = v == "1",
                        "dark" => dark = v == "1",
                        "xmas" => xmas = v == "1",
                        "transparency" => transparency = v.parse::<u8>().unwrap_or(DEFAULT_TRANSPARENCY).min(MAX_TRANSPARENCY),
                        "zoom" => zoom = v.parse().unwrap_or(1.0f32).clamp(0.7, 2.5),
                        "font" if !v.is_empty() => font = Some(PathBuf::from(v)),
                        "lang" => lang = if v == "sr" { crate::i18n::Lang::Sr } else { crate::i18n::Lang::En },
                        "bookmark" => bookmarks.push(PathBuf::from(v)),
                        "update_checked" => update_checked = v.parse().unwrap_or(0),
                        _ => {}
                    }
                }
            }
        }
        theme::load_fonts(&cc.egui_ctx, font.as_deref());
        // Ctrl +/−/0 menjaju veličinu liste u panelima, ne celog prozora
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        crate::i18n::set_lang(lang);
        theme::apply(&cc.egui_ctx, dark, xmas);
        let transparent_window = startup_transparency() > 0;
        let blur_ok = transparent_window && crate::platform::enable_blur(cc);
        let updater = Updater::new();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if now.saturating_sub(update_checked) >= 20 * 3600 {
            updater.check(cc.egui_ctx.clone());
            update_checked = now;
        }
        App {
            ctx: cc.egui_ctx.clone(),
            panes: [Pane::new(left, hidden), Pane::new(right, hidden)],
            active: 0,
            drives: drives::list(),
            drives_at: Instant::now(),
            bookmarks,
            show_hidden: hidden,
            dark,
            xmas,
            dialog: Dialog::None,
            running: None,
            queue: Vec::new(),
            editor_save: None,
            clip: None,
            search: SearchUi { subdirs: true, ..Default::default() },
            diff: None,
            editor: None,
            home,
            has_pkexec: util::find_in_path("pkexec").is_some(),
            saved_state: String::new(),
            updater,
            update_checked,
            zoom,
            font,
            font_list: None,
            last_zoom: None,
            term: None,
            term_open: false,
            term_focus: false,
            term_rect: egui::Rect::NOTHING,
            transparency,
            transparent_window,
            blur_ok,
            kde_blur: None,
            drag: None,
        }
    }

    fn save_state(&mut self) {
        let fs_path = |p: &Pane| p.path.display().to_string();
        let mut s = format!(
            "left={}\nright={}\nhidden={}\ndark={}\n",
            fs_path(&self.panes[0]),
            fs_path(&self.panes[1]),
            self.show_hidden as u8,
            self.dark as u8
        );
        for b in &self.bookmarks {
            s.push_str(&format!("bookmark={}\n", b.display()));
        }
        s.push_str(&format!("update_checked={}\n", self.update_checked));
        s.push_str(&format!(
            "zoom={:.2}\nfont={}\ntransparency={}\n",
            self.zoom,
            self.font.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            self.transparency
        ));
        s.push_str(&format!("xmas={}\nlang={}\n", self.xmas as u8, if crate::i18n::lang() == crate::i18n::Lang::Sr { "sr" } else { "en" }));
        if s != self.saved_state {
            let f = state_file();
            if let Some(d) = f.parent() {
                let _ = fs::create_dir_all(d);
            }
            let _ = fs::write(&f, &s);
            self.saved_state = s;
        }
    }

    fn reload_all(&mut self) {
        for p in &mut self.panes {
            p.load(self.show_hidden, None);
        }
    }

    fn message(&mut self, title: &str, text: &str, retry_root: Option<Job>) {
        self.dialog = Dialog::Message { title: title.into(), text: text.into(), retry_root };
    }

    fn open_external(&mut self, f: &std::path::Path) {
        // Programi se pokreću direktno (KDE ne dozvoljava pokretanje preko xdg-open).
        if !crate::platform::IS_WINDOWS && f.is_file() && crate::platform::looks_like_program(f) {
            let exec = fs::metadata(f).is_ok_and(|m| crate::platform::is_exec(&m, f));
            if exec {
                if !crate::platform::run_program(f) {
                    self.message(t("Greška"), &tr!("Ne mogu da pokrenem „{}”.", f.display()), None);
                }
            } else {
                self.dialog = Dialog::MakeExec { file: f.to_path_buf() };
            }
            return;
        }
        if !crate::platform::open_external(f) {
            self.message(t("Greška"), t("Ne mogu da pokrenem xdg-open."), None);
        }
    }

    // ------------------------------------------------------------ komande

    fn exec(&mut self, c: Cmd) {
        let a = self.active;
        let other = 1 - a;
        let sh = self.show_hidden;
        match c {
            Cmd::Copy | Cmd::Move => {
                if self.panes[a].is_archive() {
                    if c == Cmd::Move {
                        self.message(t("Arhiva"), t("Iz arhive se može samo kopirati (raspakovati)."), None);
                        return;
                    }
                    if let Some((archive, items, base, total)) = self.panes[a].archive_targets() {
                        if !self.panes[other].is_fs() {
                            self.message(t("Ne može"), t("Odredište mora biti običan folder."), None);
                            return;
                        }
                        self.dialog = Dialog::ExtractTo {
                            archive,
                            items,
                            base,
                            total,
                            dest: self.panes[other].path.display().to_string(),
                            focus: true,
                        };
                    }
                    return;
                }
                if self.panes[other].is_archive() {
                    self.message(t("Arhiva"), t("U otvorenu arhivu se ne može kopirati.\nZa pravljenje arhive koristi Spakuj (Alt+F5)."), None);
                    return;
                }
                let sources = self.panes[a].targets();
                if sources.is_empty() {
                    return;
                }
                self.dialog = Dialog::CopyMove {
                    mv: c == Cmd::Move,
                    sources,
                    dest: self.panes[other].path.display().to_string(),
                    focus: true,
                };
            }
            Cmd::Delete | Cmd::DeletePermanent => {
                if self.panes[a].is_archive() {
                    self.message(t("Arhiva"), t("Arhiva je otvorena samo za čitanje."), None);
                    return;
                }
                let sources = self.panes[a].targets();
                if !sources.is_empty() {
                    self.dialog = Dialog::Delete { sources, permanent: c == Cmd::DeletePermanent };
                }
            }
            Cmd::Mkdir => {
                if !self.panes[a].is_fs() {
                    self.message(t("Ne može"), t("Novi folder se pravi samo u običnom folderu."), None);
                    return;
                }
                self.dialog = Dialog::Mkdir { parent: self.panes[a].path.clone(), name: String::new(), focus: true };
            }
            Cmd::Rename => self.panes[a].start_rename(),
            Cmd::Terminal => {
                if self.term_open {
                    self.term_open = false;
                    self.term_focus = false;
                } else {
                    self.open_term();
                }
            }
            Cmd::ExternalTerminal => {
                let dir = self.panes[a].path.clone();
                if !crate::platform::open_terminal(&dir) {
                    self.message(t("Greška"), t("Nije pronađen terminal (konsole)."), None);
                }
            }
            Cmd::Open => match self.panes[a].activate_cursor(sh, &self.ctx) {
                Activation::None => {}
                Activation::OpenFile(f) => self.open_external(&f),
                Activation::ArchiveFile { archive, inner, size } => {
                    let Ok(tmp) = util::temp_dir() else { return };
                    let name = inner.rsplit('/').next().unwrap_or(&inner).to_string();
                    let base = inner.rsplit_once('/').map(|(b, _)| b.to_string()).unwrap_or_default();
                    let mut job = Job::new(
                        JobKind::Extract { archive, items: vec![inner], base, total: size },
                        vec![],
                        tmp.clone(),
                        Policy::Overwrite,
                    );
                    job.open_after = Some(tmp.join(name));
                    self.start(job, None);
                }
            },
            Cmd::OpenExternal => {
                if let Some(e) = self.panes[a].cursor_entry() {
                    if e.arc.is_none() {
                        let p = e.path.clone();
                        self.open_external(&p);
                    } else {
                        self.exec(Cmd::Open);
                    }
                }
            }
            Cmd::CopyPath => {
                let t: Vec<String> = self.panes[a].target_entries().iter().map(|e| e.path.display().to_string()).collect();
                if !t.is_empty() {
                    self.ctx.copy_text(t.join("\n"));
                }
            }
            Cmd::ClipCopy | Cmd::ClipCut => self.clip_copy(c == Cmd::ClipCut),
            Cmd::ClipPaste => self.clip_paste(None),
            Cmd::Pack => {
                if !self.panes[a].is_fs() && !self.panes[a].is_results() {
                    return;
                }
                let sources = self.panes[a].targets();
                if sources.is_empty() {
                    return;
                }
                let name = if sources.len() == 1 {
                    let p = &sources[0];
                    if p.is_dir() {
                        p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                    } else {
                        p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                    }
                } else {
                    self.panes[a].path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("arhiva".into())
                };
                let dir = if self.panes[other].is_fs() { &self.panes[other].path } else { &self.panes[a].path };
                self.dialog = Dialog::Pack { sources, dir: dir.display().to_string(), name, format: PackFormat::Zip, focus: true };
            }
            Cmd::Unpack => {
                let archives: Vec<PathBuf> =
                    self.panes[a].targets().into_iter().filter(|p| p.is_file() && archive::kind_of(p).is_some()).collect();
                if archives.is_empty() {
                    if self.panes[a].is_archive() {
                        self.exec(Cmd::Copy);
                    } else {
                        self.message(t("Raspakivanje"), t("Izaberi jednu ili više arhiva."), None);
                    }
                    return;
                }
                let dest = if self.panes[other].is_fs() { &self.panes[other].path } else { &self.panes[a].path };
                self.dialog = Dialog::Unpack { archives, dest: dest.display().to_string(), subfolder: true, overwrite: false };
            }
            Cmd::View | Cmd::Edit => {
                let edit = c == Cmd::Edit;
                let p = &self.panes[a];
                if !p.is_fs() {
                    self.message(t("Pregled"), t("Pregled i izmena rade samo za fajlove na disku (ne unutar arhive)."), None);
                    return;
                }
                let Some(e) = p.cursor_entry() else { return };
                if e.is_dir {
                    return;
                }
                let path = e.path.clone();
                match crate::editor::Editor::open(&path, edit) {
                    Ok(ed) => self.editor = Some(ed),
                    Err(err) => self.message(t("Greška"), &tr!("Ne mogu da otvorim „{}”: {}", path.display(), err), None),
                }
            }
            Cmd::Compare => self.compare_files(),
            Cmd::CompareDirs => self.compare_dirs(),
            Cmd::Search => {
                let s = &mut self.search;
                s.open = true;
                s.focus = true;
                if s.state.is_none() || s.root.is_empty() {
                    s.root = self.panes[a].path.display().to_string();
                }
            }
        }
    }

    /// Boje sa primenjenom providnošću pozadina.
    fn pal(&self) -> Palette {
        let p = palette(self.dark, self.xmas);
        if self.transparent_window {
            p.with_opacity(1.0 - self.transparency as f32 / 100.0)
        } else {
            p
        }
    }

    /// Prevlačenje između panela: senka uz miš, isticanje cilja, spuštanje otvara isti dijalog kao F5/F6.
    fn handle_drag(&mut self, pal: &Palette) {
        let Some(drag) = &self.drag else { return };
        let ctx = self.ctx.clone();
        let (pos, released, down, shift, esc) = ctx.input(|i| {
            (
                i.pointer.hover_pos().or(i.pointer.interact_pos()),
                i.pointer.button_released(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Primary),
                i.modifiers.shift,
                i.key_pressed(Key::Escape),
            )
        });
        if esc {
            self.drag = None;
            return;
        }
        // taster i miš mogu biti pušteni u istom trenutku: važi stanje dok se prevlačilo
        let shift = shift || (released && drag.shift);
        // cilj: panel ispod miša; ako je miš na folderu u listi, taj folder
        let target = pos.and_then(|p| self.panes.iter().position(|pn| pn.frame_rect.contains(p)));
        let folder_row = match (target, pos) {
            (Some(t), Some(p)) => self.panes[t].row_at(p).filter(|&r| {
                let e = &self.panes[t].entries[r];
                e.is_dir && e.arc.is_none() && !(t == drag.from && self.panes[t].selected.contains(&e.path))
            }),
            _ => None,
        };
        let dest: Option<(usize, PathBuf)> = target.and_then(|t| {
            if !self.panes[t].is_fs() && folder_row.is_none() {
                return None;
            }
            match folder_row {
                Some(r) => Some((t, self.panes[t].entries[r].path.clone())),
                None if t != drag.from => Some((t, self.panes[t].path.clone())),
                None => None,
            }
        });

        if released || !down {
            let d = self.drag.take().unwrap();
            if let Some((t, dir)) = dest {
                if !self.panes[t].is_fs() && !dir.is_dir() {
                    return;
                }
                self.active = d.from;
                match d.src {
                    ClipSrc::Files(sources) => {
                        self.dialog = Dialog::CopyMove { mv: shift, sources, dest: dir.display().to_string(), focus: true };
                    }
                    ClipSrc::Archive { file, items, base, total } => {
                        self.dialog = Dialog::ExtractTo { archive: file, items, base, total, dest: dir.display().to_string(), focus: true };
                    }
                }
            } else if target.is_some_and(|t| self.panes[t].is_archive()) {
                self.message(t("Arhiva"), t("U otvorenu arhivu se ne može kopirati.\nZa pravljenje arhive koristi Spakuj (Alt+F5)."), None);
            }
            return;
        }

        // prikaz: isticanje cilja i "senka" uz miš
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("drag")));
        if let Some((t, _)) = &dest {
            match folder_row {
                Some(r) => {
                    painter.rect_stroke(self.panes[*t].row_rect(r), 5.0, Stroke::new(2.0, pal.accent), egui::StrokeKind::Inside);
                }
                None => {
                    painter.rect_stroke(self.panes[*t].frame_rect.shrink(1.0), 10.0, Stroke::new(2.5, pal.accent), egui::StrokeKind::Inside);
                }
            }
        }
        if let Some(p) = pos {
            let is_arc = matches!(drag.src, ClipSrc::Archive { .. });
            let verb = if is_arc { t("Raspakuj") } else if shift { t("Premesti") } else { t("Kopiraj") };
            let what = if drag.count == 1 { drag.first.clone() } else { tr!("{} stavki", drag.count) };
            let text = if dest.is_some() { format!("{verb}: {what}") } else { what };
            let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.5), pal.text);
            let r = Rect::from_min_size(p + egui::vec2(16.0, 12.0), galley.size() + egui::vec2(16.0, 10.0));
            painter.rect_filled(r, 6.0, pal.popup);
            painter.rect_stroke(r, 6.0, Stroke::new(1.0, if dest.is_some() { pal.accent } else { pal.pane_border }), egui::StrokeKind::Inside);
            painter.galley(r.min + egui::vec2(8.0, 5.0), galley, pal.text);
        }
        if let Some(d) = &mut self.drag {
            d.shift = shift;
        }
        ctx.set_cursor_icon(if dest.is_none() {
            CursorIcon::NoDrop
        } else if shift {
            CursorIcon::Move
        } else {
            CursorIcon::Copy
        });
        ctx.request_repaint();
    }

    /// Fajlovi spušteni iz drugih programa (Dolphin, Explorer…): kopiraju se u panel ispod miša.
    fn handle_external_drop(&mut self, pal: &Palette) {
        let ctx = self.ctx.clone();
        let (hovering, dropped, pos) = ctx.input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect::<Vec<PathBuf>>(),
                i.pointer.hover_pos(),
            )
        });
        let target = pos
            .and_then(|p| self.panes.iter().position(|pn| pn.frame_rect.contains(p)))
            .unwrap_or(self.active);
        if hovering {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("ext-drop")))
                .rect_stroke(self.panes[target].frame_rect.shrink(1.0), 10.0, Stroke::new(2.5, pal.accent), egui::StrokeKind::Inside);
        }
        if dropped.is_empty() {
            return;
        }
        if !self.panes[target].is_fs() {
            self.message(t("Nalepi"), t("Nalepiti se može samo u običan folder."), None);
            return;
        }
        self.active = target;
        self.dialog = Dialog::CopyMove { mv: false, sources: dropped, dest: self.panes[target].path.display().to_string(), focus: true };
    }

    /// Lokaciju panela `from` otvara i u drugom panelu.
    fn send_to_other(&mut self, from: usize) {
        let (path, loc) = self.panes[from].location_clone();
        let sh = self.show_hidden;
        self.panes[1 - from].set_location(path, loc, sh);
    }

    fn set_zoom(&mut self, z: f32) {
        self.zoom = (z * 20.0).round() / 20.0;
        self.zoom = self.zoom.clamp(0.7, 2.5);
    }

    fn clip_copy(&mut self, cut: bool) {
        let a = self.active;
        let entries = self.panes[a].target_entries();
        if entries.is_empty() {
            return;
        }
        let text: String = entries.iter().map(|e| e.path.display().to_string()).collect::<Vec<_>>().join("\n");
        let src = if let Some((file, items, base, total)) = self.panes[a].archive_targets() {
            ClipSrc::Archive { file, items, base, total }
        } else {
            ClipSrc::Files(self.panes[a].targets())
        };
        let cut = cut && matches!(src, ClipSrc::Files(_));
        self.ctx.copy_text(text.clone());
        self.clip = Some(Clip { cut, src, text });
    }

    fn clip_paste(&mut self, text: Option<String>) {
        let a = self.active;
        if !self.panes[a].is_fs() {
            self.message(t("Nalepi"), t("Nalepiti se može samo u običan folder."), None);
            return;
        }
        let dest = self.panes[a].path.clone();
        let internal = match (&self.clip, &text) {
            (Some(c), Some(t)) => c.text.trim() == t.trim(),
            (Some(_), None) => true,
            _ => false,
        };
        if internal {
            let c = self.clip.as_ref().unwrap();
            match &c.src {
                ClipSrc::Files(src) => {
                    let kind = if c.cut { JobKind::Move } else { JobKind::Copy };
                    let job = Job::new(kind, src.clone(), dest, Policy::Ask);
                    if c.cut {
                        self.clip = None;
                    }
                    self.submit(job);
                }
                ClipSrc::Archive { file, items, base, total } => {
                    let job = Job::new(
                        JobKind::Extract { archive: file.clone(), items: items.clone(), base: base.clone(), total: *total },
                        vec![],
                        dest,
                        Policy::Ask,
                    );
                    self.submit(job);
                }
            }
            return;
        }
        // spoljašnji clipboard: putanje ili file:// adrese, jedna po redu
        let Some(t) = text else { return };
        let src: Vec<PathBuf> = t
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                let p = if let Some(u) = l.strip_prefix("file://") {
                    PathBuf::from(url_decode(u))
                } else {
                    PathBuf::from(l)
                };
                (p.is_absolute() && fs::symlink_metadata(&p).is_ok()).then_some(p)
            })
            .collect();
        if !src.is_empty() {
            self.submit(Job::new(JobKind::Copy, src, dest, Policy::Ask));
        }
    }

    /// Fajl za poređenje: sa diska, ili izvučen iz arhive u privremeni folder.
    fn materialize(&self, pane: usize, e: &crate::pane::Entry) -> Result<PathBuf, String> {
        match (&e.arc, &self.panes[pane].loc) {
            (Some(inner), crate::pane::Loc::Archive { file, .. }) => {
                let tmp = util::temp_dir().map_err(|e| e.to_string())?;
                let base = inner.rsplit_once('/').map(|(b, _)| b.to_string()).unwrap_or_default();
                let items = vec![inner.clone()];
                let cx = archive::ExtractCtx {
                    items: &items,
                    base: &base,
                    dest: &tmp,
                    skip_existing: false,
                    on_bytes: &|_| {},
                    on_file: &|_| {},
                    cancelled: &|| false,
                };
                archive::extract(file, &cx)?;
                Ok(tmp.join(&e.name))
            }
            _ => Ok(e.path.clone()),
        }
    }

    fn compare_files(&mut self) {
        let a = self.active;
        let sel: Vec<crate::pane::Entry> = self.panes[a]
            .target_entries()
            .into_iter()
            .filter(|e| !e.is_dir)
            .cloned()
            .collect();
        let pair = if self.panes[a].selected.len() == 2 && sel.len() == 2 {
            Some(((a, sel[0].clone()), (a, sel[1].clone())))
        } else {
            match (self.panes[0].cursor_entry().cloned(), self.panes[1].cursor_entry().cloned()) {
                (Some(l), Some(r)) if !l.is_dir && !r.is_dir => Some(((0, l), (1, r))),
                _ => None,
            }
        };
        let Some(((pl, l), (pr, r))) = pair else {
            self.message(
                t("Poređenje sadržaja"),
                t("Postavi kursor na fajl u levom i fajl u desnom panelu,\nili označi tačno dva fajla u jednom panelu."),
                None,
            );
            return;
        };
        let res = self
            .materialize(pl, &l)
            .and_then(|lp| self.materialize(pr, &r).map(|rp| (lp, rp)))
            .and_then(|(lp, rp)| DiffView::new(lp, rp));
        match res {
            Ok(mut v) => {
                // za fajlove iz arhive prikaži putanju u arhivi, ne privremenu
                v.left = l.path.clone();
                v.right = r.path.clone();
                self.diff = Some(v);
            }
            Err(e) => self.message(t("Greška"), &e, None),
        }
    }

    fn compare_dirs(&mut self) {
        if self.panes.iter().any(|p| p.is_archive()) {
            self.message(t("Poređenje foldera"), t("Radi samo za obične foldere."), None);
            return;
        }
        type Info = (bool, u64, Option<std::time::SystemTime>);
        let map = |p: &Pane| -> HashMap<String, Info> {
            p.entries.iter().filter(|e| !e.parent_link).map(|e| (e.name.clone(), (e.is_dir, e.size, e.modified))).collect()
        };
        let (l, r) = (map(&self.panes[0]), map(&self.panes[1]));
        let newer = |a: Option<std::time::SystemTime>, b: Option<std::time::SystemTime>| match (a, b) {
            (Some(a), Some(b)) => a.duration_since(b).map(|d| d.as_secs() >= 2).unwrap_or(false),
            _ => false,
        };
        let pick = |x: &HashMap<String, Info>, y: &HashMap<String, Info>| -> HashSet<String> {
            x.iter()
                .filter(|(n, (d, s, m))| match y.get(*n) {
                    None => true,
                    Some((d2, s2, m2)) => {
                        if *d || *d2 {
                            false
                        } else {
                            newer(*m, *m2) || (s != s2 && !newer(*m2, *m))
                        }
                    }
                })
                .map(|(n, _)| n.clone())
                .collect()
        };
        let (sl, sr) = (pick(&l, &r), pick(&r, &l));
        let (nl, nr) = (sl.len(), sr.len());
        self.panes[0].select_names(&sl);
        self.panes[1].select_names(&sr);
        let msg = if nl + nr == 0 {
            t("Folderi su isti (po imenu, veličini i datumu).").to_string()
        } else {
            tr!("Označeno levo: {}, desno: {}.\nOznačeni su fajlovi koji postoje samo na jednoj strani,\nili su noviji/drugačiji od para na drugoj strani.", nl, nr)
        };
        self.message(t("Poređenje foldera"), &msg, None);
    }

    fn validate(job: &Job) -> Result<(), String> {
        if matches!(job.kind, JobKind::Copy | JobKind::Move) {
            if !job.dest.is_dir() {
                return Err(tr!("Odredišni folder ne postoji:\n{}", job.dest.display()));
            }
            let dest_c = fs::canonicalize(&job.dest).unwrap_or(job.dest.clone());
            for s in &job.sources {
                let parent = s.parent().map(|p| fs::canonicalize(p).unwrap_or(p.to_path_buf()));
                if parent.as_deref() == Some(dest_c.as_path()) {
                    return Err(t("Izvor i odredište su isti folder.").into());
                }
                let sc = fs::canonicalize(s).unwrap_or(s.clone());
                if s.is_dir() && dest_c.starts_with(&sc) {
                    return Err(tr!("Folder „{}” ne može da se kopira u samog sebe.", s.display()));
                }
            }
        }
        if let JobKind::Pack { .. } = job.kind {
            if !job.dest.parent().is_some_and(|p| p.is_dir()) {
                return Err(t("Odredišni folder ne postoji.").into());
            }
            if job.sources.iter().any(|s| job.dest.starts_with(s)) {
                return Err(t("Arhiva ne može da se napravi unutar foldera koji se pakuje.").into());
            }
        }
        Ok(())
    }

    /// Ulazna tačka za svaku operaciju: provera, konflikti, prava, pokretanje.
    fn submit(&mut self, mut job: Job) {
        if let Err(m) = Self::validate(&job) {
            self.message(t("Ne može"), &m, None);
            return;
        }
        if job.policy == Policy::Ask {
            let conflicts: Vec<PathBuf> = match job.kind {
                JobKind::Pack { .. } => fs::symlink_metadata(&job.dest).ok().map(|_| vec![job.dest.clone()]).unwrap_or_default(),
                _ => job
                    .top_names()
                    .iter()
                    .map(|n| job.dest.join(n))
                    .filter(|t| fs::symlink_metadata(t).is_ok())
                    .collect(),
            };
            if !conflicts.is_empty() {
                self.dialog = Dialog::Conflict { job, conflicts };
                return;
            }
            job.policy = Policy::Overwrite;
        }
        if let JobKind::Pack { .. } = job.kind {
            if job.policy == Policy::Skip && job.dest.exists() {
                return;
            }
        }
        if job.needs_root() {
            self.dialog = Dialog::NeedRoot { job };
            return;
        }
        self.start(job, None);
    }

    fn start_root(&mut self, job: Job) {
        if crate::platform::IS_WINDOWS {
            self.start(job, Some(RootMode::Uac));
        } else if self.has_pkexec {
            self.start(job, Some(RootMode::Pkexec));
        } else {
            self.dialog = Dialog::SudoPass { job, pw: String::new(), error: None, focus: true };
        }
    }

    fn start(&mut self, job: Job, root: Option<RootMode>) {
        self.dialog = Dialog::None;
        let prog = ops::spawn(job.clone(), root.clone(), self.ctx.clone());
        let root = root.map(|r| match r {
            RootMode::Sudo(_) => RootMode::Sudo(String::new()),
            r => r,
        });
        self.running = Some(Running { prog, job, root });
    }

    fn poll_running(&mut self) {
        let done = match &self.running {
            Some(r) => r.prog.st.lock().unwrap().finished,
            None => false,
        };
        if !done {
            if self.running.is_none() && matches!(self.dialog, Dialog::None) && !self.queue.is_empty() {
                let j = self.queue.remove(0);
                self.submit(j);
            }
            return;
        }
        let r = self.running.take().unwrap();
        let result = r.prog.st.lock().unwrap().result.take().unwrap_or(Ok(()));
        let keep = match r.job.kind {
            JobKind::Mkdir | JobKind::Rename | JobKind::Pack { .. } => r.job.dest.file_name().map(|n| n.to_string_lossy().into_owned()),
            _ => None,
        };
        if r.job.open_after.is_none() {
            self.reload_all();
        }
        match result {
            Ok(()) => {
                if let Some((tmp, text, close)) = self.editor_save.take_if(|s| r.job.sources.first() == Some(&s.0)) {
                    if let Some(d) = tmp.parent() {
                        let _ = std::fs::remove_dir_all(d);
                    }
                    if close {
                        self.editor = None;
                    } else if let Some(ed) = &mut self.editor {
                        ed.mark_saved(text, t("Sačuvano kao administrator."));
                    }
                }
                if let Some(f) = &r.job.open_after {
                    let f = f.clone();
                    self.open_external(&f);
                    return;
                }
                if let Some(k) = keep {
                    for p in &mut self.panes {
                        if p.is_fs() && Some(p.path.as_path()) == r.job.dest.parent() {
                            p.load(self.show_hidden, Some(k.clone()));
                            let c = p.cursor;
                            p.set_cursor(c);
                        }
                    }
                }
                if matches!(r.job.kind, JobKind::Copy | JobKind::Move | JobKind::Delete { .. } | JobKind::Extract { .. } | JobKind::Pack { .. }) {
                    self.panes[self.active].selected.clear();
                }
            }
            Err(OpError { msg, perm, auth_fail }) => {
                self.queue.clear();
                if auth_fail && matches!(r.root, Some(RootMode::Sudo(_))) {
                    self.dialog = Dialog::SudoPass { job: r.job, pw: String::new(), error: Some(msg), focus: true };
                } else if msg != t("Operacija je otkazana.") {
                    let retry = if perm && r.root.is_none() { Some(r.job) } else { None };
                    self.message(t("Greška"), &msg, retry);
                }
            }
        }
    }

    // ------------------------------------------------------------ tastatura

    fn handle_keys(&mut self) {
        let ctx = self.ctx.clone();
        let k = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        let a = self.active;
        let sh = self.show_hidden;

        // clipboard i kucanje (filter)
        let mods = ctx.input(|i| i.modifiers);
        let mut clip_ev: Vec<Event> = Vec::new();
        let mut typed = String::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Copy | Event::Cut | Event::Paste(_) => {
                    clip_ev.push(e.clone());
                    false
                }
                Event::Text(t) if !mods.ctrl && !mods.alt && !t.trim().is_empty() => {
                    typed.push_str(t);
                    false
                }
                _ => true,
            })
        });
        for e in clip_ev {
            match e {
                Event::Copy => self.clip_copy(false),
                Event::Cut => self.clip_copy(true),
                Event::Paste(t) => self.clip_paste(Some(t)),
                _ => {}
            }
        }
        if !typed.is_empty() {
            self.panes[a].open_filter(&typed);
            return;
        }

        let mut a = a;
        let tabs = ctx.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::Tab));
        if tabs % 2 == 1 {
            self.active = 1 - self.active;
            a = self.active;
        }
        if k(Modifiers::NONE, Key::Escape) {
            if self.panes.iter().any(|p| p.bm_open) {
                self.panes.iter_mut().for_each(|p| p.bm_open = false);
            } else {
                self.panes[a].clear_filter();
            }
        }
        // tasteri za kretanje mogu stići više puta u jednom frejmu (brzo kucanje, auto-repeat)
        let kc = |m: Modifiers, key: Key| ctx.input_mut(|i| i.count_and_consume_key(m, key)) as isize;
        let n = kc(Modifiers::SHIFT, Key::ArrowDown);
        for _ in 0..n {
            self.panes[a].move_cursor(1, true);
        }
        let n = kc(Modifiers::SHIFT, Key::ArrowUp);
        for _ in 0..n {
            self.panes[a].move_cursor(-1, true);
        }
        if kc(Modifiers::NONE, Key::Home) > 0 {
            self.panes[a].set_cursor(0);
        }
        if kc(Modifiers::NONE, Key::End) > 0 {
            self.panes[a].set_cursor(usize::MAX);
        }
        let n = kc(Modifiers::NONE, Key::ArrowDown) - kc(Modifiers::NONE, Key::ArrowUp);
        if n != 0 {
            self.panes[a].move_cursor(n, false);
        }
        let pg = self.panes[a].page();
        let n = kc(Modifiers::NONE, Key::PageDown) - kc(Modifiers::NONE, Key::PageUp);
        if n != 0 {
            self.panes[a].move_cursor(n * pg, false);
        }
        let n = kc(Modifiers::NONE, Key::Space) + kc(Modifiers::NONE, Key::Insert);
        for _ in 0..n {
            self.panes[a].toggle_cursor_and_advance();
        }
        if k(Modifiers::SHIFT, Key::Enter) {
            self.exec(Cmd::OpenExternal);
        } else if k(Modifiers::NONE, Key::Enter) {
            self.exec(Cmd::Open);
        }
        if k(Modifiers::NONE, Key::Backspace) {
            self.panes[a].go_up(sh);
        }
        if k(Modifiers::CTRL, Key::A) {
            self.panes[a].select_all();
        }
        if k(Modifiers::CTRL, Key::H) {
            self.show_hidden = !self.show_hidden;
            self.reload_all();
        }
        if k(Modifiers::CTRL, Key::R) {
            self.reload_all();
        }
        if k(Modifiers::CTRL, Key::L) {
            self.panes[a].start_path_edit();
        }
        if k(Modifiers::CTRL, Key::F) {
            self.panes[a].open_filter("");
        }
        if k(Modifiers::CTRL, Key::U) {
            self.panes.swap(0, 1);
        }
        if k(Modifiers::CTRL, Key::D) {
            self.panes[a].bm_open = !self.panes[a].bm_open;
        }
        let nums = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        for (i, key) in nums.iter().enumerate() {
            if k(Modifiers::CTRL, *key) {
                if let Some(b) = self.bookmarks.get(i).cloned() {
                    self.panes[a].navigate(b, sh, None);
                }
            }
        }
        if k(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowRight) {
            self.send_to_other(0);
        }
        if k(Modifiers::CTRL | Modifiers::SHIFT, Key::ArrowLeft) {
            self.send_to_other(1);
        }
        if k(Modifiers::ALT, Key::ArrowLeft) {
            self.panes[a].go_back(sh);
        }
        if k(Modifiers::ALT, Key::ArrowRight) {
            self.panes[a].go_forward(sh);
        }
        if k(Modifiers::CTRL, Key::Plus) || k(Modifiers::CTRL, Key::Equals) {
            self.set_zoom(self.zoom * 1.1);
        }
        if k(Modifiers::CTRL, Key::Minus) {
            self.set_zoom(self.zoom / 1.1);
        }
        if k(Modifiers::CTRL, Key::Num0) {
            self.set_zoom(1.0);
        }
        if k(Modifiers::CTRL, Key::K) {
            self.exec(Cmd::Compare);
        }
        if k(Modifiers::ALT, Key::F7) || k(Modifiers::CTRL | Modifiers::SHIFT, Key::F) {
            self.exec(Cmd::Search);
        }
        if k(Modifiers::ALT, Key::F5) {
            self.exec(Cmd::Pack);
        }
        if k(Modifiers::ALT, Key::F9) {
            self.exec(Cmd::Unpack);
        }
        if k(Modifiers::SHIFT, Key::F2) {
            self.exec(Cmd::CompareDirs);
        } else if k(Modifiers::NONE, Key::F2) {
            self.exec(Cmd::Rename);
        }
        if k(Modifiers::NONE, Key::F5) {
            self.exec(Cmd::Copy);
        }
        if k(Modifiers::NONE, Key::F6) {
            self.exec(Cmd::Move);
        }
        if k(Modifiers::NONE, Key::F7) {
            self.exec(Cmd::Mkdir);
        }
        if k(Modifiers::SHIFT, Key::Delete) || k(Modifiers::SHIFT, Key::F8) {
            self.exec(Cmd::DeletePermanent);
        } else if k(Modifiers::NONE, Key::F8) || k(Modifiers::NONE, Key::Delete) {
            self.exec(Cmd::Delete);
        }
        if k(Modifiers::NONE, Key::F3) {
            self.exec(Cmd::View);
        }
        if k(Modifiers::NONE, Key::F4) {
            self.exec(Cmd::Edit);
        }
        if k(Modifiers::SHIFT, Key::F9) {
            self.exec(Cmd::ExternalTerminal);
        } else if k(Modifiers::NONE, Key::F9) {
            self.exec(Cmd::Terminal);
        }
        if self.term_open && k(Modifiers::CTRL, Key::Tab) {
            self.term_focus = true;
        }
    }

    /// Čuva fajl iz editora; ako nema prava upisa, čuva preko administratorskog režima.
    fn save_editor(&mut self) {
        let Some(ed) = &mut self.editor else { return };
        let close = ed.close_after_save();
        ed.set_status(None);
        // simbolička veza: menja se fajl na koji pokazuje, ne sama veza
        let path = std::fs::canonicalize(&ed.path).unwrap_or_else(|_| ed.path.clone());
        let data = ed.bytes();
        match std::fs::write(&path, &data) {
            Ok(()) => {
                let text = ed.text().to_string();
                ed.mark_saved(text, t("Sačuvano."));
                if close {
                    self.editor = None;
                    self.reload_all();
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                // privremena kopija sa istim imenom, pa kopiranje preko originala kao administrator
                let name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
                let tmp = match crate::util::temp_dir() {
                    Ok(d) => d.join(&name),
                    Err(e) => {
                        self.message(t("Greška"), &e.to_string(), None);
                        return;
                    }
                };
                if let Err(e) = std::fs::write(&tmp, &data) {
                    self.message(t("Greška"), &e.to_string(), None);
                    return;
                }
                // zadrži prava originala (npr. izvršni skript)
                if let Ok(md) = std::fs::metadata(&path) {
                    let _ = std::fs::set_permissions(&tmp, md.permissions());
                }
                // „sačuvano“ se potvrđuje tek kad kopiranje uspe (poll_running)
                ed.set_status(Some(t("Nije sačuvano.")));
                self.editor_save = Some((tmp.clone(), ed.text().to_string(), close));
                let dest = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.submit(Job::new(JobKind::Copy, vec![tmp], dest, Policy::Overwrite));
            }
            Err(e) => self.message(t("Greška"), &tr!("Ne mogu da sačuvam „{}”: {}", path.display(), e), None),
        }
    }

    /// Folder aktivnog panela (ili početni folder ako je panel u arhivi/rezultatima).
    fn term_dir(&self) -> PathBuf {
        let p = &self.panes[self.active];
        if p.is_fs() { p.path.clone() } else { self.home.clone() }
    }

    fn open_term(&mut self) {
        self.term_open = true;
        self.term_focus = true;
        if self.term.as_ref().is_none_or(|t| !t.alive()) {
            let dir = self.term_dir();
            match crate::term::Term::new(&dir, 12, 100, &self.ctx) {
                Ok(t) => self.term = Some(t),
                Err(e) => {
                    self.term_open = false;
                    self.message(t("Greška"), &tr!("Ne mogu da pokrenem terminal: {}", e), None);
                }
            }
        }
    }

    /// Tastatura i fokus ugrađenog terminala. Vraća true ako terminal preuzima tastaturu.
    fn term_keys(&mut self) -> bool {
        let ctx = self.ctx.clone();
        // klik određuje ko ima fokus
        if let Some(p) = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None }) {
            self.term_focus = self.term_open && self.term_rect.contains(p);
        }
        if !self.term_open || !self.term_focus {
            return false;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F9)) {
            self.exec(Cmd::ExternalTerminal);
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F9)) {
            self.exec(Cmd::Terminal);
            return true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Tab)) {
            self.term_focus = false;
            return true;
        }
        let dead = self.term.as_ref().is_none_or(|t| !t.alive());
        if dead {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                self.term = None;
                self.open_term();
            }
            return true;
        }
        if let Some(t) = &mut self.term {
            t.handle_input(&ctx);
        }
        true
    }

    // ------------------------------------------------------------ dijalozi

    fn dialogs(&mut self) {
        let pal = self.pal();
        let ctx = self.ctx.clone();

        if let Some(r) = &self.running {
            let st = r.prog.st.lock().unwrap();
            let (title, cur, frac, indet, txt) = (
                r.job.title(),
                st.current.clone(),
                if st.total_bytes > 0 {
                    (st.done_bytes as f32 / st.total_bytes as f32).min(1.0)
                } else if st.total_files > 0 {
                    st.done_files as f32 / st.total_files as f32
                } else {
                    0.0
                },
                st.indeterminate,
                if st.total_bytes > 0 {
                    tr!("{} od {}   ·   {} / {} fajlova", human_size(st.done_bytes), human_size(st.total_bytes), st.done_files, st.total_files)
                } else {
                    format!("{} / {}", st.done_files, st.total_files)
                },
            );
            drop(st);
            let is_root = r.root.is_some();
            let prog = r.prog.clone();
            // kratke operacije (npr. otvaranje fajla iz arhive) ne treba da trepću
            modal("progress", &pal).show(&ctx, |ui| {
                ui.set_width(460.0);
                ui.heading(title);
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(cur).small().color(pal.weak)).truncate());
                ui.add_space(6.0);
                if indet {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        if is_root {
                            ui.label(t("🔒 administratorski režim"));
                        }
                    });
                } else {
                    ui.add(ProgressBar::new(frac).show_percentage().animate(true));
                    ui.label(RichText::new(txt).small().color(pal.weak));
                }
                if !is_root {
                    ui.add_space(6.0);
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if ui.button(t("Otkaži")).clicked() {
                            prog.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                }
            });
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }

        let mut d = std::mem::replace(&mut self.dialog, Dialog::None);
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));

        let act = match &mut d {
            Dialog::None => Act::Keep,

            Dialog::CopyMove { mv, sources, dest, focus } => {
                let mut act = Act::Keep;
                modal("copymove", &pal).show(&ctx, |ui| {
                    ui.set_width(520.0);
                    ui.heading(if *mv { t("Premeštanje") } else { t("Kopiranje") });
                    ui.add_space(4.0);
                    ui.label(describe(sources));
                    ui.add_space(8.0);
                    ui.label(RichText::new(t("U folder:")).color(pal.weak));
                    let r = ui.add(TextEdit::singleline(dest).desired_width(f32::INFINITY));
                    focus_once(&r, focus);
                    ui.add_space(10.0);
                    let ok = buttons(ui, if *mv { t("Premesti") } else { t("Kopiraj") }, &pal, false);
                    if ok == Some(true) || (enter && r.lost_focus()) {
                        act = Act::Submit(Job::new(
                            if *mv { JobKind::Move } else { JobKind::Copy },
                            sources.clone(),
                            expand(dest),
                            Policy::Ask,
                        ));
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::ExtractTo { archive, items, base, total, dest, focus } => {
                let mut act = Act::Keep;
                modal("extractto", &pal).show(&ctx, |ui| {
                    ui.set_width(520.0);
                    ui.heading(t("Raspakivanje iz arhive"));
                    ui.add_space(4.0);
                    let names: Vec<String> = items.iter().map(|i| i.rsplit('/').next().unwrap_or(i).to_string()).collect();
                    ui.label(if names.len() == 1 { tr!("„{}”", names[0]) } else { tr!("{} stavki: {}", names.len(), names.iter().take(6).cloned().collect::<Vec<_>>().join(", ")) });
                    ui.label(RichText::new(tr!("iz {}", archive.display())).small().color(pal.weak));
                    ui.add_space(8.0);
                    ui.label(RichText::new(t("U folder:")).color(pal.weak));
                    let r = ui.add(TextEdit::singleline(dest).desired_width(f32::INFINITY));
                    focus_once(&r, focus);
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Raspakuj"), &pal, false);
                    if ok == Some(true) || (enter && r.lost_focus()) {
                        act = Act::Submit(Job::new(
                            JobKind::Extract { archive: archive.clone(), items: items.clone(), base: base.clone(), total: *total },
                            vec![],
                            expand(dest),
                            Policy::Ask,
                        ));
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Pack { sources, dir, name, format, focus } => {
                let mut act = Act::Keep;
                modal("pack", &pal).show(&ctx, |ui| {
                    ui.set_width(540.0);
                    ui.heading(t("Pakovanje"));
                    ui.add_space(4.0);
                    ui.label(describe(sources));
                    ui.add_space(8.0);
                    ui.label(RichText::new(t("Ime arhive:")).color(pal.weak));
                    let r = ui.horizontal(|ui| {
                        let r = ui.add(TextEdit::singleline(name).desired_width(ui.available_width() - 80.0));
                        ui.label(RichText::new(format.ext()).strong());
                        r
                    }).inner;
                    focus_once(&r, focus);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("Format:")).color(pal.weak));
                        for f in PackFormat::ALL {
                            ui.selectable_value(format, f, &f.ext()[1..]);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(t("U folder:")).color(pal.weak));
                    ui.add(TextEdit::singleline(dir).desired_width(f32::INFINITY));
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Spakuj"), &pal, false);
                    let n = name.trim();
                    if (ok == Some(true) || (enter && r.lost_focus())) && !n.is_empty() && !n.contains('/') {
                        act = Act::Submit(Job::new(
                            JobKind::Pack { format: *format },
                            sources.clone(),
                            expand(dir).join(format!("{n}{}", format.ext())),
                            Policy::Ask,
                        ));
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Unpack { archives, dest, subfolder, overwrite } => {
                let mut act = Act::Keep;
                modal("unpack", &pal).show(&ctx, |ui| {
                    ui.set_width(520.0);
                    ui.heading(t("Raspakivanje"));
                    ui.add_space(4.0);
                    ui.label(describe(archives));
                    ui.add_space(8.0);
                    ui.label(RichText::new(t("U folder:")).color(pal.weak));
                    ui.add(TextEdit::singleline(dest).desired_width(f32::INFINITY));
                    ui.add_space(4.0);
                    ui.checkbox(subfolder, t("Svaku arhivu u poseban folder (po imenu arhive)"));
                    ui.checkbox(overwrite, t("Prepiši postojeće fajlove"));
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Raspakuj"), &pal, false);
                    if ok == Some(true) || enter {
                        let base = expand(dest);
                        let jobs = archives
                            .iter()
                            .map(|a| {
                                let d = if *subfolder { base.join(archive::stem(a)) } else { base.clone() };
                                Job::new(
                                    JobKind::Extract { archive: a.clone(), items: vec![String::new()], base: String::new(), total: 0 },
                                    vec![],
                                    d,
                                    if *overwrite { Policy::Overwrite } else { Policy::Skip },
                                )
                            })
                            .collect();
                        act = Act::SubmitMany(jobs);
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Delete { sources, permanent } => {
                let mut act = Act::Keep;
                modal("delete", &pal).show(&ctx, |ui| {
                    ui.set_width(480.0);
                    ui.heading(t("Brisanje"));
                    ui.add_space(4.0);
                    ui.label(describe(sources));
                    ui.add_space(6.0);
                    ui.checkbox(permanent, t("Obriši trajno (bez otpada)"));
                    ui.add_space(10.0);
                    let label = if *permanent { t("Obriši trajno") } else { t("Premesti u otpad") };
                    let ok = buttons(ui, label, &pal, *permanent);
                    if ok == Some(true) || enter {
                        act = Act::Submit(Job::new(JobKind::Delete { permanent: *permanent }, sources.clone(), PathBuf::new(), Policy::Overwrite));
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Mkdir { parent, name, focus } => {
                let mut act = Act::Keep;
                modal("mkdir", &pal).show(&ctx, |ui| {
                    ui.set_width(440.0);
                    ui.heading(t("Novi folder"));
                    ui.add_space(6.0);
                    let r = ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY).hint_text(t("ime")));
                    focus_once(&r, focus);
                    let n = name.trim();
                    let valid = !n.is_empty() && !n.contains('/') && n != "." && n != "..";
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Napravi"), &pal, false);
                    if (ok == Some(true) || (enter && r.lost_focus())) && valid {
                        act = Act::Submit(Job::new(JobKind::Mkdir, vec![], parent.join(n), Policy::Skip));
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Conflict { job, conflicts } => {
                let mut act = Act::Keep;
                modal("conflict", &pal).show(&ctx, |ui| {
                    ui.set_width(500.0);
                    ui.heading(t("Već postoji"));
                    ui.add_space(4.0);
                    ui.label(tr!("U odredištu već postoji {} {}:", conflicts.len(), if conflicts.len() == 1 { t("stavka") } else { t("stavki") }));
                    list_paths(ui, conflicts, &pal);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button(t("Prepiši")).clicked() {
                            let mut j = job.clone();
                            j.policy = Policy::Overwrite;
                            act = Act::Submit(j);
                        }
                        if !matches!(job.kind, JobKind::Pack { .. }) && ui.button(t("Preskoči postojeće")).clicked() {
                            let mut j = job.clone();
                            j.policy = Policy::Skip;
                            act = Act::Submit(j);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(t("Otkaži")).clicked() || esc {
                                act = Act::Close;
                            }
                        });
                    });
                });
                act
            }

            Dialog::NeedRoot { job } => {
                let mut act = Act::Keep;
                let has_pk = self.has_pkexec;
                modal("needroot", &pal).show(&ctx, |ui| {
                    ui.set_width(540.0);
                    ui.heading(t("🔒 Potrebna su administratorska prava"));
                    ui.add_space(6.0);
                    ui.label(tr!("Nemate dozvolu za upis u „{}”.", job.blocked_dir().display()));
                    if matches!(job.kind, JobKind::Delete { .. }) {
                        ui.label(RichText::new(t("Brisanje kao administrator je trajno (bez otpada).")).color(pal.danger));
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Biće izvršeno:")).small().color(pal.weak));
                    Frame::new().fill(pal.input).corner_radius(6).inner_margin(Margin::same(8)).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(job.root_preview()).monospace()).wrap());
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if crate::platform::IS_WINDOWS {
                            t("Windows će zatražiti dozvolu administratora (UAC).")
                        } else if has_pk {
                            t("Sistem će tražiti vašu lozinku (pkexec).")
                        } else {
                            t("Tražiće se vaša sudo lozinka.")
                        })
                            .small()
                            .color(pal.weak),
                    );
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Nastavi kao administrator"), &pal, false);
                    if ok == Some(true) {
                        act = Act::Root(job.clone());
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::SudoPass { job, pw, error, focus } => {
                let mut act = Act::Keep;
                modal("sudo", &pal).show(&ctx, |ui| {
                    ui.set_width(420.0);
                    ui.heading(t("🔒 sudo lozinka"));
                    ui.add_space(6.0);
                    let r = ui.add(TextEdit::singleline(pw).password(true).desired_width(f32::INFINITY).hint_text(t("lozinka")));
                    focus_once(&r, focus);
                    if let Some(e) = error {
                        ui.label(RichText::new(e.as_str()).color(pal.danger));
                    }
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Potvrdi"), &pal, false);
                    if ok == Some(true) || (enter && r.lost_focus()) {
                        act = Act::Sudo(job.clone(), std::mem::take(pw));
                    } else if ok == Some(false) || esc {
                        pw.clear();
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Update { version } => {
                let mut act = Act::Keep;
                modal("update", &pal).show(&ctx, |ui| {
                    ui.set_width(440.0);
                    ui.heading(t("Nova verzija Dvopanela"));
                    ui.add_space(6.0);
                    ui.label(tr!("Dostupna je verzija {} (trenutna: {}).", version, update::VERSION));
                    ui.label(
                        RichText::new(tr!("Spisak izmena: github.com/{}/releases", update::REPO))
                            .small()
                            .color(pal.weak),
                    );
                    ui.add_space(10.0);
                    let ok = buttons(ui, t("Preuzmi i instaliraj"), &pal, false);
                    if ok == Some(true) {
                        self.updater.download(version.clone(), ctx.clone());
                        act = Act::Close;
                    } else if ok == Some(false) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Settings => {
                let mut act = Act::Keep;
                let pal2 = pal;
                modal("settings", &pal).show(&ctx, |ui| {
                    if self.settings_ui(ui, &pal2) || esc {
                        act = Act::Close;
                    }
                });
                act
            }

            Dialog::Message { title, text, retry_root } => {
                let mut act = Act::Keep;
                modal("msg", &pal).show(&ctx, |ui| {
                    ui.set_width(480.0);
                    ui.heading(title.as_str());
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(text.as_str()).wrap());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if let Some(j) = retry_root {
                            if ui
                                .add(Button::new(RichText::new(t("🔒 Ponovi kao administrator")).color(egui::Color32::WHITE)).fill(pal.accent))
                                .clicked()
                            {
                                act = Act::Root(j.clone());
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(t("U redu")).clicked() || esc || (enter && retry_root.is_none()) {
                                act = Act::Close;
                            }
                        });
                    });
                });
                act
            }
            Dialog::MakeExec { file } => {
                let mut act = Act::Keep;
                let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                modal("makeexec", &pal).show(&ctx, |ui| {
                    ui.set_width(480.0);
                    ui.heading(t("Pokretanje programa"));
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(tr!("„{}” je program, ali nema pravo izvršavanja.\nDa ga označim kao izvršni i pokrenem?", name)).wrap());
                    if !crate::platform::owns(file) {
                        ui.add_space(4.0);
                        ui.label(RichText::new(t("Fajl pripada drugom korisniku, pa će biti tražena administratorska lozinka.")).color(pal.weak));
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(Button::new(RichText::new(t("Označi kao izvršni i pokreni")).color(egui::Color32::WHITE)).fill(pal.accent))
                            .clicked()
                            || enter
                        {
                            let mut j = Job::new(JobKind::MakeExec, vec![file.clone()], file.clone(), Policy::Overwrite);
                            j.open_after = Some(file.clone());
                            act = Act::Submit(j);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(t("Otkaži")).clicked() || esc {
                                act = Act::Close;
                            }
                        });
                    });
                });
                act
            }
        };

        match act {
            Act::Keep => self.dialog = d,
            Act::Close => {}
            Act::Submit(j) => self.submit(j),
            Act::SubmitMany(mut jobs) => {
                if !jobs.is_empty() {
                    let first = jobs.remove(0);
                    self.queue = jobs;
                    self.submit(first);
                }
            }
            Act::Root(j) => self.start_root(j),
            Act::Sudo(j, pw) => self.start(j, Some(RootMode::Sudo(pw))),
        }
    }

    // ------------------------------------------------------------ pretraga

    fn search_ui(&mut self) {
        if !self.search.open {
            return;
        }
        let pal = self.pal();
        let ctx = self.ctx.clone();
        let mut close = false;
        let mut goto: Option<PathBuf> = None;
        let mut feed = false;
        let running = self.search.state.as_ref().is_some_and(|s| !s.done.load(Ordering::Relaxed));
        if running {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let s = &mut self.search;
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        modal("search", &pal).show(&ctx, |ui| {
            ui.set_width(760.0);
            ui.heading(t("Pretraga"));
            ui.add_space(6.0);
            let mut start = false;
            egui::Grid::new("sgrid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label(RichText::new(t("Traži u:")).color(pal.weak));
                ui.add(TextEdit::singleline(&mut s.root).desired_width(600.0));
                ui.end_row();
                ui.label(RichText::new(t("Ime fajla:")).color(pal.weak));
                let r = ui.add(TextEdit::singleline(&mut s.name).desired_width(600.0).hint_text(t("npr. *.rs; *.toml  ili deo imena (prazno = sve)")));
                if s.focus {
                    r.request_focus();
                    s.focus = false;
                }
                if r.lost_focus() && enter {
                    start = true;
                }
                ui.end_row();
                ui.label(RichText::new(t("Sadrži tekst:")).color(pal.weak));
                let r = ui.add(TextEdit::singleline(&mut s.content).desired_width(600.0).hint_text(t("prazno = ne traži po sadržaju")));
                if r.lost_focus() && enter {
                    start = true;
                }
                ui.end_row();
                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.subdirs, t("Podfolderi"));
                    ui.checkbox(&mut s.hidden, t("Skriveni fajlovi"));
                    ui.checkbox(&mut s.case, t("Razlikuj velika i mala slova"));
                });
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if running {
                    if ui.button(t("■ Zaustavi")).clicked() {
                        if let Some(st) = &s.state {
                            st.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                    ui.spinner();
                } else if ui
                    .add(Button::new(RichText::new(t("🔎 Traži")).color(egui::Color32::WHITE)).fill(pal.accent).min_size(egui::vec2(90.0, 28.0)))
                    .clicked()
                {
                    start = true;
                }
                if let Some(st) = &s.state {
                    let n = st.results.lock().unwrap().len();
                    let scanned = st.scanned.load(Ordering::Relaxed);
                    let txt = if running {
                        tr!("pronađeno {}, pregledano {} …  {}", n, scanned, st.current.lock().unwrap())
                    } else {
                        tr!("pronađeno {}, pregledano {}", n, scanned)
                    };
                    ui.add(egui::Label::new(RichText::new(txt).small().color(pal.weak)).truncate());
                }
            });
            if start && !running {
                let root = expand(&s.root);
                if root.is_dir() {
                    s.sel = None;
                    s.state = Some(search::start(
                        search::Params {
                            root,
                            name: s.name.clone(),
                            content: s.content.clone(),
                            case_sensitive: s.case,
                            hidden: s.hidden,
                            subdirs: s.subdirs,
                        },
                        ctx.clone(),
                    ));
                }
            }
            ui.add_space(6.0);
            let results: Vec<PathBuf> = s.state.as_ref().map(|st| st.results.lock().unwrap().clone()).unwrap_or_default();
            Frame::new().fill(pal.input).corner_radius(6).inner_margin(Margin::same(4)).show(ui, |ui| {
                ui.set_min_height(300.0);
                ui.set_max_height(300.0);
                let root = expand(&s.root);
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(300.0).show_rows(ui, 22.0, results.len(), |ui, range| {
                    for i in range {
                        let p = &results[i];
                        let rel = p.strip_prefix(&root).unwrap_or(p).display().to_string();
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), Sense::click());
                        if s.sel == Some(i) {
                            ui.painter().rect_filled(rect, 4.0, pal.cursor);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 4.0, pal.hover);
                        }
                        let col = if p.is_dir() { pal.dir } else { pal.text };
                        ui.painter().with_clip_rect(rect).text(rect.left_center() + egui::vec2(6.0, 0.0), Align2::LEFT_CENTER, rel, egui::FontId::proportional(13.5), col);
                        if resp.clicked() {
                            s.sel = Some(i);
                        }
                        if resp.double_clicked() {
                            goto = Some(p.clone());
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let has_sel = s.sel.is_some_and(|i| i < results.len());
                if ui.add_enabled(has_sel, Button::new(t("Idi na fajl"))).clicked() {
                    goto = s.sel.map(|i| results[i].clone());
                }
                if ui.add_enabled(!results.is_empty() && !running, Button::new(t("Prikaži u panelu"))).on_hover_text(t("Rezultati kao lista u aktivnom panelu — mogu da se kopiraju, brišu…")).clicked() {
                    feed = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Zatvori")).clicked() || esc {
                        close = true;
                    }
                });
            });
        });
        let a = self.active;
        let sh = self.show_hidden;
        if let Some(p) = goto {
            if let Some(parent) = p.parent() {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                self.panes[a].navigate(parent.to_path_buf(), sh, name);
            }
            close = true;
        }
        if feed {
            let st = self.search.state.as_ref().unwrap();
            let items = st.results.lock().unwrap().clone();
            let mut title = tr!("„{}”", if self.search.name.is_empty() { "*" } else { &self.search.name });
            if !self.search.content.is_empty() {
                title.push_str(&tr!(" sa tekstom „{}”", self.search.content));
            }
            title.push_str(&tr!(" · {} rezultata", items.len()));
            self.panes[a].show_results(title, items, expand(&self.search.root), sh);
            close = true;
        }
        if close {
            if let Some(st) = &self.search.state {
                st.cancel.store(true, Ordering::Relaxed);
            }
            self.search.open = false;
        }
    }

    // ------------------------------------------------------------ naslovna traka

    fn title_bar(&mut self, ui: &mut Ui, pal: &Palette) {
        let ctx = self.ctx.clone();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let full = ui.max_rect();
        let drag = ui.interact(full, Id::unique("titlebar"), Sense::click_and_drag());
        if self.xmas {
            let time = ctx.input(|i| i.time);
            theme::paint_xmas(ui.painter(), full, time, self.dark);
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started_by(PointerButton::Primary) && !self.near_edge(&ctx) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            let (r, lr) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
            paint_logo(ui.painter(), r, pal);
            if lr.on_hover_text(t("O programu")).clicked() {
                self.kde_blur = None;
                self.dialog = Dialog::Settings;
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Dvopanel").strong().color(pal.text));
            let p = &self.panes[self.active];
            let where_ = match &p.loc {
                crate::pane::Loc::Archive { file, .. } => file.display().to_string(),
                _ => p.path.display().to_string(),
            };
            ui.label(RichText::new(format!("—  {where_}")).color(pal.weak));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if win_button(ui, 2, pal).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if win_button(ui, if maximized { 3 } else { 1 }, pal).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                if win_button(ui, 0, pal).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.add_space(6.0);
                if ui
                    .add(Button::new(RichText::new("⚙").size(16.0).color(pal.weak)).frame(false).min_size(egui::vec2(28.0, 26.0)))
                    .on_hover_text(t("Podešavanja i O programu"))
                    .clicked()
                {
                    self.kde_blur = None;
                self.dialog = Dialog::Settings;
                }
                ui.add_space(12.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                match self.updater.state() {
                    update::State::Available(v) => {
                        if ui
                            .add(Button::new(RichText::new(tr!("⬆ Nova verzija {}", v)).color(egui::Color32::WHITE)).fill(pal.accent))
                            .clicked()
                        {
                            self.dialog = Dialog::Update { version: v };
                        }
                    }
                    update::State::Downloading(_) => {
                        ui.label(RichText::new(t("preuzimam novu verziju…")).small().color(pal.weak));
                        ui.spinner();
                    }
                    update::State::Ready(v) => {
                        if ui
                            .add(Button::new(RichText::new(tr!("↻ Restartuj za {}", v)).color(egui::Color32::WHITE)).fill(pal.accent))
                            .on_hover_text(t("Nova verzija je instalirana"))
                            .clicked()
                            && update::restart()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                    update::State::Error(e) => {
                        *self.updater.st.lock().unwrap() = update::State::Idle;
                        self.message(t("Ažuriranje"), &e, None);
                    }
                    _ => {}
                }
                if ui
                    .add(Button::new(if self.dark { "☀" } else { "🌙" }).frame(false).min_size(egui::vec2(28.0, 26.0)))
                    .on_hover_text(t("Svetla / tamna tema"))
                    .clicked()
                {
                    self.dark = !self.dark;
                    theme::apply(&ctx, self.dark, self.xmas);
                }
                if ui
                    .add(Button::new(RichText::new("❄").color(if self.xmas { pal.accent } else { pal.weak })).frame(false).min_size(egui::vec2(28.0, 26.0)))
                    .on_hover_text(t("Božićna tema"))
                    .clicked()
                {
                    self.xmas = !self.xmas;
                    theme::apply(&ctx, self.dark, self.xmas);
                }
                let is_sr = crate::i18n::lang() == crate::i18n::Lang::Sr;
                if ui
                    .add(Button::new(RichText::new(if is_sr { "SR" } else { "EN" }).small().strong()).min_size(egui::vec2(30.0, 22.0)))
                    .on_hover_text(t("Jezik: srpski / engleski"))
                    .clicked()
                {
                    crate::i18n::set_lang(if is_sr { crate::i18n::Lang::En } else { crate::i18n::Lang::Sr });
                }
                if ui.selectable_label(self.show_hidden, t("Skriveni fajlovi")).on_hover_text("Ctrl+H").clicked() {
                    self.show_hidden = !self.show_hidden;
                    self.reload_all();
                }
            });
        });
    }

    fn edge_dir(&self, ctx: &Context) -> Option<ResizeDirection> {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return None;
        }
        let r = ctx.content_rect();
        let p = ctx.input(|i| i.pointer.hover_pos())?;
        let m = 6.0;
        let (l, rr, t, b) = (p.x - r.left() < m, r.right() - p.x < m, p.y - r.top() < m, r.bottom() - p.y < m);
        use ResizeDirection::*;
        Some(match (l, rr, t, b) {
            (true, _, true, _) => NorthWest,
            (_, true, true, _) => NorthEast,
            (true, _, _, true) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => West,
            (_, true, ..) => East,
            (_, _, true, _) => North,
            (_, _, _, true) => South,
            _ => return None,
        })
    }

    fn near_edge(&self, ctx: &Context) -> bool {
        self.edge_dir(ctx).is_some()
    }

    fn handle_resize(&self) {
        let ctx = &self.ctx;
        let Some(dir) = self.edge_dir(ctx) else { return };
        use ResizeDirection::*;
        ctx.set_cursor_icon(match dir {
            North | South => CursorIcon::ResizeVertical,
            East | West => CursorIcon::ResizeHorizontal,
            NorthWest | SouthEast => CursorIcon::ResizeNwSe,
            NorthEast | SouthWest => CursorIcon::ResizeNeSw,
        });
        if ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    fn fkey_bar(&mut self, ui: &mut Ui, pal: &Palette) -> Option<Cmd> {
        let mut cmd = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let groups: [&[(&str, &str, Cmd)]; 2] = [
                &[
                    ("F3", t("Pregled"), Cmd::View),
                    ("F4", t("Izmeni"), Cmd::Edit),
                    ("F2", t("Preimenuj"), Cmd::Rename),
                    ("F5", t("Kopiraj"), Cmd::Copy),
                    ("F6", t("Premesti"), Cmd::Move),
                    ("F7", t("Novi folder"), Cmd::Mkdir),
                    ("F8", t("Obriši"), Cmd::Delete),
                    ("F9", "Terminal", Cmd::Terminal),
                ],
                &[
                    ("Alt+F7", t("Pretraga"), Cmd::Search),
                    ("Ctrl+K", t("Uporedi"), Cmd::Compare),
                    ("Alt+F5", t("Spakuj"), Cmd::Pack),
                    ("Alt+F9", t("Raspakuj"), Cmd::Unpack),
                ],
            ];
            for (gi, g) in groups.iter().enumerate() {
                if gi > 0 {
                    ui.add_space(6.0);
                }
                for (key, label, c) in g.iter() {
                    if icon_button(ui, *c, label, key, pal).clicked() {
                        cmd = Some(*c);
                    }
                }
            }
        });
        cmd
    }

    fn settings_ui(&mut self, ui: &mut Ui, pal: &Palette) -> bool {
        let ctx = self.ctx.clone();
        let mut close = false;
        ui.set_width(600.0);
        ui.heading(t("Podešavanja"));
        ui.add_space(8.0);
        egui::Grid::new("settings").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            ui.label(RichText::new(t("Jezik")).color(pal.weak));
            ui.horizontal(|ui| {
                let mut l = crate::i18n::lang();
                ui.selectable_value(&mut l, crate::i18n::Lang::En, "English");
                ui.selectable_value(&mut l, crate::i18n::Lang::Sr, "Srpski");
                if l != crate::i18n::lang() {
                    crate::i18n::set_lang(l);
                }
            });
            ui.end_row();

            ui.label(RichText::new(t("Tema")).color(pal.weak));
            ui.horizontal(|ui| {
                let (d, x) = (self.dark, self.xmas);
                ui.selectable_value(&mut self.dark, true, t("Tamna"));
                ui.selectable_value(&mut self.dark, false, t("Svetla"));
                ui.add_space(8.0);
                ui.checkbox(&mut self.xmas, t("Božićna"));
                if (d, x) != (self.dark, self.xmas) {
                    theme::apply(&ctx, self.dark, self.xmas);
                }
            });
            ui.end_row();

            ui.label(RichText::new(t("Font u panelima")).color(pal.weak));
            ui.horizontal(|ui| {
                let list = self.font_list.get_or_insert_with(theme::system_fonts);
                let current = self
                    .font
                    .as_ref()
                    .and_then(|f| list.iter().find(|(_, p)| p == f).map(|(n, _)| n.clone()))
                    .unwrap_or_else(|| default_font_label().to_string());
                let mut chosen: Option<Option<PathBuf>> = None;
                egui::ComboBox::from_id_salt("font")
                    .selected_text(current)
                    .width(300.0)
                    .height(360.0)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(self.font.is_none(), default_font_label()).clicked() {
                            chosen = Some(None);
                        }
                        for (name, path) in list.iter() {
                            if ui.selectable_label(self.font.as_ref() == Some(path), name).clicked() {
                                chosen = Some(Some(path.clone()));
                            }
                        }
                    });
                if let Some(c) = chosen {
                    if theme::load_fonts(&ctx, c.as_deref()) {
                        self.font = c;
                    } else {
                        theme::load_fonts(&ctx, self.font.as_deref());
                    }
                }
            });
            ui.end_row();

            ui.label(RichText::new(t("Veličina liste")).color(pal.weak));
            ui.horizontal(|ui| {
                let mut pct = (self.zoom * 100.0).round();
                if ui.add(egui::Slider::new(&mut pct, 70.0..=250.0).step_by(5.0).suffix(" %")).changed() {
                    self.set_zoom(pct / 100.0);
                }
                if ui.button("100 %").clicked() {
                    self.set_zoom(1.0);
                }
            });
            ui.end_row();
            ui.label("");
            ui.label(RichText::new(t("Ctrl + točkić miša iznad liste, ili Ctrl + / Ctrl − / Ctrl 0")).small().color(pal.weak));
            ui.end_row();

            ui.label(RichText::new(t("Providnost")).color(pal.weak));
            ui.horizontal(|ui| {
                let mut v = self.transparency;
                if ui.add(egui::Slider::new(&mut v, 0..=MAX_TRANSPARENCY).step_by(1.0).suffix(" %")).changed() {
                    self.transparency = v;
                }
                if ui.button(format!("{DEFAULT_TRANSPARENCY} %")).clicked() {
                    self.transparency = DEFAULT_TRANSPARENCY;
                }
            });
            ui.end_row();
            // ---------- zamućenje (KDE kompozitor / Windows acrylic)
            ui.label(RichText::new(t("Zamućenje")).color(pal.weak));
            let state = *self.kde_blur.get_or_insert_with(crate::platform::kde_blur_state);
            match state {
                Some((mut on, mut strength)) => {
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, t("uključeno")).changed() {
                            crate::platform::kde_set_blur_enabled(on);
                            self.kde_blur = Some(Some((on, strength)));
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(t("jačina")).color(pal.weak));
                        let r = ui.add_enabled(on, egui::Slider::new(&mut strength, 1..=15));
                        if r.changed() {
                            self.kde_blur = Some(Some((on, strength)));
                        }
                        // primeni kad se klizač pusti (ili promeni tastaturom)
                        if r.drag_stopped() || (r.changed() && !r.dragged()) {
                            crate::platform::kde_set_blur_strength(strength);
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.label(
                        RichText::new(t("KDE podešavanje: važi za sve prozore sa zamućenjem (Podešavanja sistema → Efekti radne površine → Zamućenje)."))
                            .small()
                            .color(pal.weak),
                    );
                }
                None => {
                    ui.label(
                        RichText::new(if crate::platform::IS_WINDOWS {
                            t("Windows acrylic efekat (jačina je fiksna).")
                        } else {
                            t("Potreban je KDE Plasma (KWin).")
                        })
                        .small()
                        .color(pal.weak),
                    );
                }
            }
            ui.end_row();

            let note = if !self.transparent_window && self.transparency > 0 {
                Some(t("Uključuje se posle ponovnog pokretanja programa."))
            } else if self.transparent_window && !self.blur_ok {
                Some(t("Zamućenje nije dostupno; pozadina je samo providna."))
            } else {
                None
            };
            if let Some(n) = note {
                ui.label("");
                ui.label(RichText::new(n).small().color(pal.sel_text));
                ui.end_row();
            }
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        // ---------- O programu
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), Sense::hover());
            paint_logo(ui.painter(), r, pal);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Dvopanel").size(20.0).strong());
                ui.label(tr!("Verzija {}", update::VERSION));
                let commit = env!("DVOPANEL_COMMIT");
                let build = if commit.is_empty() {
                    tr!("Build: {}", env!("DVOPANEL_BUILD_DATE"))
                } else {
                    tr!("Build: {}  ·  commit {}", env!("DVOPANEL_BUILD_DATE"), commit)
                };
                ui.label(RichText::new(build).small().color(pal.weak));
                ui.hyperlink_to(format!("github.com/{}", update::REPO), format!("https://github.com/{}", update::REPO));
                ui.label(RichText::new(t("Licenca: Unlicense (javno vlasništvo)")).small().color(pal.weak));
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            match self.updater.state() {
                update::State::Checking => {
                    ui.spinner();
                    ui.label(t("Proveravam…"));
                }
                update::State::UpToDate => {
                    ui.label(RichText::new(t("Imaš najnoviju verziju.")).color(pal.exec));
                }
                update::State::Available(v) => {
                    if ui.add(Button::new(RichText::new(tr!("⬆ Nova verzija {}", v)).color(egui::Color32::WHITE)).fill(pal.accent)).clicked() {
                        self.updater.download(v, ctx.clone());
                    }
                }
                update::State::Downloading(_) => {
                    ui.spinner();
                    ui.label(t("preuzimam novu verziju…"));
                }
                update::State::Ready(v) => {
                    ui.label(RichText::new(tr!("Verzija {} je instalirana — restartuj program.", v)).color(pal.exec));
                }
                _ => {
                    if update::install_path().is_none() {
                        ui.label(RichText::new(t("Razvojna verzija — automatsko ažuriranje je isključeno.")).small().color(pal.weak));
                    } else if ui.button(t("Proveri ažuriranja")).clicked() {
                        self.updater.check(ctx.clone());
                    }
                }
            }
        });
        ui.add_space(10.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(Button::new(t("Zatvori")).min_size(egui::vec2(90.0, 28.0))).clicked() {
                close = true;
            }
        });
        close
    }
}

fn default_font_label() -> &'static str {
    if crate::platform::IS_WINDOWS { t("Podrazumevani (Segoe UI)") } else { t("Podrazumevani (Noto Sans)") }
}

/// Dugme donje trake: ikonica, naziv i taster.
fn icon_button(ui: &mut Ui, cmd: Cmd, label: &str, key: &str, pal: &Palette) -> egui::Response {
    let fl = egui::FontId::proportional(13.5);
    let fk = egui::FontId::proportional(10.5);
    let gl = ui.painter().layout_no_wrap(label.to_string(), fl, pal.text);
    let gk = ui.painter().layout_no_wrap(key.to_string(), fk, pal.weak);
    let icon = 16.0;
    let w = 7.0 + icon + 5.0 + gl.size().x + 4.0 + gk.size().x + 7.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 30.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.is_pointer_button_down_on() {
        pal.accent.gamma_multiply(0.35)
    } else if resp.hovered() {
        pal.button_hover
    } else {
        pal.button
    };
    p.rect_filled(rect, 6.0, fill);
    let ir = Rect::from_min_size(rect.left_center() + egui::vec2(7.0, -icon / 2.0), egui::vec2(icon, icon));
    crate::icons::paint(p, ir, cmd, pal.accent);
    let x = ir.right() + 5.0;
    p.galley(egui::pos2(x, rect.center().y - gl.size().y / 2.0), gl.clone(), pal.text);
    p.galley(egui::pos2(x + gl.size().x + 4.0, rect.center().y - gk.size().y / 2.0 + 1.0), gk, pal.weak);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn focus_once(r: &egui::Response, focus: &mut bool) {
    if *focus {
        r.request_focus();
        *focus = false;
    }
}

/// Mali logo (isti motiv kao ikonica).
fn paint_logo(p: &egui::Painter, r: Rect, pal: &Palette) {
    let w = r.width();
    let l = Rect::from_min_size(r.min + egui::vec2(w * 0.05, w * 0.12), egui::vec2(w * 0.42, w * 0.76));
    let rr = Rect::from_min_size(r.min + egui::vec2(w * 0.53, w * 0.12), egui::vec2(w * 0.42, w * 0.76));
    p.rect_stroke(l, 3.0, Stroke::new(1.8, pal.accent), egui::StrokeKind::Inside);
    p.rect_stroke(rr, 3.0, Stroke::new(1.5, pal.weak), egui::StrokeKind::Inside);
}

/// 0 = minimizuj, 1 = maksimizuj, 2 = zatvori, 3 = vrati
fn win_button(ui: &mut Ui, kind: u8, pal: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(46.0, 34.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        let c = if kind == 2 { egui::Color32::from_rgb(0xd9, 0x4a, 0x4a) } else { pal.button_hover };
        p.rect_filled(rect, 0.0, c);
    }
    let col = if resp.hovered() && kind == 2 { egui::Color32::WHITE } else { pal.text };
    let s = Stroke::new(1.3, col);
    let c = rect.center();
    let h = 5.0;
    match kind {
        0 => {
            p.hline((c.x - h)..=(c.x + h), c.y, s);
        }
        1 => {
            p.rect_stroke(Rect::from_center_size(c, egui::vec2(2.0 * h, 2.0 * h)), 1.0, s, egui::StrokeKind::Middle);
        }
        3 => {
            p.rect_stroke(Rect::from_center_size(c + egui::vec2(-1.5, 1.5), egui::vec2(8.0, 8.0)), 1.0, s, egui::StrokeKind::Middle);
            p.line_segment([c + egui::vec2(-2.5, -4.5), c + egui::vec2(5.5, -4.5)], s);
            p.line_segment([c + egui::vec2(5.5, -4.5), c + egui::vec2(5.5, 3.5)], s);
        }
        _ => {
            p.line_segment([c + egui::vec2(-h, -h), c + egui::vec2(h, h)], s);
            p.line_segment([c + egui::vec2(-h, h), c + egui::vec2(h, -h)], s);
        }
    }
    resp
}

fn modal(id: &str, pal: &Palette) -> Modal {
    Modal::new(Id::unique(id)).frame(
        Frame::new()
            .fill(pal.popup)
            .stroke(egui::Stroke::new(1.0, pal.pane_border))
            .corner_radius(12)
            .inner_margin(Margin::same(20)),
    )
}

fn describe(sources: &[PathBuf]) -> String {
    if sources.len() == 1 {
        tr!("„{}”", sources[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    } else {
        let names: Vec<String> =
            sources.iter().take(6).filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
        let more = if sources.len() > 6 { tr!(" i još {}", sources.len() - 6) } else { String::new() };
        tr!("{} stavki: {}{}", sources.len(), names.join(", "), more)
    }
}

fn list_paths(ui: &mut Ui, paths: &[PathBuf], pal: &Palette) {
    for p in paths.iter().take(8) {
        ui.label(RichText::new(format!("  • {}", p.display())).small().color(pal.weak));
    }
    if paths.len() > 8 {
        ui.label(RichText::new(tr!("  … i još {}", paths.len() - 8)).small().color(pal.weak));
    }
}

fn buttons(ui: &mut Ui, ok_label: &str, pal: &Palette, danger: bool) -> Option<bool> {
    let mut r = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let fill = if danger { pal.danger } else { pal.accent };
        if ui
            .add(Button::new(RichText::new(ok_label).color(egui::Color32::WHITE)).fill(fill).min_size(egui::vec2(90.0, 28.0)))
            .clicked()
        {
            r = Some(true);
        }
        if ui.add(Button::new(t("Otkaži")).min_size(egui::vec2(80.0, 28.0))).clicked() {
            r = Some(false);
        }
    });
    r
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll_running();

        if self.drives_at.elapsed() > Duration::from_secs(3) {
            self.drives = drives::list();
            self.drives_at = Instant::now();
        }
        if self.running.is_none() {
            for p in &mut self.panes {
                p.check_changed(self.show_hidden);
            }
        }
        let idle = matches!(self.dialog, Dialog::None) && self.running.is_none() && !self.search.open;
        if !idle {
            self.panes.iter_mut().for_each(|p| p.bm_open = false);
        }
        if idle && !self.ctx.text_edit_focused() {
            // tastatura pripada panelima: dugmad ne smeju da preuzmu fokus (Tab, strelice, Enter)
            self.ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            let overlay = self.diff.is_some() || self.editor.is_some();
            let term_has_keys = !overlay && self.term_keys();
            if !term_has_keys && !overlay && !self.panes.iter().any(|p| p.is_busy()) {
                self.handle_keys();
            }
        }

        let pal = self.pal();
        let mut cmds: Vec<Cmd> = Vec::new();
        // bočni tasteri miša: nazad / napred u panelu ispod miša (ili aktivnom)
        if idle && self.diff.is_none() && self.editor.is_none() {
            let (b, f, pos) = self.ctx.input(|i| {
                (
                    i.pointer.button_pressed(PointerButton::Extra1),
                    i.pointer.button_pressed(PointerButton::Extra2),
                    i.pointer.hover_pos(),
                )
            });
            if b || f {
                let k = pos
                    .and_then(|p| self.panes.iter().position(|pn| pn.list_rect.expand(60.0).contains(p)))
                    .unwrap_or(self.active);
                self.active = k;
                if b {
                    self.panes[k].go_back(self.show_hidden);
                } else {
                    self.panes[k].go_forward(self.show_hidden);
                }
            }
        }
        // Ctrl + točkić iznad liste: tačno jedan korak po pomeraju (samo u prvom prolazu frejma)
        if self.ctx.current_pass_index() == 0 {
            let (steps, pos): (i32, Option<egui::Pos2>) = self.ctx.input(|i| {
                let st = i
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        Event::MouseWheel { delta, modifiers, .. } if modifiers.ctrl || modifiers.command => {
                            Some(delta.y.signum() as i32)
                        }
                        _ => None,
                    })
                    .sum();
                (st, i.pointer.hover_pos())
            });
            // neki sistemi šalju dva događaja po pomeraju točkića: najviše jedan korak na 60 ms
            let ready = self.last_zoom.is_none_or(|t0| t0.elapsed().as_millis() >= 60);
            if steps != 0 && ready && pos.is_some_and(|p| self.panes.iter().any(|pn| pn.list_rect.contains(p))) {
                self.set_zoom(self.zoom * 1.1f32.powi(steps.signum()));
                self.last_zoom = Some(Instant::now());
            }
        }
        for p in &mut self.panes {
            p.zoom = self.zoom;
        }

        self.handle_resize();

        Panel::top("title")
            .show_separator_line(false)
            .exact_size(36.0)
            .frame(Frame::new().fill(pal.title).inner_margin(Margin { left: 8, right: 0, top: 0, bottom: 0 }))
            .show(ui, |ui| self.title_bar(ui, &pal));

        if self.diff.is_none() && self.editor.is_none() {
            Panel::bottom("fkeys")
                .show_separator_line(false)
                .frame(Frame::new().fill(pal.bg).inner_margin(Margin::symmetric(10, 8)))
                .show(ui, |ui| {
                    if let Some(c) = self.fkey_bar(ui, &pal) {
                        cmds.push(c);
                    }
                });
            if self.term_open {
                if self.panes[self.active].is_fs() {
                    let d = self.panes[self.active].path.clone();
                    if let Some(t) = &mut self.term {
                        t.sync_dir(&d);
                    }
                }
                let focused = self.term_focus;
                Panel::bottom("terminal")
                    .resizable(true)
                    .default_size(230.0)
                    .size_range(90.0..=900.0)
                    .show_separator_line(false)
                    .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 10, right: 10, top: 6, bottom: 0 }))
                    .show(ui, |ui| {
                        let r = ui.available_rect_before_wrap();
                        ui.painter().rect_filled(r, 6.0, pal.pane);
                        ui.painter().rect_stroke(
                            r,
                            6.0,
                            egui::Stroke::new(1.0, if focused { pal.accent } else { pal.pane_border }),
                            egui::StrokeKind::Inside,
                        );
                        self.term_rect = r;
                        if let Some(t) = &mut self.term {
                            t.ui(ui, &pal, focused, 13.0);
                        }
                    });
            } else {
                self.term_rect = egui::Rect::NOTHING;
            }
        }

        let mut activate: Option<usize> = None;
        let mut outs_all: Vec<(usize, PaneOut)> = Vec::new();
        let mut ed_out = crate::editor::Out::None;
        {
            let panes = &mut self.panes;
            let drives = &self.drives;
            let bookmarks = &self.bookmarks;
            let home = self.home.clone();
            let active = self.active;
            let sh = self.show_hidden;
            let diff = &mut self.diff;
            let editor = &mut self.editor;
            let blocked = !matches!(self.dialog, Dialog::None) || self.running.is_some();
            let ed_out = &mut ed_out;
            // kod providnosti pozadina se crta samo između panela, da se slojevi ne sabiraju
            let central_fill = if self.transparent_window && diff.is_none() && editor.is_none() { egui::Color32::TRANSPARENT } else { pal.bg };
            let central = CentralPanel::default()
                .frame(Frame::new().fill(central_fill).inner_margin(Margin { left: 10, right: 10, top: 8, bottom: if diff.is_some() || editor.is_some() { 10 } else { 2 } }))
                .show(ui, |ui| {
                    if let Some(d) = diff {
                        if d.ui(ui, &pal) {
                            *diff = None;
                        }
                        return;
                    }
                    if let Some(e) = editor {
                        *ed_out = e.ui(ui, &pal, blocked);
                        return;
                    }
                    ui.columns(2, |cols| {
                        for (k, col) in cols.iter_mut().enumerate() {
                            let outs = panes[k].ui(col, if k == 0 { "left" } else { "right" }, k == active, &pal, drives, bookmarks, &home, sh);
                            outs_all.extend(outs.into_iter().map(|o| (k, o)));
                        }
                    });
                });
            if central_fill == egui::Color32::TRANSPARENT {
                // pozadina samo oko i između panela
                let r = central.response.rect;
                let (a, b) = (panes[0].frame_rect, panes[1].frame_rect);
                if a.is_positive() && b.is_positive() {
                    let p = self.ctx.layer_painter(egui::LayerId::background());
                    let (top, bot) = (a.top().min(b.top()), a.bottom().max(b.bottom()));
                    for s in [
                        Rect::from_min_max(r.min, egui::pos2(r.right(), top)),
                        Rect::from_min_max(egui::pos2(r.left(), bot), r.max),
                        Rect::from_min_max(egui::pos2(r.left(), top), egui::pos2(a.left(), bot)),
                        Rect::from_min_max(egui::pos2(a.right(), top), egui::pos2(b.left(), bot)),
                        Rect::from_min_max(egui::pos2(b.right(), top), egui::pos2(r.right(), bot)),
                    ] {
                        if s.is_positive() {
                            p.rect_filled(s, 0.0, pal.bg);
                        }
                    }
                }
            }
        }
        match ed_out {
            crate::editor::Out::None => {}
            crate::editor::Out::Close => {
                self.editor = None;
                self.reload_all();
            }
            crate::editor::Out::Save => self.save_editor(),
        }
        for (k, o) in outs_all {
            match o {
                PaneOut::Activate => activate = Some(k),
                PaneOut::Cmd(c) => {
                    activate = Some(k);
                    self.active = k;
                    cmds.push(c);
                }
                PaneOut::Rename(from, name) => {
                    let n = name.trim().to_string();
                    let old = from.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                    if !n.is_empty() && !n.contains('/') && n != old {
                        if let Some(parent) = from.parent() {
                            let dest = parent.join(&n);
                            self.submit(Job::new(JobKind::Rename, vec![from.clone()], dest, Policy::Skip));
                        }
                    }
                }
                PaneOut::AddBookmark(p) => {
                    if !self.bookmarks.contains(&p) {
                        self.bookmarks.push(p);
                    }
                }
                PaneOut::SendToOther => self.send_to_other(k),
                PaneOut::DragStart => {
                    let p = &self.panes[k];
                    let ents = p.target_entries();
                    let first = ents.first().map(|e| e.name.clone()).unwrap_or_default();
                    let count = ents.len();
                    let src = if let Some((file, items, base, total)) = p.archive_targets() {
                        Some(ClipSrc::Archive { file, items, base, total })
                    } else {
                        let t = p.targets();
                        (!t.is_empty()).then_some(ClipSrc::Files(t))
                    };
                    if let Some(src) = src {
                        self.drag = Some(Drag { from: k, src, count, first, shift: false });
                    }
                }
                PaneOut::Back => self.panes[k].go_back(self.show_hidden),
                PaneOut::Forward => self.panes[k].go_forward(self.show_hidden),
                PaneOut::RemoveBookmark(i) => {
                    if i < self.bookmarks.len() {
                        self.bookmarks.remove(i);
                    }
                }
            }
        }
        if let Some(k) = activate {
            self.active = k;
        }
        for c in cmds {
            self.exec(c);
        }

        self.handle_drag(&pal);
        self.handle_external_drop(&pal);
        self.dialogs();
        self.search_ui();
        self.save_state();

        // tanka ivica prozora (nema sistemske)
        let r = self.ctx.content_rect();
        self.ctx
            .layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("winborder")))
            .rect_stroke(r, 0.0, Stroke::new(1.0, pal.pane_border), egui::StrokeKind::Inside);
        self.ctx.request_repaint_after(Duration::from_millis(1000));
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.transparent_window {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            visuals.panel_fill.to_normalized_gamma_f32()
        }
    }

    fn on_exit(&mut self) {
        util::cleanup_temp();
    }
}
