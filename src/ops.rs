use crate::archive::{self, PackFormat};
use crate::util::writable;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Policy {
    Ask,
    Overwrite,
    Skip,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobKind {
    Copy,
    Move,
    Delete { permanent: bool },
    Mkdir,
    Rename,
    /// Raspakivanje izabranih stavki arhive u `dest` folder.
    Extract { archive: PathBuf, items: Vec<String>, base: String, total: u64 },
    /// Pakovanje `sources` u arhivu `dest`.
    Pack { format: PackFormat },
    /// Dodaje pravo izvršavanja (chmod a+x) na `sources`.
    MakeExec,
}

/// Copy/Move: `dest` je odredišni folder.
/// Mkdir: `dest` je putanja novog foldera.
/// Rename: `sources[0]` -> `dest`.
#[derive(Clone, Debug)]
pub struct Job {
    pub kind: JobKind,
    pub sources: Vec<PathBuf>,
    pub dest: PathBuf,
    pub policy: Policy,
    /// Posle uspeha otvori ovaj fajl (npr. fajl iz arhive).
    pub open_after: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum RootMode {
    Pkexec,
    Sudo(String),
    /// Windows: program se pokreće kao administrator preko UAC prozora.
    Uac,
}

#[derive(Clone, Debug)]
pub struct OpError {
    pub msg: String,
    /// Greška zbog dozvola -> može se ponoviti kao administrator.
    pub perm: bool,
    /// Pogrešna lozinka / otkazana autorizacija.
    pub auth_fail: bool,
}

impl OpError {
    fn msg(m: impl Into<String>) -> Self {
        OpError {
            msg: m.into(),
            perm: false,
            auth_fail: false,
        }
    }
    fn io(what: &str, p: &Path, e: io::Error) -> Self {
        OpError {
            perm: e.kind() == io::ErrorKind::PermissionDenied,
            msg: tr!("{} „{}”: {}", what, p.display(), e),
            auth_fail: false,
        }
    }
}

#[derive(Default)]
pub struct ProgState {
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub total_files: u64,
    pub done_files: u64,
    pub current: String,
    pub indeterminate: bool,
    pub finished: bool,
    pub result: Option<Result<(), OpError>>,
}

#[derive(Default)]
pub struct Progress {
    pub cancel: AtomicBool,
    pub st: Mutex<ProgState>,
}

impl Progress {
    fn set_current(&self, s: impl Into<String>) {
        self.st.lock().unwrap().current = s.into();
    }
    fn add_bytes(&self, n: u64) {
        self.st.lock().unwrap().done_bytes += n;
    }
    fn file_done(&self) {
        self.st.lock().unwrap().done_files += 1;
    }
    fn check_cancel(&self) -> Result<(), OpError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(OpError::msg(crate::i18n::t("Operacija je otkazana.")))
        } else {
            Ok(())
        }
    }
}

