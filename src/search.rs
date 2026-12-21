//! Pretraga po imenu i sadržaju, u pozadinskoj niti.

use crate::util::name_matches_any;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Params {
    pub root: PathBuf,
    pub name: String,
    pub content: String,
    pub case_sensitive: bool,
    pub hidden: bool,
    pub subdirs: bool,
}

#[derive(Default)]
pub struct State {
    pub results: Mutex<Vec<PathBuf>>,
    pub done: AtomicBool,
    pub cancel: AtomicBool,
    pub scanned: AtomicU64,
    pub current: Mutex<String>,
}

const MAX_CONTENT: u64 = 256 * 1024 * 1024;
const MAX_RESULTS: usize = 50_000;

pub fn start(p: Params, ctx: eframe::egui::Context) -> Arc<State> {
    let st = Arc::new(State::default());
    let s = st.clone();
    std::thread::spawn(move || {
        let needle: Vec<u8> = if p.case_sensitive {
            p.content.as_bytes().to_vec()
        } else {
            p.content.to_lowercase().into_bytes()
        };
        let mut stack = vec![p.root.clone()];
        let skip: &[&str] = &["/proc", "/sys", "/dev", "/run"];
        let mut last_repaint = std::time::Instant::now();
        while let Some(dir) = stack.pop() {
            if s.cancel.load(Ordering::Relaxed) {
                break;
            }
            *s.current.lock().unwrap() = dir.display().to_string();
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            let mut subdirs = Vec::new();
            for e in rd.flatten() {
                if s.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if !p.hidden && name.starts_with('.') {
                    continue;
                }
                let path = e.path();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() {
                    if p.subdirs && !skip.iter().any(|x| path == Path::new(x)) {
                        subdirs.push(path.clone());
                    }
                }
                s.scanned.fetch_add(1, Ordering::Relaxed);
                if !name_matches_any(&name, &p.name) {
                    continue;
                }
                if !needle.is_empty() {
                    if !ft.is_file() || !contains(&path, &needle, p.case_sensitive) {
                        continue;
                    }
                }
                let mut r = s.results.lock().unwrap();
                r.push(path);
                if r.len() >= MAX_RESULTS {
                    s.cancel.store(true, Ordering::Relaxed);
                }
            }
            subdirs.sort();
            stack.extend(subdirs.into_iter().rev());
            if last_repaint.elapsed().as_millis() > 150 {
                ctx.request_repaint();
                last_repaint = std::time::Instant::now();
            }
        }
        s.done.store(true, Ordering::Relaxed);
        ctx.request_repaint();
    });
    st
}

fn contains(path: &Path, needle: &[u8], case_sensitive: bool) -> bool {
    let Ok(md) = fs::metadata(path) else { return false };
    if md.len() > MAX_CONTENT || md.len() < needle.len() as u64 {
        return false;
    }
    let Ok(mut f) = fs::File::open(path) else { return false };
    // čita se u delovima, sa preklapanjem da se ne promaši tekst na granici
    let chunk = 4 << 20;
    let mut buf = vec![0u8; chunk + needle.len()];
    let mut keep = 0usize;
    loop {
        let n = match f.read(&mut buf[keep..keep + chunk]) {
            Ok(0) => return false,
            Ok(n) => n,
            Err(_) => return false,
        };
        let data = &buf[..keep + n];
        let found = if case_sensitive {
            find(data, needle)
        } else {
            // ASCII bez obzira na velika slova; ostala slova preko to_lowercase
            let low: Vec<u8> = if data.is_ascii() {
                data.to_ascii_lowercase()
            } else {
                String::from_utf8_lossy(data).to_lowercase().into_bytes()
            };
            find(&low, needle)
        };
        if found {
            return true;
        }
        let k = needle.len().saturating_sub(1).min(keep + n);
        let start = keep + n - k;
        buf.copy_within(start..keep + n, 0);
        keep = k;
    }
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    let first = needle[0];
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        match hay[i..hay.len() - needle.len() + 1].iter().position(|&b| b == first) {
            None => return false,
            Some(off) => {
                i += off;
                if &hay[i..i + needle.len()] == needle {
                    return true;
                }
                i += 1;
            }
        }
    }
    false
}
