use crate::archive::{self, ArcEntry};
use crate::i18n::t;
use crate::drives::{drive_of, Drive};
use crate::theme::Palette;
use crate::util::{format_time, human_size, name_matches_any};
use eframe::egui::{
    self, text_selection::CCursorRange, Align, Align2, Button, Frame, Id, Key, Layout, Margin,
    Modifiers, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

pub const ROW_H: f32 = 24.0;
const LONG_PRESS_MS: u128 = 450;
const CLICK_RENAME_MS: u128 = 550;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Copy,
    Move,
    Rename,
    Delete,
    DeletePermanent,
    Mkdir,
    Terminal,
    ExternalTerminal,
    View,
    Edit,
    Open,
    OpenExternal,
    CopyPath,
    ClipCopy,
    ClipCut,
    ClipPaste,
    Pack,
    Unpack,
    Compare,
    CompareDirs,
    Search,
}

pub enum PaneOut {
    Activate,
    Cmd(Cmd),
    Rename(PathBuf, String),
    AddBookmark(PathBuf),
    RemoveBookmark(usize),
    /// Otvori trenutnu lokaciju i u drugom panelu.
    SendToOther,
    Back,
    Forward,
    /// Počelo je prevlačenje (stavke su označene / pod kursorom).
    DragStart,
}

#[derive(Clone)]
pub enum Loc {
    Fs,
    Archive { file: PathBuf, inner: String, list: Arc<Vec<ArcEntry>> },
    Results { title: String, items: Arc<Vec<PathBuf>>, root: PathBuf },
}

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
    pub exec: bool,
    pub parent_link: bool,
    /// Putanja unutar arhive (samo u arhivi).
    pub arc: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortKey {
    Name,
    Ext,
    Size,
    Date,
}

pub enum Activation {
    None,
    OpenFile(PathBuf),
    ArchiveFile { archive: PathBuf, inner: String, size: u64 },
}

#[derive(Clone)]
struct HistEntry {
    path: PathBuf,
    loc: Loc,
    cursor: Option<String>,
}

struct Inline {
    path: PathBuf,
    text: String,
    init: u8,
    mode: u8,
}

struct RDrag {
    start: Option<usize>,
    last: Option<usize>,
    t0: Instant,
    pos: Pos2,
    moved: bool,
    value: bool,
    menu: bool,
}

pub struct Pane {
    #[cfg(test)]
    test_drive_rect: egui::Rect,
    #[cfg(test)]
    test_root_rect: egui::Rect,
    pub path: PathBuf,
    pub loc: Loc,
    all: Vec<Entry>,
    pub entries: Vec<Entry>,
    pub cursor: usize,
    pub selected: HashSet<PathBuf>,
    anchor: usize,
    sort: SortKey,
    asc: bool,
    pub error: Option<String>,
    dir_mtime: Option<SystemTime>,
    last_check: Instant,
    pub editing_path: bool,
    path_text: String,
    focus_path: u8,
    copied_at: Option<Instant>,
    /// Uvećanje redova u listi (Ctrl + točkić).
    pub zoom: f32,
    /// Gde je lista bila u poslednjem frejmu (za Ctrl + točkić).
    pub list_rect: Rect,
    /// Okvir panela u poslednjem frejmu (za crtanje providne pozadine).
    pub frame_rect: Rect,
    /// Istorija lokacija (nazad / napred).
    back: Vec<HistEntry>,
    forward: Vec<HistEntry>,
    restoring: bool,
    scroll_offset: f32,
    view_h: f32,
    reveal: bool,
    pub filter: Option<String>,
    filter_focus: bool,
    rename: Option<Inline>,
    click_rename: Option<(usize, Instant)>,
    rdrag: Option<RDrag>,
    menu: Option<(Option<usize>, Pos2)>,
    pub bm_open: bool,
    bm_anchor: Pos2,
    loading: Option<(PathBuf, Receiver<Result<Vec<ArcEntry>, String>>)>,
}

impl Pane {
    pub fn new(path: PathBuf, show_hidden: bool) -> Self {
        let mut p = Pane {
            #[cfg(test)]
            test_drive_rect: egui::Rect::NOTHING,
            #[cfg(test)]
            test_root_rect: egui::Rect::NOTHING,
            path,
            loc: Loc::Fs,
            all: Vec::new(),
            entries: Vec::new(),
            cursor: 0,
            selected: HashSet::new(),
            anchor: 0,
            sort: SortKey::Name,
            asc: true,
            error: None,
            dir_mtime: None,
            last_check: Instant::now(),
            editing_path: false,
            path_text: String::new(),
            focus_path: 0,
            copied_at: None,
            zoom: 1.0,
            list_rect: Rect::NOTHING,
            frame_rect: Rect::NOTHING,
            back: Vec::new(),
            forward: Vec::new(),
            restoring: false,
            scroll_offset: 0.0,
            view_h: 400.0,
            reveal: true,
            filter: None,
            filter_focus: false,
            rename: None,
            click_rename: None,
            rdrag: None,
            menu: None,
            bm_open: false,
            bm_anchor: Pos2::ZERO,
            loading: None,
        };
        if !p.path.is_dir() {
            p.path = crate::util::home();
        }
        p.load(show_hidden, None);
        p
    }

    pub fn is_fs(&self) -> bool {
        matches!(self.loc, Loc::Fs)
    }
    pub fn is_archive(&self) -> bool {
        matches!(self.loc, Loc::Archive { .. })
    }
    pub fn is_results(&self) -> bool {
        matches!(self.loc, Loc::Results { .. })
    }
    pub fn is_busy(&self) -> bool {
        self.rename.is_some() || self.loading.is_some() || self.menu.is_some()
    }

    fn parent_entry(path: PathBuf) -> Entry {
        Entry {
            name: "..".into(),
            path,
            is_dir: true,
            is_link: false,
            size: 0,
            modified: None,
            hidden: false,
            exec: false,
            parent_link: true,
            arc: None,
        }
    }

    fn fs_entry(path: PathBuf, name: String) -> Entry {
        let lmd = fs::symlink_metadata(&path).ok();
        let is_link = lmd.as_ref().map(|m| m.file_type().is_symlink()).unwrap_or(false);
        let md = fs::metadata(&path).ok().or(lmd);
        let (is_dir, size, modified, exec) = md
            .as_ref()
            .map(|m| (m.is_dir(), m.len(), m.modified().ok(), crate::platform::is_exec(m, &path)))
            .unwrap_or((false, 0, None, false));
        let fname = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let hidden = crate::platform::is_hidden(&fname, md.as_ref());
        Entry { name, path, is_dir, is_link, size, modified, hidden, exec, parent_link: false, arc: None }
    }