impl Job {
    pub fn title(&self) -> &'static str {
        match self.kind {
            JobKind::Copy => crate::i18n::t("Kopiranje"),
            JobKind::Move => crate::i18n::t("Premeštanje"),
            JobKind::Delete { .. } => crate::i18n::t("Brisanje"),
            JobKind::Mkdir => crate::i18n::t("Novi folder"),
            JobKind::Rename => crate::i18n::t("Preimenovanje"),
            JobKind::Extract { .. } => crate::i18n::t("Raspakivanje"),
            JobKind::Pack { .. } => crate::i18n::t("Pakovanje"),
            JobKind::MakeExec => crate::i18n::t("Dozvola za pokretanje"),
        }
    }

    pub fn new(kind: JobKind, sources: Vec<PathBuf>, dest: PathBuf, policy: Policy) -> Job {
        Job { kind, sources, dest, policy, open_after: None }
    }

    /// Imena koja će nastati direktno u odredišnom folderu (za proveru konflikata).
    pub fn top_names(&self) -> Vec<String> {
        match &self.kind {
            JobKind::Copy | JobKind::Move => self
                .sources
                .iter()
                .filter_map(|s| s.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect(),
            JobKind::Extract { items, base, .. } => items
                .iter()
                .filter(|i| !i.is_empty())
                .map(|i| {
                    let rel = if base.is_empty() { i.as_str() } else { i.strip_prefix(&format!("{base}/")).unwrap_or(i) };
                    rel.split('/').next().unwrap_or(rel).to_string()
                })
                .collect(),
            _ => vec![],
        }
    }

    /// Da li operacija sigurno traži administratorska prava (unapred provereno).
    pub fn needs_root(&self) -> bool {
        let parent_w = |p: &Path| p.parent().map(writable).unwrap_or(false);
        match self.kind {
            JobKind::Copy => !writable(&self.dest),
            JobKind::Move => !writable(&self.dest) || self.sources.iter().any(|s| !parent_w(s)),
            JobKind::Delete { .. } => self.sources.iter().any(|s| !parent_w(s)),
            JobKind::Mkdir | JobKind::Rename | JobKind::Pack { .. } => !parent_w(&self.dest),
            JobKind::MakeExec => self.sources.iter().any(|s| !crate::platform::owns(s)),
            JobKind::Extract { .. } => {
                let mut d = self.dest.as_path();
                while !d.exists() {
                    match d.parent() {
                        Some(p) => d = p,
                        None => break,
                    }
                }
                !writable(d)
            }
        }
    }

    /// Folder zbog kog trebaju prava (za poruku korisniku).
    pub fn blocked_dir(&self) -> PathBuf {
        match self.kind {
            JobKind::Copy => self.dest.clone(),
            JobKind::Move => {
                if !writable(&self.dest) {
                    self.dest.clone()
                } else {
                    self.sources
                        .iter()
                        .filter_map(|s| s.parent())
                        .find(|p| !writable(p))
                        .map(Path::to_path_buf)
                        .unwrap_or_default()
                }
            }
            JobKind::Delete { .. } => self
                .sources
                .iter()
                .filter_map(|s| s.parent())
                .find(|p| !writable(p))
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            JobKind::Mkdir | JobKind::Rename | JobKind::Pack { .. } => {
                self.dest.parent().map(Path::to_path_buf).unwrap_or_default()
            }
            JobKind::Extract { .. } => self.dest.clone(),
            JobKind::MakeExec => self.sources.first().and_then(|s| s.parent()).map(Path::to_path_buf).unwrap_or_default(),
        }
    }

    /// Jedna komanda (bez shell-a) koja se izvršava kao root.
    pub fn root_argv(&self) -> Vec<OsString> {
        self.root_argv_with(&self.sources)
    }

    /// `staged`: za Extract/Pack — fajlovi pripremljeni u privremenom folderu.
    pub fn root_argv_with(&self, staged: &[PathBuf]) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        let push = |a: &mut Vec<OsString>, s: &str| a.push(s.into());
        match self.kind {
            JobKind::Extract { .. } | JobKind::Pack { .. } => {
                for s in ["cp", "-R", "-P", "--preserve=mode,timestamps"] {
                    push(&mut a, s);
                }
                push(&mut a, if self.policy == Policy::Skip { "--update=none" } else { "-f" });
                push(&mut a, "--");
                if staged.is_empty() {
                    push(&mut a, if self.dest.exists() { "<privremeni folder>/*" } else { "<privremeni folder>" });
                } else {
                    a.extend(staged.iter().map(|p| p.clone().into_os_string()));
                }
                let d = match self.kind {
                    JobKind::Pack { .. } => self.dest.parent().map(Path::to_path_buf).unwrap_or_default(),
                    _ => self.dest.clone(),
                };
                a.push(d.into_os_string());
            }
            JobKind::Copy => {
                // vlasnik postaje root (kao kod "sudo cp"), čuvaju se prava i vreme
                for s in ["cp", "-R", "-P", "--preserve=mode,timestamps"] {
                    push(&mut a, s);
                }
                push(&mut a, if self.policy == Policy::Skip { "--update=none" } else { "-f" });
                push(&mut a, "--");
                a.extend(self.sources.iter().map(|p| p.clone().into_os_string()));
                a.push(self.dest.clone().into_os_string());
            }
            JobKind::Move => {
                push(&mut a, "mv");
                push(&mut a, if self.policy == Policy::Skip { "--update=none" } else { "-f" });
                push(&mut a, "--");
                a.extend(self.sources.iter().map(|p| p.clone().into_os_string()));
                a.push(self.dest.clone().into_os_string());
            }
            JobKind::Delete { .. } => {
                for s in ["rm", "-rf", "--"] {
                    push(&mut a, s);
                }
                a.extend(self.sources.iter().map(|p| p.clone().into_os_string()));
            }
            JobKind::Mkdir => {
                for s in ["mkdir", "--"] {
                    push(&mut a, s);
                }
                a.push(self.dest.clone().into_os_string());
            }
            JobKind::Rename => {
                for s in ["mv", "-n", "-T", "--"] {
                    push(&mut a, s);
                }
                a.push(self.sources[0].clone().into_os_string());
                a.push(self.dest.clone().into_os_string());
            }
            JobKind::MakeExec => {
                for s in ["chmod", "a+x", "--"] {
                    push(&mut a, s);
                }
                a.extend(self.sources.iter().map(|p| p.clone().into_os_string()));
            }
        }
        a
    }

    /// Tekstualni prikaz root komande (da korisnik vidi šta tačno potvrđuje).
    pub fn root_preview(&self) -> String {
        if crate::platform::IS_WINDOWS {
            // na Windows-u nema shell komande: opis operacije
            let names: Vec<String> = self
                .sources
                .iter()
                .take(4)
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect();
            let src = if names.is_empty() { String::new() } else { names.join(", ") + if self.sources.len() > 4 { ", …" } else { "" } };
            return match &self.kind {
                JobKind::Delete { .. } => format!("{}: {}", self.title(), src),
                JobKind::Extract { archive, .. } => format!("{}: {} → {}", self.title(), archive.display(), self.dest.display()),
                _ => format!("{}: {} → {}", self.title(), src, self.dest.display()),
            };
        }
        let pre = match self.kind {
            JobKind::Extract { .. } => crate::i18n::t("(raspakuje se u privremeni folder, pa)\n"),
            JobKind::Pack { .. } => crate::i18n::t("(pakuje se u privremeni folder, pa)\n"),
            _ => "",
        };
        let staged: Vec<PathBuf> = match self.kind {
            JobKind::Pack { .. } => vec![PathBuf::from(format!(
                "<privremeni folder>/{}",
                self.dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            ))],
            _ => vec![],
        };
        pre.to_string() + &self.root_argv_with(&staged)
            .iter()
            .map(|s| {
                let s = s.to_string_lossy();
                if s.contains(' ') || s.is_empty() {
                    format!("'{s}'")
                } else {
                    s.into_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub fn spawn(job: Job, root: Option<RootMode>, ctx: eframe::egui::Context) -> Arc<Progress> {
    let prog = Arc::new(Progress::default());
    let p = prog.clone();
    std::thread::spawn(move || {
        let r = match root {
            Some(m) => run_root(&job, m, &p),
            None => run_normal(&job, &p),
        };
        {
            let mut st = p.st.lock().unwrap();
            st.finished = true;
            st.result = Some(r);
        }
        ctx.request_repaint();
    });
    prog
}

// ---------------------------------------------------------------- normalni režim

pub(crate) fn run_normal(job: &Job, p: &Progress) -> Result<(), OpError> {
    match &job.kind {
        JobKind::Copy => {
            count_all(&job.sources, p);
            for s in &job.sources {
                let t = target(s, &job.dest)?;
                copy_rec(s, &t, job.policy, p)?;
            }
            Ok(())
        }
        JobKind::Move => {
            {
                let mut st = p.st.lock().unwrap();
                st.total_files = job.sources.len() as u64;
            }
            for s in &job.sources {
                p.check_cancel()?;
                let t = target(s, &job.dest)?;
                p.set_current(s.display().to_string());
                move_one(s, &t, job.policy, p)?;
            }
            Ok(())
        }
        JobKind::Delete { permanent } => {
            p.st.lock().unwrap().indeterminate = true;
            if !permanent {
                p.set_current(crate::i18n::t("Premeštanje u otpad…"));
                trash::delete_all(&job.sources).map_err(|e| {
                    let s = format!("{e:?}");
                    OpError {
                        perm: s.contains("PermissionDenied") || s.contains("Permission denied"),
                        msg: tr!("Premeštanje u otpad nije uspelo: {}", e),
                        auth_fail: false,
                    }
                })
            } else {
                for s in &job.sources {
                    p.check_cancel()?;
                    p.set_current(s.display().to_string());
                    remove_any(s)?;
                }
                Ok(())
            }
        }
        JobKind::Extract { archive, items, base, total } => {
            p.st.lock().unwrap().total_bytes = *total;
            if *total == 0 {
                p.st.lock().unwrap().indeterminate = true;
            }
            fs::create_dir_all(&job.dest).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da napravim folder"), &job.dest, e))?;
            let cx = archive::ExtractCtx {
                items,
                base,
                dest: &job.dest,
                skip_existing: job.policy == Policy::Skip,
                on_bytes: &|n| p.add_bytes(n),
                on_file: &|f| {
                    p.set_current(f.to_string());
                    p.file_done();
                },
                cancelled: &|| p.cancel.load(Ordering::Relaxed),
            };
            archive::extract(archive, &cx).map_err(|m| OpError {
                perm: m.contains("Permission denied") || m.contains("os error 13"),
                msg: m,
                auth_fail: false,
            })
        }
        JobKind::Pack { format } => {
            count_all(&job.sources, p);
            archive::pack(
                &job.sources,
                &job.dest,
                *format,
                &|n| p.add_bytes(n),
                &|f| {
                    p.set_current(f.to_string());
                    p.file_done();
                },
                &|| p.cancel.load(Ordering::Relaxed),
            )
            .map_err(|m| OpError {
                perm: m.contains("Permission denied") || m.contains("os error 13"),
                msg: m,
                auth_fail: false,
            })
        }
        JobKind::Mkdir => fs::create_dir(&job.dest)
            .map_err(|e| OpError::io(crate::i18n::t("Ne mogu da napravim folder"), &job.dest, e)),
        JobKind::Rename => {
            if fs::symlink_metadata(&job.dest).is_ok() {
                return Err(OpError::msg(tr!("„{}” već postoji.", job.dest.display())));
            }
            fs::rename(&job.sources[0], &job.dest)
                .map_err(|e| OpError::io(crate::i18n::t("Ne mogu da preimenujem"), &job.sources[0], e))
        }
        JobKind::MakeExec => {
            for s in &job.sources {
                let f = fs::File::open(s).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da promenim prava"), s, e))?;
                let md = f.metadata().map_err(|e| OpError::io(crate::i18n::t("Ne mogu da promenim prava"), s, e))?;
                let mode = crate::platform::file_mode(&md, s);
                crate::platform::try_set_mode(&f, mode | 0o111)
                    .map_err(|e| OpError::io(crate::i18n::t("Ne mogu da promenim prava"), s, e))?;
            }
            Ok(())
        }
    }
}

fn target(s: &Path, dest: &Path) -> Result<PathBuf, OpError> {
    let name = s
        .file_name()
        .ok_or_else(|| OpError::msg(tr!("Neispravna putanja: {}", s.display())))?;
    Ok(dest.join(name))
}

fn count_all(sources: &[PathBuf], p: &Progress) {
    fn walk(path: &Path, files: &mut u64, bytes: &mut u64) {
        let Ok(md) = fs::symlink_metadata(path) else { return };
        if md.is_dir() {
            if let Ok(rd) = fs::read_dir(path) {
                for e in rd.flatten() {
                    walk(&e.path(), files, bytes);
                }
            }
        } else {
            *files += 1;
            *bytes += md.len();
        }
    }
    let (mut f, mut b) = (0, 0);
    for s in sources {
        walk(s, &mut f, &mut b);
    }
    let mut st = p.st.lock().unwrap();
    st.total_files += f;
    st.total_bytes += b;
}

fn remove_any(p: &Path) -> Result<(), OpError> {
    let md = fs::symlink_metadata(p).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da pročitam"), p, e))?;
    if md.is_dir() {
        fs::remove_dir_all(p).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da obrišem"), p, e))
    } else {
        fs::remove_file(p).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da obrišem"), p, e))
    }
}

fn copy_rec(src: &Path, dst: &Path, policy: Policy, p: &Progress) -> Result<(), OpError> {
    p.check_cancel()?;
    let md = fs::symlink_metadata(src).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da pročitam"), src, e))?;
    let ft = md.file_type();
    let dst_md = fs::symlink_metadata(dst).ok();

    if ft.is_dir() {
        match &dst_md {
            Some(m) if m.is_dir() => {}
            Some(_) => {
                if policy == Policy::Skip {
                    return Ok(());
                }
                remove_any(dst)?;
                fs::create_dir(dst).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da napravim folder"), dst, e))?;
            }
            None => {
                fs::create_dir(dst).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da napravim folder"), dst, e))?
            }
        }
        let rd = fs::read_dir(src).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da otvorim folder"), src, e))?;
        for e in rd {
            let e = e.map_err(|e| OpError::io(crate::i18n::t("Ne mogu da otvorim folder"), src, e))?;
            copy_rec(&e.path(), &dst.join(e.file_name()), policy, p)?;
        }
        let _ = fs::set_permissions(dst, md.permissions());
        if let (Ok(t), Ok(d)) = (md.modified(), fs::File::open(dst)) {
            let _ = d.set_modified(t);
        }
        return Ok(());
    }

    p.set_current(src.display().to_string());
    if let Some(m) = &dst_md {
        if policy == Policy::Skip {
            p.add_bytes(md.len());
            p.file_done();
            return Ok(());
        }
        if m.is_dir() {
            return Err(OpError::msg(tr!("Ne mogu da prepišem folder „{}” fajlom.", dst.display())));
        }
        fs::remove_file(dst).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da prepišem"), dst, e))?;
    }
    if ft.is_symlink() {
        let l = fs::read_link(src).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da pročitam link"), src, e))?;
        crate::platform::make_symlink(&l, dst).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da napravim link"), dst, e))?;
    } else if ft.is_file() {
        copy_file(src, dst, &md, p)?;
    }
    // ostali specijalni fajlovi (soketi, uređaji) se preskaču
    p.file_done();
    Ok(())
}

fn copy_file(src: &Path, dst: &Path, md: &fs::Metadata, p: &Progress) -> Result<(), OpError> {
    let mut r = fs::File::open(src).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da otvorim"), src, e))?;
    let mut w = fs::File::create(dst).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da napravim"), dst, e))?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if p.cancel.load(Ordering::Relaxed) {
            drop(w);
            let _ = fs::remove_file(dst);
            return Err(OpError::msg(crate::i18n::t("Operacija je otkazana.")));
        }
        let n = r.read(&mut buf).map_err(|e| OpError::io(crate::i18n::t("Greška pri čitanju"), src, e))?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n]).map_err(|e| OpError::io(crate::i18n::t("Greška pri upisu"), dst, e))?;
        p.add_bytes(n as u64);
    }
    let _ = w.set_permissions(md.permissions());
    if let Ok(t) = md.modified() {
        let _ = w.set_modified(t);
    }
    Ok(())
}