    pub fn load(&mut self, show_hidden: bool, keep: Option<String>) {
        let keep_name = keep.or_else(|| self.entries.get(self.cursor).map(|e| e.name.clone()));
        self.all.clear();
        self.error = None;
        match &self.loc {
            Loc::Fs => {
                if let Some(parent) = self.path.parent() {
                    self.all.push(Self::parent_entry(parent.to_path_buf()));
                }
                match fs::read_dir(&self.path) {
                    Ok(rd) => {
                        for de in rd.flatten() {
                            let name = de.file_name().to_string_lossy().into_owned();
                            let e = Self::fs_entry(de.path(), name);
                            if e.hidden && !show_hidden {
                                continue;
                            }
                            self.all.push(e);
                        }
                    }
                    Err(e) => {
                        self.error = Some(if e.kind() == std::io::ErrorKind::PermissionDenied {
                            t("Nemate dozvolu da vidite sadržaj ovog foldera.").into()
                        } else {
                            tr!("Ne mogu da otvorim folder: {}", e)
                        });
                    }
                }
                self.dir_mtime = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
            }
            Loc::Archive { file, inner, list } => {
                self.all.push(Self::parent_entry(file.clone()));
                let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };
                let mut seen: std::collections::HashMap<String, usize> = Default::default();
                for e in list.iter() {
                    let Some(rest) = e.path.strip_prefix(&prefix) else { continue };
                    if rest.is_empty() {
                        continue;
                    }
                    let (first, deeper) = match rest.split_once('/') {
                        Some((f, _)) => (f, true),
                        None => (rest, false),
                    };
                    if first.starts_with('.') && !show_hidden {
                        continue;
                    }
                    let full = format!("{prefix}{first}");
                    let is_dir = deeper || e.is_dir;
                    if let Some(&i) = seen.get(first) {
                        if !deeper {
                            // pravi zapis foldera ima datum
                            let x = &mut self.all[i];
                            x.modified = e.mtime.or(x.modified);
                        }
                        continue;
                    }
                    seen.insert(first.to_string(), self.all.len());
                    self.all.push(Entry {
                        name: first.to_string(),
                        path: file.join(&full),
                        is_dir,
                        is_link: false,
                        size: if is_dir { 0 } else { e.size },
                        modified: if deeper { None } else { e.mtime },
                        hidden: first.starts_with('.'),
                        exec: false,
                        parent_link: false,
                        arc: Some(full),
                    });
                }
            }
            Loc::Results { items, root, .. } => {
                self.all.push(Self::parent_entry(root.clone()));
                for p in items.iter() {
                    let name = p.strip_prefix(root).unwrap_or(p).display().to_string();
                    if p.exists() || p.is_symlink() {
                        self.all.push(Self::fs_entry(p.clone(), name));
                    }
                }
            }
        }
        self.sort_all();
        self.apply_filter(keep_name);
    }

    fn apply_filter(&mut self, keep: Option<String>) {
        let keep = keep.or_else(|| self.entries.get(self.cursor).map(|e| e.name.clone()));
        let old = self.cursor;
        let f = self.filter.clone().unwrap_or_default();
        self.entries = self
            .all
            .iter()
            .filter(|e| e.parent_link || f.is_empty() || name_matches_any(&e.name, &f))
            .cloned()
            .collect();
        let entries = &self.entries;
        self.selected.retain(|p| entries.iter().any(|e| &e.path == p));
        self.cursor = keep
            .and_then(|n| self.entries.iter().position(|e| e.name == n))
            .unwrap_or(old)
            .min(self.entries.len().saturating_sub(1));
        self.reveal = true;
    }

    fn sort_all(&mut self) {
        let (key, asc) = (self.sort, self.asc);
        self.all.sort_by(|a, b| {
            use std::cmp::Ordering;
            if a.parent_link != b.parent_link {
                return if a.parent_link { Ordering::Less } else { Ordering::Greater };
            }
            if a.is_dir != b.is_dir {
                return if a.is_dir { Ordering::Less } else { Ordering::Greater };
            }
            let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
            let o = match key {
                SortKey::Name => by_name(),
                SortKey::Ext => split_ext(a).1.to_lowercase().cmp(&split_ext(b).1.to_lowercase()).then_with(by_name),
                SortKey::Size if !a.is_dir => a.size.cmp(&b.size).then_with(by_name),
                SortKey::Size => by_name(),
                SortKey::Date => a.modified.cmp(&b.modified).then_with(by_name),
            };
            if asc { o } else { o.reverse() }
        });
    }

    fn loc_key(path: &Path, loc: &Loc) -> String {
        match loc {
            Loc::Fs => path.display().to_string(),
            Loc::Archive { file, inner, .. } => format!("{}::{inner}", file.display()),
            Loc::Results { title, .. } => format!("results::{title}"),
        }
    }

    /// Zapamti trenutnu lokaciju pre prelaska na novu.
    fn push_history(&mut self) {
        if self.restoring || self.entries.is_empty() {
            return;
        }
        let e = HistEntry {
            path: self.path.clone(),
            loc: self.loc.clone(),
            cursor: self.entries.get(self.cursor).map(|e| e.name.clone()),
        };
        let key = Self::loc_key(&e.path, &e.loc);
        if self.back.last().is_some_and(|l| Self::loc_key(&l.path, &l.loc) == key) {
            return;
        }
        self.back.push(e);
        if self.back.len() > 200 {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    fn current_entry(&self) -> HistEntry {
        HistEntry { path: self.path.clone(), loc: self.loc.clone(), cursor: self.entries.get(self.cursor).map(|e| e.name.clone()) }
    }

    fn restore(&mut self, e: HistEntry, show_hidden: bool) {
        self.restoring = true;
        match e.loc {
            Loc::Fs => self.navigate(e.path, show_hidden, e.cursor),
            loc => {
                self.loading = None;
                self.path = e.path;
                self.loc = loc;
                self.reset_view();
                self.load(show_hidden, e.cursor.or(Some("..".into())));
            }
        }
        self.restoring = false;
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn go_back(&mut self, show_hidden: bool) {
        if let Some(e) = self.back.pop() {
            let cur = self.current_entry();
            self.forward.push(cur);
            self.restore(e, show_hidden);
        }
    }

    pub fn go_forward(&mut self, show_hidden: bool) {
        if let Some(e) = self.forward.pop() {
            let cur = self.current_entry();
            self.back.push(cur);
            self.restore(e, show_hidden);
        }
    }

    fn reset_view(&mut self) {
        self.selected.clear();
        self.entries.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.scroll_offset = 0.0;
        self.reveal = true;
        self.rename = None;
        self.click_rename = None;
        self.filter = None;
    }

    pub fn navigate(&mut self, path: PathBuf, show_hidden: bool, keep: Option<String>) {
        if !path.is_dir() {
            self.error = Some(tr!("Folder ne postoji: {}", path.display()));
            return;
        }
        self.push_history();
        self.loc = Loc::Fs;
        self.loading = None;
        self.path = path;
        self.reset_view();
        self.load(show_hidden, keep.or(Some("..".into())));
    }

    pub fn open_archive(&mut self, file: PathBuf, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let f = file.clone();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(archive::list(&f));
            c.request_repaint();
        });
        self.loading = Some((file, rx));
    }

    fn poll_loading(&mut self, show_hidden: bool) {
        let Some((file, rx)) = &self.loading else { return };
        let Ok(res) = rx.try_recv() else { return };
        let file = file.clone();
        self.loading = None;
        match res {
            Ok(list) => {
                self.push_history();
                self.path = file.parent().map(Path::to_path_buf).unwrap_or_default();
                self.loc = Loc::Archive { file, inner: String::new(), list: Arc::new(list) };
                self.reset_view();
                self.load(show_hidden, Some("..".into()));
            }
            Err(e) => self.error = Some(tr!("Ne mogu da otvorim arhivu: {}", e)),
        }
    }

    pub fn show_results(&mut self, title: String, items: Vec<PathBuf>, root: PathBuf, show_hidden: bool) {
        self.push_history();
        self.loading = None;
        self.path = root.clone();
        self.loc = Loc::Results { title, items: Arc::new(items), root };
        self.reset_view();
        self.load(show_hidden, Some("..".into()));
    }

    fn set_inner(&mut self, new_inner: String, keep: Option<String>, show_hidden: bool) {
        self.push_history();
        if let Loc::Archive { inner, .. } = &mut self.loc {
            *inner = new_inner;
        }
        self.reset_view();
        self.load(show_hidden, keep.or(Some("..".into())));
    }

    pub fn go_up(&mut self, show_hidden: bool) {
        match &self.loc {
            Loc::Fs => {
                if let Some(parent) = self.path.parent().map(Path::to_path_buf) {
                    let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned());
                    self.navigate(parent, show_hidden, name);
                }
            }
            Loc::Archive { file, inner, .. } => {
                if inner.is_empty() {
                    let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
                    let dir = self.path.clone();
                    self.navigate(dir, show_hidden, name);
                } else {
                    let (parent, last) = match inner.rsplit_once('/') {
                        Some((p, l)) => (p.to_string(), l.to_string()),
                        None => (String::new(), inner.clone()),
                    };
                    self.set_inner(parent, Some(last), show_hidden);
                }
            }
            Loc::Results { root, .. } => {
                let r = root.clone();
                self.navigate(r, show_hidden, None);
            }
        }
    }

    pub fn activate_cursor(&mut self, show_hidden: bool, ctx: &egui::Context) -> Activation {
        let Some(e) = self.entries.get(self.cursor).cloned() else { return Activation::None };
        if e.parent_link {
            self.go_up(show_hidden);
            return Activation::None;
        }
        match &self.loc {
            Loc::Archive { file, .. } => {
                if e.is_dir {
                    self.set_inner(e.arc.clone().unwrap_or_default(), None, show_hidden);
                    Activation::None
                } else {
                    Activation::ArchiveFile { archive: file.clone(), inner: e.arc.unwrap_or_default(), size: e.size }
                }
            }
            _ => {
                if e.is_dir {
                    self.navigate(e.path, show_hidden, None);
                    Activation::None
                } else if archive::is_browsable(&e.path) {
                    self.open_archive(e.path, ctx);
                    Activation::None
                } else {
                    Activation::OpenFile(e.path)
                }
            }
        }
    }

    pub fn check_changed(&mut self, show_hidden: bool) {
        self.poll_loading(show_hidden);
        if !self.is_fs() || self.rename.is_some() || self.last_check.elapsed().as_millis() < 1000 {
            return;
        }
        self.last_check = Instant::now();
        if !self.path.is_dir() {
            let mut p = self.path.clone();
            while !p.is_dir() {
                if !p.pop() {
                    p = PathBuf::from("/");
                    break;
                }
            }
            self.navigate(p, show_hidden, None);
            return;
        }
        let m = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if m != self.dir_mtime {
            self.load(show_hidden, None);
        }
    }

    /// Fajlovi na disku na koje se odnosi operacija (označeni, ili onaj pod kursorom).
    pub fn targets(&self) -> Vec<PathBuf> {
        if self.is_archive() {
            return vec![];
        }
        self.target_entries().into_iter().map(|e| e.path.clone()).collect()
    }

    pub fn target_entries(&self) -> Vec<&Entry> {
        if !self.selected.is_empty() {
            self.entries.iter().filter(|e| self.selected.contains(&e.path)).collect()
        } else {
            self.entries.get(self.cursor).filter(|e| !e.parent_link).into_iter().collect()
        }
    }

    /// Za arhivu: (fajl arhive, izabrane unutrašnje putanje, trenutni folder u arhivi, ukupna veličina)
    pub fn archive_targets(&self) -> Option<(PathBuf, Vec<String>, String, u64)> {
        let Loc::Archive { file, inner, list } = &self.loc else { return None };
        let items: Vec<String> = self.target_entries().iter().filter_map(|e| e.arc.clone()).collect();
        if items.is_empty() {
            return None;
        }
        let total = list
            .iter()
            .filter(|e| !e.is_dir && items.iter().any(|i| e.path == *i || e.path.starts_with(&format!("{i}/"))))
            .map(|e| e.size)
            .sum();
        Some((file.clone(), items, inner.clone(), total))
    }

    pub fn cursor_entry(&self) -> Option<&Entry> {
        self.entries.get(self.cursor).filter(|e| !e.parent_link)
    }

    pub fn move_cursor(&mut self, delta: isize, extend: bool) {
        if self.entries.is_empty() {
            return;
        }
        if extend {
            self.toggle(self.cursor);
        }
        let n = self.entries.len() as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, n - 1) as usize;
        self.anchor = self.cursor;
        self.reveal = true;
        self.click_rename = None;
    }

    pub fn set_cursor(&mut self, i: usize) {
        if !self.entries.is_empty() {
            self.cursor = i.min(self.entries.len() - 1);
            self.reveal = true;
        }
    }

    /// Red liste ispod tačke ekrana (za prevlačenje).
    pub fn row_at(&self, pos: Pos2) -> Option<usize> {
        if !self.list_rect.contains(pos) {
            return None;
        }
        let i = ((pos.y - self.list_rect.top() + self.scroll_offset) / self.row_h()).floor();
        (i >= 0.0 && (i as usize) < self.entries.len()).then_some(i as usize)
    }

    pub fn row_rect(&self, i: usize) -> Rect {
        let h = self.row_h();
        let top = self.list_rect.top() + i as f32 * h - self.scroll_offset;
        Rect::from_min_size(egui::pos2(self.list_rect.left(), top), egui::vec2(self.list_rect.width(), h)).intersect(self.list_rect)
    }

    pub fn row_h(&self) -> f32 {
        (ROW_H * self.zoom).round()
    }

    pub fn page(&self) -> isize {
        ((self.view_h / self.row_h()) as isize - 1).max(1)
    }

    /// Lokacija za drugi panel (arhiva se otvara isto, rezultati pretrage kao folder).
    pub fn location_clone(&self) -> (PathBuf, Option<Loc>) {
        match &self.loc {
            Loc::Archive { file, inner, list } => (
                self.path.clone(),
                Some(Loc::Archive { file: file.clone(), inner: inner.clone(), list: list.clone() }),
            ),
            _ => (self.path.clone(), None),
        }
    }

    pub fn set_location(&mut self, path: PathBuf, loc: Option<Loc>, show_hidden: bool) {
        match loc {
            Some(l) => {
                self.push_history();
                self.loading = None;
                self.path = path;
                self.loc = l;
                self.reset_view();
                self.load(show_hidden, Some("..".into()));
            }
            None => self.navigate(path, show_hidden, None),
        }
    }

    fn toggle(&mut self, i: usize) {
        if let Some(e) = self.entries.get(i) {
            if e.parent_link {
                return;
            }
            if !self.selected.remove(&e.path) {
                self.selected.insert(e.path.clone());
            }
        }
    }

    fn set_sel(&mut self, i: usize, v: bool) {
        if let Some(e) = self.entries.get(i) {
            if e.parent_link {
                return;
            }
            if v {
                self.selected.insert(e.path.clone());
            } else {
                self.selected.remove(&e.path);
            }
        }
    }

    pub fn toggle_cursor_and_advance(&mut self) {
        self.toggle(self.cursor);
        self.move_cursor(1, false);
    }

    pub fn select_all(&mut self) {
        let all: HashSet<PathBuf> =
            self.entries.iter().filter(|e| !e.parent_link).map(|e| e.path.clone()).collect();
        if all.len() == self.selected.len() {
            self.selected.clear();
        } else {
            self.selected = all;
        }
    }

    /// Označi stavke po imenu (koristi se za poređenje foldera).
    pub fn select_names(&mut self, names: &HashSet<String>) {
        self.selected = self
            .entries
            .iter()
            .filter(|e| !e.parent_link && names.contains(&e.name))
            .map(|e| e.path.clone())
            .collect();
    }

    pub fn start_path_edit(&mut self) {
        self.editing_path = true;
        self.focus_path = 3;
        self.path_text = self.location_text();
    }

    /// Puna putanja trenutne lokacije kao tekst (u arhivi: arhiva/unutrašnja/putanja).
    pub fn location_text(&self) -> String {
        match &self.loc {
            Loc::Archive { file, inner, .. } if !inner.is_empty() => file.join(inner).display().to_string(),
            Loc::Archive { file, .. } => file.display().to_string(),
            _ => self.path.display().to_string(),
        }
    }

    pub fn open_filter(&mut self, initial: &str) {
        let f = self.filter.get_or_insert_with(String::new);
        f.push_str(initial);
        self.filter_focus = true;
        self.apply_filter(None);
    }

    pub fn clear_filter(&mut self) -> bool {
        if self.filter.take().is_some() {
            self.apply_filter(None);
            true
        } else {
            false
        }
    }

    pub fn start_rename(&mut self) {
        if self.is_archive() {
            return;
        }
        if let Some(e) = self.cursor_entry() {
            let name = e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.rename = Some(Inline { path: e.path.clone(), text: name, init: 3, mode: 0 });
            self.reveal = true;
        }
    }

    // ------------------------------------------------------------------ UI

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        id: &str,
        active: bool,
        pal: &Palette,
        drives: &[Drive],
        bookmarks: &[PathBuf],
        home: &Path,
        show_hidden: bool,
    ) -> Vec<PaneOut> {
        let mut out = Vec::new();
        let mut nav: Option<PathBuf> = None;
        let mut nav_inner: Option<String> = None;
        let ctx = ui.ctx().clone();

        // kašnjenje za preimenovanje klikom
        if let Some((i, t)) = self.click_rename {
            if t.elapsed().as_millis() >= CLICK_RENAME_MS {
                self.click_rename = None;
                if i == self.cursor {
                    self.start_rename();
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
        }

        let frame = Frame::new()
            .fill(pal.pane)
            .corner_radius(10)
            .inner_margin(Margin::same(8))
            .stroke(Stroke::new(if active { 1.5 } else { 1.0 }, if active { pal.accent } else { pal.pane_border }));

        let resp = frame.show(ui, |ui| {
            ui.set_min_size(ui.available_size());

            // ---------- diskovi + bookmarkovi
            let cur_drive = drive_of(drives, &self.path);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let at_home = self.path == home && self.is_fs();
                if drive_button(ui, t("⌂  Početna"), at_home, pal).on_hover_text(home.display().to_string()).clicked() {
                    nav = Some(home.to_path_buf());
                }
                for (i, d) in drives.iter().enumerate() {
                    let on = !at_home && Some(i) == cur_drive;
                    let tip = tr!("{}\nSlobodno {} od {}", d.mount.display(), human_size(d.free), human_size(d.total));
                    let r = disk_button(ui, d, on, pal).on_hover_text(tip);
                    #[cfg(test)]
                    if Some(i) == cur_drive {
                        self.test_drive_rect = r.rect;
                    }
                    if r.clicked() {
                        nav = Some(d.mount.clone());
                    }
                }
                let r = drive_button(ui, "★", self.bm_open, pal).on_hover_text(t("Omiljeni folderi (Ctrl+D)"));
                if r.clicked() {
                    self.bm_open = !self.bm_open;
                }
                self.bm_anchor = r.rect.left_bottom() + egui::vec2(0.0, 4.0);
            });
            ui.add_space(4.0);

            // ---------- putanja
            ui.horizontal(|ui| {
                if self.editing_path {
                    let pid = Id::unique(("path", id));
                    if self.focus_path > 0 {
                        // ceo tekst izabran, spreman za Ctrl+C ili kucanje nove putanje
                        let mut st = TextEdit::load_state(ui.ctx(), pid).unwrap_or_default();
                        let n = self.path_text.chars().count();
                        st.cursor.set_char_range(Some(CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(n),
                        )));
                        st.store(ui.ctx(), pid);
                    }
                    let r = ui.add(TextEdit::singleline(&mut self.path_text).id(pid).desired_width(f32::INFINITY));
                    if self.focus_path > 0 {
                        r.request_focus();
                        self.focus_path -= 1;
                        ui.ctx().request_repaint();
                    } else if r.lost_focus() {
                        if ui.input(|i| i.key_pressed(Key::Enter)) && self.path_text.trim() != self.location_text() {
                            nav = Some(crate::util::expand(&self.path_text));
                        }
                        self.editing_path = false;
                    }
                    return;
                }
                ui.spacing_mut().item_spacing.x = 0.0;
                let (cb, cf) = (self.can_back(), self.can_forward());
                if ui
                    .add_enabled(cb, Button::new(RichText::new("←").color(if cb { pal.text } else { pal.weak })).frame(false))
                    .on_hover_text(t("Nazad (Alt+←)"))
                    .clicked()
                {
                    out.push(PaneOut::Activate);
                    out.push(PaneOut::Back);
                }
                ui.add_space(6.0);
                if ui
                    .add_enabled(cf, Button::new(RichText::new("→").color(if cf { pal.text } else { pal.weak })).frame(false))
                    .on_hover_text(t("Napred (Alt+→)"))
                    .clicked()
                {
                    out.push(PaneOut::Activate);
                    out.push(PaneOut::Forward);
                }
                ui.add_space(8.0);
                let crumb = |ui: &mut Ui, label: String, last: bool, color: egui::Color32| -> bool {
                    let txt = RichText::new(label).color(if last { pal.text } else { color });
                    let txt = if last { txt.strong() } else { txt };
                    ui.add(Button::new(txt).frame(false)).clicked()
                };
                match &self.loc {
                    Loc::Results { title, .. } => {
                        ui.label(RichText::new("🔎 ").color(pal.accent));
                        ui.label(RichText::new(title.as_str()).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(Button::new(RichText::new(t("✕ zatvori rezultate")).color(pal.weak)).frame(false)).clicked() {
                                nav = Some(self.path.clone());
                            }
                        });
                        return;
                    }
                    _ => {}
                }
                let fs_path = match &self.loc {
                    Loc::Archive { file, .. } => file.clone(),
                    _ => self.path.clone(),
                };
                // delovi putanje: (oznaka, puna putanja); radi i za "/" i za "C:\\"
                let crumbs = path_crumbs(&fs_path);
                let inner_parts: Vec<String> = match &self.loc {
                    Loc::Archive { inner, .. } if !inner.is_empty() => inner.split('/').map(String::from).collect(),
                    _ => vec![],
                };
                let total = crumbs.len() + inner_parts.len();
                let n_fs = crumbs.len();
                for (i, (label, full)) in crumbs.into_iter().enumerate() {
                    let last = i + 1 == total;
                    let is_arc = self.is_archive() && i + 1 == n_fs;
                    // prvi deo je koren diska ("/" ili "C:"): pravo dugme, veće za klik
                    let clicked = if i == 0 {
                        let r = ui
                            .add(
                                Button::new(RichText::new(label).color(if last { pal.text } else { pal.weak }).strong())
                                    .fill(pal.button)
                                    .corner_radius(5)
                                    .min_size(egui::vec2(24.0, 0.0)),
                            )
                            .on_hover_text(t("Koren diska"));
                        #[cfg(test)]
                        {
                            self.test_root_rect = r.rect;
                        }
                        r.clicked()
                    } else {
                        crumb(ui, label, last, if is_arc { pal.sel_text } else { pal.weak })
                    };
                    if clicked {
                        if last {
                            self.start_path_edit();
                        } else if is_arc {
                            nav_inner = Some(String::new());
                        } else {
                            nav = Some(full);
                        }
                    }
                    if !last {
                        ui.label(RichText::new(if i == 0 && !platform_win() { " " } else { " › " }).color(pal.weak));
                    }
                }
                let mut ia = String::new();
                for (k, part) in inner_parts.iter().enumerate() {
                    if !ia.is_empty() {
                        ia.push('/');
                    }
                    ia.push_str(part);
                    let last = n_fs + k + 1 == total;
                    if crumb(ui, part.clone(), last, pal.weak) {
                        if last {
                            self.start_path_edit();
                        } else {
                            nav_inner = Some(ia.clone());
                        }
                    }
                    if !last {
                        ui.label(RichText::new(" › ").color(pal.weak));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (arrow, tip) = if id == "left" {
                        ("⮞", t("Otvori ovu lokaciju i u desnom panelu (Ctrl+Shift+→)"))
                    } else {
                        ("⮜", t("Otvori ovu lokaciju i u levom panelu (Ctrl+Shift+←)"))
                    };
                    if ui.add(Button::new(RichText::new(arrow).color(pal.weak)).frame(false)).on_hover_text(tip).clicked() {
                        out.push(PaneOut::Activate);
                        out.push(PaneOut::SendToOther);
                    }
                    let copied = self.copied_at.is_some_and(|t0| t0.elapsed().as_millis() < 1500);
                    let (icon, col) = if copied { ("✔", pal.exec) } else { ("⧉", pal.weak) };
                    if ui
                        .add(Button::new(RichText::new(icon).color(col)).frame(false))
                        .on_hover_text(if copied { t("Kopirano") } else { t("Kopiraj putanju") })
                        .clicked()
                    {
                        ui.ctx().copy_text(self.location_text());
                        self.copied_at = Some(Instant::now());
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
                    }
                    if ui
                        .add(Button::new(RichText::new("✏").color(pal.weak)).frame(false))
                        .on_hover_text(t("Upiši putanju (Ctrl+L)"))
                        .clicked()
                    {
                        self.start_path_edit();
                    }
                    // prazan prostor desno od putanje: klik = izbor cele putanje
                    let rest = ui.available_size();
                    if rest.x > 4.0 {
                        let r = ui.allocate_response(egui::vec2(rest.x, 20.0), Sense::click());
                        if r.clicked() {
                            self.start_path_edit();
                        }
                        r.on_hover_cursor(egui::CursorIcon::Text);
                    }
                });
            });

            // ---------- filter
            if self.filter.is_some() {
                let mut close = false;
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Filter").small().color(pal.accent));
                    let fid = Id::unique(("filter", id));
                    let f = self.filter.as_mut().unwrap();
                    let r = ui.add(
                        TextEdit::singleline(f)
                            .id(fid)
                            .hint_text(t("deo imena, *.jpg ili *.jpg; *.png"))
                            .desired_width(ui.available_width() - 52.0),
                    );
                    if self.filter_focus {
                        r.request_focus();
                        if let Some(mut st) = TextEdit::load_state(ui.ctx(), fid) {
                            let n = f.chars().count();
                            st.cursor.set_char_range(Some(CCursorRange::one(egui::text::CCursor::new(n))));
                            st.store(ui.ctx(), fid);
                        }
                        self.filter_focus = false;
                    }
                    changed = r.changed();
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp)) {
                        r.surrender_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                    ui.add(Button::new(RichText::new("?").color(pal.weak)).frame(false)).on_hover_text(t(FILTER_HELP));
                    if ui.add(Button::new(RichText::new("✕").color(pal.weak)).frame(false)).on_hover_text(t("Ukloni filter (Esc)")).clicked() {
                        close = true;
                    }
                });
                if close {
                    self.clear_filter();
                } else if changed {
                    self.apply_filter(None);
                }
            }

            if let Some(err) = &self.error {
                ui.label(RichText::new(err).color(pal.danger));
            }
            if self.loading.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t("Otvaram arhivu…")).color(pal.weak));
                });
            }

            // ---------- zaglavlje kolona
            let w = ui.available_width();
            let z = self.zoom;
            let row_h = self.row_h();
            // kolone rastu sa uvećanjem, ali ime uvek dobija bar ~45% širine
            let (mut date_w, mut size_w, mut ext_w) = (140.0 * z, 90.0 * z, 64.0 * z);
            let fixed = date_w + size_w + ext_w;
            let cs = if fixed > w * 0.55 { w * 0.55 / fixed } else { 1.0 };
            date_w *= cs;
            size_w *= cs;
            ext_w *= cs;
            let zc = z * cs; // veličina teksta u kolonama
            let name_w = (w - date_w - size_w - ext_w).max(80.0);
            let (hrect, hresp) = ui.allocate_exact_size(egui::vec2(w, (22.0 * z).max(20.0)), Sense::click());
            {
                let painter = ui.painter();
                let arrow = |k: SortKey| if self.sort == k { if self.asc { " ▲" } else { " ▼" } } else { "" };
                let f = crate::theme::panel_font(12.5 * zc.sqrt().max(0.9));
                painter.text(hrect.left_center() + egui::vec2(30.0 * z, 0.0), Align2::LEFT_CENTER, tr!("Ime{}", arrow(SortKey::Name)), f.clone(), pal.weak);
                painter.text(egui::pos2(hrect.left() + name_w, hrect.center().y), Align2::LEFT_CENTER, tr!("Ekst{}", arrow(SortKey::Ext)), f.clone(), pal.weak);
                painter.text(egui::pos2(hrect.left() + name_w + ext_w + size_w - 8.0, hrect.center().y), Align2::RIGHT_CENTER, tr!("Veličina{}", arrow(SortKey::Size)), f.clone(), pal.weak);
                painter.text(egui::pos2(hrect.right() - 8.0, hrect.center().y), Align2::RIGHT_CENTER, tr!("Izmenjeno{}", arrow(SortKey::Date)), f, pal.weak);
                painter.hline(hrect.x_range(), hrect.bottom(), Stroke::new(1.0, pal.pane_border));
            }
            if hresp.clicked() {
                if let Some(pos) = hresp.interact_pointer_pos() {
                    let x = pos.x - hrect.left();
                    let k = if x < name_w {
                        SortKey::Name
                    } else if x < name_w + ext_w {
                        SortKey::Ext
                    } else if x < name_w + ext_w + size_w {
                        SortKey::Size
                    } else {
                        SortKey::Date
                    };
                    if self.sort == k {
                        self.asc = !self.asc;
                    } else {
                        self.sort = k;
                        self.asc = true;
                    }
                    self.sort_all();
                    self.apply_filter(None);
                    out.push(PaneOut::Activate);
                }
            }

            // ---------- lista
            let footer_h = 26.0;
            let list_h = (ui.available_height() - footer_h).max(row_h * 2.0);
            let mut sa = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).max_height(list_h);
            if self.reveal {
                let top = self.cursor as f32 * row_h;
                let mut off = self.scroll_offset;
                if top < off {
                    off = top;
                } else if top + row_h > off + self.view_h {
                    off = top + row_h - self.view_h;
                }
                sa = sa.vertical_scroll_offset(off.max(0.0));
                self.reveal = false;
            }

            let pointer = ui.input(|i| i.pointer.hover_pos());
            let mut hovered_row: Option<usize> = None;
            let mut clicked: Option<(usize, Modifiers, bool)> = None;
            let mut drag_start: Option<usize> = None;
            let mut rename = self.rename.take();
            let mut rename_done: Option<Option<(PathBuf, String)>> = None;
            let n = self.entries.len();
            let list_rect;
            let so = ui
                .scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    sa.show_rows(ui, row_h, n, |ui, range| {
                        for i in range {
                            let e = &self.entries[i];
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), Sense::click_and_drag());
                            if pointer.is_some_and(|p| rect.contains(p)) && ui.clip_rect().contains(pointer.unwrap()) {
                                hovered_row = Some(i);
                            }
                            let is_cur = i == self.cursor;
                            let is_sel = self.selected.contains(&e.path);
                            let painter = ui.painter();
                            let bg_rect = rect.shrink2(egui::vec2(0.0, 1.0));
                            if is_cur {
                                painter.rect_filled(bg_rect, 5.0, if active { pal.cursor } else { pal.cursor_inactive });
                            } else if is_sel {
                                painter.rect_filled(bg_rect, 5.0, pal.sel_bg);
                            } else if resp.hovered() {
                                painter.rect_filled(bg_rect, 5.0, pal.hover);
                            }
                            let mut col = if is_sel {
                                pal.sel_text
                            } else if e.is_dir {
                                pal.dir
                            } else if e.exec {
                                pal.exec
                            } else if e.arc.is_none() && archive::kind_of(&e.path).is_some() {
                                pal.archive
                            } else {
                                pal.text
                            };
                            if e.hidden && !is_sel {
                                col = col.gamma_multiply(0.6);
                            }
                            let name_rect = Rect::from_min_max(rect.min, egui::pos2(rect.left() + name_w - 6.0, rect.bottom()));
                            let np = painter.with_clip_rect(name_rect.intersect(painter.clip_rect()));
                            let c = rect.left_center() + egui::vec2(17.0 * z, 0.0);
                            if e.parent_link {
                            } else if e.is_dir {
                                let body = Rect::from_center_size(c + egui::vec2(0.0, z), egui::vec2(15.0, 10.0) * z);
                                let tab = Rect::from_min_size(body.left_top() - egui::vec2(0.0, 2.5 * z), egui::vec2(6.0, 3.5) * z);
                                np.rect_filled(tab, 1.5 * z, col.gamma_multiply(0.7));
                                np.rect_filled(body, 2.0 * z, col.gamma_multiply(0.7));
                            } else {
                                let body = Rect::from_center_size(c, egui::vec2(10.0, 13.0) * z);
                                np.rect_stroke(body, 2.0 * z, Stroke::new(1.2 * z.sqrt(), col.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                                if e.arc.is_none() && archive::kind_of(&e.path).is_some() {
                                    np.hline(body.x_range().shrink(2.5 * z), body.center().y, Stroke::new(2.0 * z, col.gamma_multiply(0.7)));
                                }
                            }

                            let editing = rename.as_ref().is_some_and(|r| r.path == e.path);
                            if editing {
                                let r = rename.as_mut().unwrap();
                                let tid = Id::unique(("rename", id));
                                let edit_rect = Rect::from_min_max(
                                    rect.left_top() + egui::vec2(26.0 * z, 1.0),
                                    egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0),
                                );
                                let f2 = ui.input(|i| i.key_pressed(Key::F2));
                                if f2 && r.init == 0 {
                                    r.mode = (r.mode + 1) % 3;
                                    r.init = 1;
                                }
                                if r.init > 0 {
                                    let mut st = TextEdit::load_state(ui.ctx(), tid).unwrap_or_default();
                                    let (a, b) = sel_range(&r.text, r.mode);
                                    st.cursor.set_char_range(Some(CCursorRange::two(
                                        egui::text::CCursor::new(a),
                                        egui::text::CCursor::new(b),
                                    )));
                                    st.store(ui.ctx(), tid);
                                }
                                let resp = ui.put(
                                    edit_rect,
                                    TextEdit::singleline(&mut r.text).id(tid).margin(Margin::symmetric(4, 2)).font(crate::theme::panel_font(14.0 * z)),
                                );
                                if r.init > 0 {
                                    // izbor se postavlja nekoliko frejmova, dok polje ne dobije fokus
                                    resp.request_focus();
                                    r.init -= 1;
                                    ui.ctx().request_repaint();
                                } else if resp.lost_focus() {
                                    let esc = ui.input(|i| i.key_pressed(Key::Escape));
                                    rename_done = Some(if esc { None } else { Some((r.path.clone(), r.text.clone())) });
                                }
                            } else {
                                let (base, ext) = split_ext(e);
                                let name = if e.is_link && !e.parent_link { format!("{base}  →") } else { base.to_string() };
                                np.text(rect.left_center() + egui::vec2(30.0 * z, 0.0), Align2::LEFT_CENTER, name, crate::theme::panel_font(14.0 * z), col);
                                if !ext.is_empty() {
                                    let er = Rect::from_min_max(
                                        egui::pos2(rect.left() + name_w, rect.top()),
                                        egui::pos2(rect.left() + name_w + ext_w - 6.0, rect.bottom()),
                                    );
                                    painter.with_clip_rect(er.intersect(painter.clip_rect())).text(
                                        egui::pos2(er.left(), rect.center().y),
                                        Align2::LEFT_CENTER,
                                        ext,
                                        crate::theme::panel_font(13.0 * zc),
                                        if is_sel { pal.sel_text } else { col.gamma_multiply(0.8) },
                                    );
                                }
                                if !e.is_dir {
                                    painter.text(
                                        egui::pos2(rect.left() + name_w + ext_w + size_w - 8.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        human_size(e.size),
                                        crate::theme::panel_font(13.0 * zc),
                                        if is_sel { pal.sel_text } else { pal.weak },
                                    );
                                }
                                if let Some(t) = e.modified {
                                    painter.text(egui::pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, format_time(t), crate::theme::panel_font(13.0 * zc), pal.weak);
                                }
                            }

                            if !editing && !e.parent_link && resp.drag_started_by(PointerButton::Primary) {
                                drag_start = Some(i);
                            }
                            if !editing {
                                if resp.double_clicked() {
                                    clicked = Some((i, Modifiers::NONE, true));
                                } else if resp.clicked() {
                                    clicked = Some((i, ui.input(|i| i.modifiers), false));
                                }
                            }
                        }
                    })
                })
                .inner;
            list_rect = so.inner_rect;
            self.scroll_offset = so.state.clamped_offset().y;
            self.list_rect = list_rect;
            self.view_h = so.inner_rect.height();
            self.rename = rename;
            if let Some(done) = rename_done {
                self.rename = None;
                if let Some((p, name)) = done {
                    out.push(PaneOut::Rename(p, name));
                }
            }

            // ---------- početak prevlačenja (levi taster)
            if let Some(i) = drag_start {
                if !self.selected.contains(&self.entries[i].path) {
                    self.selected.clear();
                    self.cursor = i;
                }
                self.click_rename = None;
                out.push(PaneOut::Activate);
                out.push(PaneOut::DragStart);
            }

            // ---------- levi klik
            if let Some((i, m, dbl)) = clicked {
                out.push(PaneOut::Activate);
                let was_cursor = i == self.cursor && active;
                if dbl {
                    self.click_rename = None;
                    self.cursor = i;
                    out.push(PaneOut::Cmd(Cmd::Open));
                } else if m.ctrl || m.command {
                    self.toggle(i);
                    self.cursor = i;
                    self.anchor = i;
                } else if m.shift {
                    let (a, b) = (self.anchor.min(i), self.anchor.max(i));
                    for k in a..=b {
                        self.set_sel(k, true);
                    }
                    self.cursor = i;
                } else {
                    self.cursor = i;
                    self.anchor = i;
                    if was_cursor && !self.entries[i].parent_link && !self.is_archive() {
                        self.click_rename = Some((i, Instant::now()));
                    }
                }
            }

            // ---------- desni klik: kratko = označi, prevlačenje = označi više, dugo = meni
            let (sec_pressed, sec_down, sec_released) = ui.input(|i| {
                (
                    i.pointer.button_pressed(PointerButton::Secondary),
                    i.pointer.button_down(PointerButton::Secondary),
                    i.pointer.button_released(PointerButton::Secondary),
                )
            });
            if sec_pressed && pointer.is_some_and(|p| list_rect.contains(p)) && self.menu.is_none() {
                out.push(PaneOut::Activate);
                self.click_rename = None;
                let value = hovered_row.map(|i| !self.selected.contains(&self.entries[i].path)).unwrap_or(true);
                self.rdrag = Some(RDrag {
                    start: hovered_row,
                    last: hovered_row,
                    t0: Instant::now(),
                    pos: pointer.unwrap(),
                    moved: false,
                    value,
                    menu: false,
                });
            }
            if let Some(mut rd) = self.rdrag.take() {
                if sec_down && !rd.menu {
                    if hovered_row.is_some() && hovered_row != rd.last {
                        if !rd.moved {
                            if let Some(s) = rd.start {
                                self.set_sel(s, rd.value);
                            }
                        }
                        rd.moved = true;
                        let (a, b) = match (rd.last, hovered_row) {
                            (Some(l), Some(h)) => (l.min(h), l.max(h)),
                            (_, Some(h)) => (h, h),
                            _ => (0, 0),
                        };
                        for k in a..=b {
                            self.set_sel(k, rd.value);
                        }
                        rd.last = hovered_row;
                        if let Some(h) = hovered_row {
                            self.cursor = h;
                        }
                    }
                    if !rd.moved && rd.t0.elapsed().as_millis() >= LONG_PRESS_MS {
                        rd.menu = true;
                        if let Some(s) = rd.start {
                            if !self.selected.contains(&self.entries[s].path) {
                                self.selected.clear();
                            }
                            self.cursor = s;
                        }
                        self.menu = Some((rd.start, rd.pos));
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(40));
                    self.rdrag = Some(rd);
                } else if sec_released || !sec_down {
                    if !rd.moved && !rd.menu {
                        if let Some(s) = rd.start {
                            self.set_sel(s, rd.value);
                            self.cursor = s;
                        }
                    }
                }
            }

            // ---------- podnožje
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let dirs = self.entries.iter().filter(|e| e.is_dir && !e.parent_link).count();
                let files = self.entries.iter().filter(|e| !e.is_dir).count();
                let mut s = tr!("{} foldera, {} fajlova", dirs, files);
                if self.filter.as_ref().is_some_and(|f| !f.is_empty()) {
                    s = tr!("{} (filtrirano od {})", s, self.all.len().saturating_sub(1));
                }
                if !self.selected.is_empty() {
                    let sz: u64 = self.entries.iter().filter(|e| self.selected.contains(&e.path) && !e.is_dir).map(|e| e.size).sum();
                    s = tr!("{}   ·   označeno {} ({})", s, self.selected.len(), human_size(sz));
                }
                ui.label(RichText::new(s).small().color(pal.weak));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.is_archive() {
                        ui.label(RichText::new(t("arhiva · samo za čitanje")).small().color(pal.sel_text));
                    } else if let Some(d) = cur_drive.and_then(|i| drives.get(i)).filter(|d| d.total > 0) {
                        ui.label(RichText::new(tr!("slobodno {} od {}", human_size(d.free), human_size(d.total)))
                            .size(12.5)
                            .color(if low_space(d) { pal.danger } else { pal.text }));
                    }
                });
            });
        });

        // ---------- kontekstni meni
        if let Some((row, pos)) = self.menu {
            let mut chosen: Option<Cmd> = None;
            let in_arc = self.is_archive();
            let item_kind = row.and_then(|r| self.entries.get(r)).map(|e| (e.parent_link, e.is_dir, e.arc.is_none() && archive::kind_of(&e.path).is_some()));
            let area = egui::Area::new(Id::unique(("ctxmenu", id))).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
                Frame::menu(ui.style()).fill(pal.popup).stroke(Stroke::new(1.0, pal.pane_border)).corner_radius(8).inner_margin(Margin::same(6)).show(ui, |ui| {
                    ui.set_min_width(250.0);
                    let mut item = |ui: &mut Ui, label: &str, key: &str, c: Cmd| {
                        if ui.add(Button::new(label).frame(false).shortcut_text(RichText::new(key).color(pal.weak)).min_size(egui::vec2(240.0, 24.0))).clicked() {
                            chosen = Some(c);
                        }
                    };
                    let on_item = matches!(item_kind, Some((false, _, _)));
                    if in_arc {
                        if on_item {
                            item(ui, t("Otvori"), "Enter", Cmd::Open);
                            item(ui, t("Raspakuj na drugi panel"), "F5", Cmd::Copy);
                            item(ui, t("Kopiraj"), "Ctrl+C", Cmd::ClipCopy);
                        }
                        item(ui, t("Uporedi sadržaj"), "Ctrl+K", Cmd::Compare);
                        return;
                    }
                    if on_item {
                        item(ui, t("Otvori"), "Enter", Cmd::Open);
                        item(ui, t("Otvori spoljnim programom"), "Shift+Enter", Cmd::OpenExternal);
                        ui.separator();
                        item(ui, t("Kopiraj"), "Ctrl+C", Cmd::ClipCopy);
                        item(ui, t("Iseci"), "Ctrl+X", Cmd::ClipCut);
                    }
                    item(ui, t("Nalepi"), "Ctrl+V", Cmd::ClipPaste);
                    if on_item {
                        ui.separator();
                        item(ui, t("Kopiraj u drugi panel"), "F5", Cmd::Copy);
                        item(ui, t("Premesti u drugi panel"), "F6", Cmd::Move);
                        item(ui, t("Preimenuj"), "F2", Cmd::Rename);
                        item(ui, t("Obriši (u otpad)"), "F8", Cmd::Delete);
                        item(ui, t("Obriši trajno"), "Shift+Del", Cmd::DeletePermanent);
                        ui.separator();
                        item(ui, t("Spakuj…"), "Alt+F5", Cmd::Pack);
                        if matches!(item_kind, Some((_, _, true))) {
                            item(ui, t("Raspakuj…"), "Alt+F9", Cmd::Unpack);
                        }
                        if !matches!(item_kind, Some((_, true, _))) {
                            item(ui, t("Uporedi sadržaj"), "Ctrl+K", Cmd::Compare);
                        }
                        if !matches!(item_kind, Some((_, true, _))) {
                            item(ui, t("Pregled"), "F3", Cmd::View);
                            item(ui, t("Izmeni"), "F4", Cmd::Edit);
                        }
                        item(ui, t("Kopiraj putanju"), "", Cmd::CopyPath);
                    }
                    ui.separator();
                    item(ui, t("Novi folder"), "F7", Cmd::Mkdir);
                    item(ui, t("Terminal"), "F9", Cmd::Terminal);
                    item(ui, t("Spoljni terminal ovde"), "Shift+F9", Cmd::ExternalTerminal);
                });
            });
            let r = area.response.rect;
            let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)));
            let esc = ctx.input(|i| i.key_pressed(Key::Escape));
            if let Some(c) = chosen {
                self.menu = None;
                out.push(PaneOut::Activate);
                out.push(PaneOut::Cmd(c));
            } else if outside || esc {
                self.menu = None;
            }
        }

        // ---------- bookmarkovi
        if self.bm_open {
            let mut close = false;
            let area = egui::Area::new(Id::unique(("bookmarks", id))).order(egui::Order::Foreground).fixed_pos(self.bm_anchor).show(&ctx, |ui| {
                Frame::menu(ui.style()).fill(pal.popup).stroke(Stroke::new(1.0, pal.pane_border)).corner_radius(8).inner_margin(Margin::same(8)).show(ui, |ui| {
                    ui.set_min_width(300.0);
                    ui.label(RichText::new(t("Omiljeni folderi")).strong());
                    ui.add_space(2.0);
                    if bookmarks.is_empty() {
                        ui.label(RichText::new(t("Još nema nijednog.")).color(pal.weak));
                    }
                    for (i, b) in bookmarks.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let label = b.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| b.display().to_string());
                            let key = if i < 9 { format!("Ctrl+{}", i + 1) } else { String::new() };
                            if ui
                                .add(Button::new(RichText::new(label).color(pal.dir)).frame(false).shortcut_text(RichText::new(key).small().color(pal.weak)).min_size(egui::vec2(250.0, 22.0)))
                                .on_hover_text(b.display().to_string())
                                .clicked()
                            {
                                nav = Some(b.clone());
                                close = true;
                            }
                            if ui.add(Button::new(RichText::new("✕").color(pal.weak)).frame(false)).on_hover_text(t("Ukloni")).clicked() {
                                out.push(PaneOut::RemoveBookmark(i));
                            }
                        });
                    }
                    ui.separator();
                    let cur = self.path.clone();
                    let can_add = self.is_fs() && !bookmarks.contains(&cur);
                    if ui.add_enabled(can_add, Button::new(t("＋  Dodaj ovaj folder")).frame(false)).clicked() {
                        out.push(PaneOut::AddBookmark(cur));
                    }
                });
            });
            let r = area.response.rect;
            let anchor_r = Rect::from_min_size(self.bm_anchor - egui::vec2(0.0, 30.0), egui::vec2(40.0, 30.0));
            let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p) && !anchor_r.contains(p)));
            if close || outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.bm_open = false;
            }
        }

        let rect = resp.response.rect;
        self.frame_rect = rect;
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(rect) {
            out.push(PaneOut::Activate);
        }

        if let Some(p) = nav {
            out.push(PaneOut::Activate);
            self.navigate(p, show_hidden, None);
        } else if let Some(inner) = nav_inner {
            out.push(PaneOut::Activate);
            self.set_inner(inner, None, show_hidden);
        }
        out
    }
}