fn move_one(s: &Path, t: &Path, policy: Policy, p: &Progress) -> Result<(), OpError> {
    if s == t {
        return Ok(());
    }
    if let Ok(tm) = fs::symlink_metadata(t) {
        if policy == Policy::Skip {
            p.file_done();
            return Ok(());
        }
        let sm = fs::symlink_metadata(s).map_err(|e| OpError::io(crate::i18n::t("Ne mogu da pročitam"), s, e))?;
        if sm.is_dir() && tm.is_dir() {
            // spajanje foldera
            count_all(&[s.to_path_buf()], p);
            copy_rec(s, t, Policy::Overwrite, p)?;
            remove_any(s)?;
            p.file_done();
            return Ok(());
        }
        remove_any(t)?;
    }
    match fs::rename(s, t) {
        Ok(()) => {
            p.file_done();
            Ok(())
        }
        Err(e) if crate::platform::is_cross_device(&e) => {
            // drugi disk: kopiraj pa obriši
            count_all(&[s.to_path_buf()], p);
            copy_rec(s, t, Policy::Overwrite, p)?;
            remove_any(s)?;
            p.file_done();
            Ok(())
        }
        Err(e) => Err(OpError::io(crate::i18n::t("Ne mogu da premestim"), s, e)),
    }
}