pub const FILTER_HELP: &str = "Filter prikazuje samo stavke čije ime odgovara:\n• bez * i ? — ime sadrži taj tekst (npr. 'foto')\n• * = bilo šta, ? = jedan znak (npr. '*.jpg', 'izv??.pdf')\n• više šablona odvojenih sa ; (npr. '*.jpg; *.png')\nVelika i mala slova se ne razlikuju. Folderi se takođe filtriraju.\nPokreće se kucanjem slova u panelu ili Ctrl+F; Esc ga uklanja.";

/// Ime i ekstenzija za prikaz (folderi i skriveni fajlovi bez tačke nemaju ekstenziju).
pub fn split_ext(e: &Entry) -> (&str, &str) {
    if e.is_dir || e.parent_link {
        return (&e.name, "");
    }
    let start = e.name.rfind('/').map(|i| i + 1).unwrap_or(0);
    match e.name[start..].rfind('.') {
        Some(i) if i > 0 && start + i + 1 < e.name.len() => (&e.name[..start + i], &e.name[start + i + 1..]),
        _ => (&e.name, ""),
    }
}

fn platform_win() -> bool {
    crate::platform::IS_WINDOWS
}

/// Opseg selekcije u imenu: 0 = bez ekstenzije, 1 = celo ime, 2 = samo ekstenzija.
fn sel_range(name: &str, mode: u8) -> (usize, usize) {
    let len = name.chars().count();
    let dot = name.char_indices().filter(|(i, c)| *c == '.' && *i > 0).last().map(|(i, _)| name[..i].chars().count());
    match (mode, dot) {
        (0, Some(d)) => (0, d),
        (2, Some(d)) => (d + 1, len),
        _ => (0, len),
    }
}