// ---------------------------------------------------------------- root režim

fn run_root(job: &Job, mode: RootMode, p: &Progress) -> Result<(), OpError> {
    if let RootMode::Uac = mode {
        return run_uac(job, p);
    }
    {
        let mut st = p.st.lock().unwrap();
        st.indeterminate = true;
        st.current = match mode {
            RootMode::Pkexec => crate::i18n::t("Čeka se potvrda lozinke…").into(),
            RootMode::Sudo(_) | RootMode::Uac => crate::i18n::t("Izvršava se kao administrator…").into(),
        };
    }
    // Raspakivanje/pakovanje: prvo kao običan korisnik u privremeni folder.
    let mut staging: Option<PathBuf> = None;
    let argv = match &job.kind {
        JobKind::Extract { .. } | JobKind::Pack { .. } => {
            let tmp = crate::util::temp_dir().map_err(|e| OpError::msg(tr!("Privremeni folder: {}", e)))?;
            let mut j = job.clone();
            j.dest = match job.kind {
                JobKind::Pack { .. } => tmp.join(job.dest.file_name().unwrap_or_default()),
                _ => tmp.clone(),
            };
            p.st.lock().unwrap().indeterminate = false;
            let r = run_normal(&j, p);
            {
                let mut st = p.st.lock().unwrap();
                st.indeterminate = true;
                st.current = crate::i18n::t("Čeka se potvrda lozinke…").into();
            }
            if let Err(e) = r {
                let _ = fs::remove_dir_all(&tmp);
                return Err(e);
            }
            // ako odredište ne postoji, kopira se ceo privremeni folder pod imenom odredišta
            let staged: Vec<PathBuf> = if matches!(job.kind, JobKind::Extract { .. }) && !job.dest.exists() {
                vec![tmp.clone()]
            } else {
                fs::read_dir(&tmp).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
            };
            staging = Some(tmp);
            if staged.is_empty() {
                let _ = fs::remove_dir_all(staging.as_ref().unwrap());
                return Ok(());
            }
            job.root_argv_with(&staged)
        }
        _ => job.root_argv(),
    };
    let res = run_root_cmd(argv, mode, p);
    if let Some(t) = staging {
        let _ = fs::remove_dir_all(t);
    }
    res
}