/// Manje od 10 % slobodno.
fn low_space(d: &Drive) -> bool {
    d.total > 0 && d.free < d.total / 10
}

/// Dugme diska: oznaka, slobodan prostor i trakica popunjenosti.
fn disk_button(ui: &mut Ui, d: &Drive, on: bool, pal: &Palette) -> egui::Response {
    if d.total == 0 {
        return drive_button(ui, &d.label, on, pal); // prazan CD i sl.
    }
    let low = low_space(d);
    let white = egui::Color32::WHITE;
    let mut job = egui::text::LayoutJob::default();
    let fmt = |size: f32, color| egui::TextFormat { font_id: egui::FontId::proportional(size), color, valign: Align::Center, ..Default::default() };
    job.append(&d.label, 0.0, fmt(13.0, if on { white } else { pal.text }));
    let c = if on { white.gamma_multiply(0.85) } else if low { pal.danger } else { pal.weak };
    job.append(&human_size(d.free), 7.0, fmt(11.0, c));
    let b = Button::new(job)
        .fill(if on { pal.accent } else { pal.button })
        .stroke(Stroke::new(1.0, if on { pal.accent } else { pal.pane_border }))
        .corner_radius(6);
    let r = ui.add(b);
    let bar = egui::Rect::from_min_max(
        egui::pos2(r.rect.left() + 7.0, r.rect.bottom() - 4.0),
        egui::pos2(r.rect.right() - 7.0, r.rect.bottom() - 2.0),
    );
    let used = 1.0 - (d.free as f64 / d.total as f64).clamp(0.0, 1.0) as f32;
    let col = if low { pal.danger } else if on { white } else { pal.accent };
    let p = ui.painter();
    p.rect_filled(bar, 1.0, if on { white.gamma_multiply(0.3) } else { pal.pane_border });
    p.rect_filled(bar.with_max_x(bar.left() + bar.width() * used), 1.0, col);
    r
}

/// Delovi putanje: (oznaka, puna putanja); radi i za "/" i za "C:\\".
fn path_crumbs(p: &Path) -> Vec<(String, PathBuf)> {
    let mut crumbs: Vec<(String, PathBuf)> = Vec::new();
    let mut acc = PathBuf::new();
    for c in p.components() {
        acc.push(c.as_os_str());
        match c {
            std::path::Component::Prefix(p) => crumbs.push((p.as_os_str().to_string_lossy().into_owned(), acc.clone())),
            std::path::Component::RootDir => {
                if let Some(last) = crumbs.last_mut() {
                    last.1 = acc.clone(); // "C:" + "\\" = koren diska
                } else {
                    crumbs.push(("/".into(), acc.clone()));
                }
            }
            other => crumbs.push((other.as_os_str().to_string_lossy().into_owned(), acc.clone())),
        }
    }
    crumbs
}

fn drive_button(ui: &mut Ui, label: &str, on: bool, pal: &Palette) -> egui::Response {
    let txt = RichText::new(label).size(13.0).color(if on { egui::Color32::WHITE } else { pal.text });
    let b = Button::new(txt)
        .fill(if on { pal.accent } else { pal.button })
        .stroke(Stroke::new(1.0, if on { pal.accent } else { pal.pane_border }))
        .corner_radius(6);
    ui.add(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, PointerButton, Pos2, RawInput};

    fn frame(ctx: &egui::Context, p: &mut Pane, drives: &[Drive], events: Vec<Event>) {
        let pal = crate::theme::palette(true, false);
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut done = false;
        let mut o = ctx.run_ui(input, |ui| {
            if !done {
                p.ui(ui, "left", true, &pal, drives, &[], Path::new("nema"), false);
                done = true;
            }
        });
        o.textures_delta.clear();
    }

    fn click(ctx: &egui::Context, p: &mut Pane, drives: &[Drive], pos: Pos2) {
        let b = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, p, drives, vec![Event::PointerMoved(pos)]);
        frame(ctx, p, drives, vec![b(true)]);
        frame(ctx, p, drives, vec![b(false)]);
        frame(ctx, p, drives, vec![]);
    }

    /// Klik na dugme diska i na slovo diska u putanji vodi u koren (C:\\ odnosno /).
    #[test]
    fn klik_na_disk_vodi_u_koren() {
        let deep = std::env::current_dir().unwrap().join("src");
        let root = deep.ancestors().last().unwrap().to_path_buf();
        let mut drives = crate::drives::list();
        if drive_of(&drives, &deep).map(|i| drives[i].mount.clone()) != Some(root.clone()) {
            drives = vec![Drive { label: "test".into(), mount: root.clone(), free: 0, total: 0, removable: false }];
        }
        eprintln!("diskovi: {:?}", drives.iter().map(|d| (&d.label, &d.mount)).collect::<Vec<_>>());
        for kind in ["dugme", "putanja"] {
            let ctx = egui::Context::default();
            let _ = crate::theme::load_fonts(&ctx, None);
            let mut p = Pane::new(deep.clone(), false);
            frame(&ctx, &mut p, &drives, vec![]);
            frame(&ctx, &mut p, &drives, vec![]);
            let r = if kind == "dugme" { p.test_drive_rect } else { p.test_root_rect };
            assert!(r.is_positive(), "{kind}: nije nacrtano");
            click(&ctx, &mut p, &drives, r.center());
            assert_eq!(p.path, root, "{kind}");
            assert!(p.error.is_none() && !p.entries.is_empty(), "{kind}: {:?}", p.error);
            eprintln!("{kind}: {} -> {}", deep.display(), p.path.display());
        }
    }
}