fn run_root_cmd(argv: Vec<OsString>, mode: RootMode, p: &Progress) -> Result<(), OpError> {
    let mut cmd = match &mode {
        RootMode::Pkexec => {
            let mut c = Command::new("pkexec");
            c.args(&argv);
            c
        }
        RootMode::Uac => return run_uac_cmd(),
        RootMode::Sudo(_) => {
            let mut c = Command::new("sudo");
            c.args(["-S", "-k", "-p", ""]).arg("--").args(&argv);
            c
        }
    };
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| OpError::msg(tr!("Ne mogu da pokrenem {}: {}", cmd.get_program().to_string_lossy(), e)))?;
    if let Some(mut si) = child.stdin.take() {
        if let RootMode::Sudo(pw) = &mode {
            let _ = writeln!(si, "{pw}");
        }
    }
    p.set_current(crate::i18n::t("Izvršava se kao administrator…"));
    let out = child
        .wait_with_output()
        .map_err(|e| OpError::msg(tr!("Greška: {}", e)))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let code = out.status.code();
    match mode {
        RootMode::Pkexec if matches!(code, Some(126) | Some(127)) => Err(OpError {
            msg: crate::i18n::t("Autorizacija je otkazana ili nije uspela.").into(),
            perm: false,
            auth_fail: true,
        }),
        RootMode::Sudo(_)
            if err.contains("incorrect password")
                || err.contains("try again")
                || err.contains("no password was provided")
                || err.contains("lozink") =>
        {
            Err(OpError {
                msg: crate::i18n::t("Pogrešna lozinka.").into(),
                perm: false,
                auth_fail: true,
            })
        }
        RootMode::Sudo(_) if err.contains("not in the sudoers") => Err(OpError::msg(
            crate::i18n::t("Ovaj korisnik nema sudo prava."),
        )),
        _ => Err(OpError::msg(if err.is_empty() {
            tr!("Komanda nije uspela (kod {}).", code.unwrap_or(-1))
        } else {
            err
        })),
    }
}


// ---------------------------------------------------------------- Windows UAC

impl Job {
    /// Tekstualni zapis posla (za administratorski proces na Windows-u).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let kind = match &self.kind {
            JobKind::Copy => "copy".to_string(),
            JobKind::Move => "move".into(),
            JobKind::Delete { permanent } => format!("delete:{}", *permanent as u8),
            JobKind::Mkdir => "mkdir".into(),
            JobKind::Rename => "rename".into(),
            JobKind::MakeExec => "makeexec".into(),
            JobKind::Extract { total, .. } => format!("extract:{total}"),
            JobKind::Pack { format } => format!("pack:{}", PackFormat::ALL.iter().position(|f| f == format).unwrap_or(0)),
        };
        out.push_str(&format!("kind={kind}\n"));
        out.push_str(&format!("policy={}\n", if self.policy == Policy::Skip { "skip" } else { "overwrite" }));
        out.push_str(&format!("dest={}\n", self.dest.display()));
        for s in &self.sources {
            out.push_str(&format!("src={}\n", s.display()));
        }
        if let JobKind::Extract { archive, items, base, .. } = &self.kind {
            out.push_str(&format!("archive={}\nbase={base}\n", archive.display()));
            for i in items {
                out.push_str(&format!("item={i}\n"));
            }
        }
        out
    }

    pub fn from_text(t: &str) -> Option<Job> {
        let (mut kind, mut policy, mut dest, mut srcs) = (String::new(), Policy::Overwrite, PathBuf::new(), vec![]);
        let (mut archive, mut base, mut items) = (PathBuf::new(), String::new(), vec![]);
        for line in t.lines() {
            let (k, v) = line.split_once('=')?;
            match k {
                "kind" => kind = v.to_string(),
                "policy" => policy = if v == "skip" { Policy::Skip } else { Policy::Overwrite },
                "dest" => dest = PathBuf::from(v),
                "src" => srcs.push(PathBuf::from(v)),
                "archive" => archive = PathBuf::from(v),
                "base" => base = v.to_string(),
                "item" => items.push(v.to_string()),
                _ => {}
            }
        }
        let (name, arg) = kind.split_once(':').unwrap_or((kind.as_str(), ""));
        let kind = match name {
            "copy" => JobKind::Copy,
            "move" => JobKind::Move,
            "delete" => JobKind::Delete { permanent: arg == "1" },
            "mkdir" => JobKind::Mkdir,
            "rename" => JobKind::Rename,
            "makeexec" => JobKind::MakeExec,
            "extract" => JobKind::Extract { archive, items, base, total: arg.parse().unwrap_or(0) },
            "pack" => JobKind::Pack { format: PackFormat::ALL[arg.parse::<usize>().unwrap_or(0).min(3)] },
            _ => return None,
        };
        Some(Job::new(kind, srcs, dest, policy))
    }
}

/// Izvršava posao u administratorskom procesu (poziva se iz main-a sa --elevated-job).
pub fn run_elevated_job(job_file: &Path, result_file: &Path) -> i32 {
    let res = fs::read_to_string(job_file)
        .ok()
        .and_then(|t| Job::from_text(&t))
        .ok_or_else(|| OpError::msg("Neispravan opis posla."))
        .and_then(|mut job| {
            // u administratorskom procesu brisanje ide trajno (otpad pripada drugom korisniku)
            if let JobKind::Delete { permanent } = &mut job.kind {
                *permanent = true;
            }
            run_normal(&job, &Progress::default())
        });
    let (code, text) = match res {
        Ok(()) => (0, "ok".to_string()),
        Err(e) => (1, format!("err\n{}", e.msg)),
    };
    let _ = fs::write(result_file, text);
    code
}

#[cfg(windows)]
fn run_uac(job: &Job, p: &Progress) -> Result<(), OpError> {
    {
        let mut st = p.st.lock().unwrap();
        st.indeterminate = true;
        st.current = crate::i18n::t("Čeka se potvrda lozinke…").into();
    }
    let dir = crate::util::temp_dir().map_err(|e| OpError::msg(crate::tr!("Privremeni folder: {}", e)))?;
    let jf = dir.join("job.txt");
    let rf = dir.join("result.txt");
    fs::write(&jf, job.to_text()).map_err(|e| OpError::msg(e.to_string()))?;
    let r = crate::platform::run_elevated(&jf, &rf);
    let result = fs::read_to_string(&rf).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    match r {
        Err(true) => Err(OpError { msg: crate::i18n::t("Autorizacija je otkazana ili nije uspela.").into(), perm: false, auth_fail: true }),
        Err(false) => Err(OpError::msg(crate::i18n::t("Autorizacija je otkazana ili nije uspela."))),
        Ok(_) if result.starts_with("ok") => Ok(()),
        Ok(code) => Err(OpError::msg(
            result.strip_prefix("err\n").map(str::to_string).unwrap_or_else(|| crate::tr!("Komanda nije uspela (kod {}).", code)),
        )),
    }
}

#[cfg(not(windows))]
fn run_uac(_job: &Job, _p: &Progress) -> Result<(), OpError> {
    Err(OpError::msg("UAC"))
}

fn run_uac_cmd() -> Result<(), OpError> {
    Err(OpError::msg("UAC"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn job_text_roundtrip() {
        let j = Job::new(
            JobKind::Extract { archive: PathBuf::from("/a b/x.zip"), items: vec!["d/e f".into(), "g".into()], base: "d".into(), total: 42 },
            vec![PathBuf::from("/s1"), PathBuf::from("/s 2")],
            PathBuf::from("/dest dir"),
            Policy::Skip,
        );
        let k = Job::from_text(&j.to_text()).unwrap();
        assert_eq!(k.kind, j.kind);
        assert_eq!(k.sources, j.sources);
        assert_eq!(k.dest, j.dest);
        assert_eq!(k.policy, j.policy);
        let p = Job::new(JobKind::Pack { format: PackFormat::TarXz }, vec![], PathBuf::from("x"), Policy::Overwrite);
        assert_eq!(Job::from_text(&p.to_text()).unwrap().kind, p.kind);
    }
}
