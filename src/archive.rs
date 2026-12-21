//! Čitanje (zip, tar.*, 7z, rar, gz/xz/bz2/zst) i pravljenje (zip, tar.*) arhiva.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct ArcEntry {
    /// Putanja unutar arhive, sa "/" i bez vodeće/završne kose crte.
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    SevenZ,
    Rar,
    Gz,
    Bz2,
    Xz,
    Zst,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PackFormat {
    Zip,
    TarGz,
    TarXz,
    TarZst,
}

impl PackFormat {
    pub const ALL: [PackFormat; 4] = [PackFormat::Zip, PackFormat::TarGz, PackFormat::TarXz, PackFormat::TarZst];
    pub fn ext(self) -> &'static str {
        match self {
            PackFormat::Zip => ".zip",
            PackFormat::TarGz => ".tar.gz",
            PackFormat::TarXz => ".tar.xz",
            PackFormat::TarZst => ".tar.zst",
        }
    }
}

pub fn kind_of(p: &Path) -> Option<Kind> {
    let n = p.file_name()?.to_string_lossy().to_lowercase();
    let ends = |s: &[&str]| s.iter().any(|e| n.ends_with(e));
    Some(if ends(&[".tar.gz", ".tgz"]) {
        Kind::TarGz
    } else if ends(&[".tar.bz2", ".tbz", ".tbz2"]) {
        Kind::TarBz2
    } else if ends(&[".tar.xz", ".txz"]) {
        Kind::TarXz
    } else if ends(&[".tar.zst", ".tzst"]) {
        Kind::TarZst
    } else if ends(&[".tar"]) {
        Kind::Tar
    } else if ends(&[".zip", ".jar", ".apk", ".epub", ".cbz", ".whl", ".xpi", ".odt", ".ods", ".docx", ".xlsx", ".pptx"]) {
        Kind::Zip
    } else if ends(&[".7z", ".cb7"]) {
        Kind::SevenZ
    } else if ends(&[".rar", ".cbr"]) {
        Kind::Rar
    } else if ends(&[".gz"]) {
        Kind::Gz
    } else if ends(&[".bz2"]) {
        Kind::Bz2
    } else if ends(&[".xz"]) {
        Kind::Xz
    } else if ends(&[".zst"]) {
        Kind::Zst
    } else {
        return None;
    })
}

/// Arhive u koje se "ulazi" Enter-om (Office fajlovi se i dalje otvaraju normalno).
pub fn is_browsable(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if [".odt", ".ods", ".docx", ".xlsx", ".pptx", ".epub", ".apk", ".jar"].iter().any(|e| n.ends_with(e)) {
        return false;
    }
    kind_of(p).is_some()
}

/// Ime bez ekstenzije arhive (za "raspakuj u folder").
pub fn stem(p: &Path) -> String {
    let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let low = n.to_lowercase();
    for e in [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tgz", ".tbz2", ".tbz", ".txz", ".tzst", ".tar", ".zip",
        ".7z", ".rar", ".gz", ".bz2", ".xz", ".zst", ".jar", ".apk", ".epub", ".cbz", ".cbr", ".cb7", ".whl",
        ".xpi",
    ] {
        if low.ends_with(e) && low.len() > e.len() {
            return n[..n.len() - e.len()].to_string();
        }
    }
    n
}

fn norm(s: &str) -> Option<String> {
    let s = s.replace('\\', "/");
    let mut parts = Vec::new();
    for c in s.split('/') {
        match c {
            "" | "." => {}
            ".." => return None, // zaštita od "zip slip"
            c => parts.push(c),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn dos_time(date: u16, time: u16) -> Option<SystemTime> {
    let (y, mo, d) = (((date >> 9) & 0x7f) as i32 + 1980, ((date >> 5) & 0x0f) as i32, (date & 0x1f) as i32);
    let (h, mi, s) = (((time >> 11) & 0x1f) as i32, ((time >> 5) & 0x3f) as i32, ((time & 0x1f) * 2) as i32);
    local_time(y, mo, d, h, mi, s)
}

fn local_time(y: i32, mo: i32, d: i32, h: i32, mi: i32, s: i32) -> Option<SystemTime> {
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = y - 1900;
        tm.tm_mon = mo - 1;
        tm.tm_mday = d;
        tm.tm_hour = h;
        tm.tm_min = mi;
        tm.tm_sec = s;
        tm.tm_isdst = -1;
        let t = libc::mktime(&mut tm);
        if t < 0 {
            None
        } else {
            Some(UNIX_EPOCH + Duration::from_secs(t as u64))
        }
    }
}

fn to_local_parts(t: SystemTime) -> (i32, i32, i32, i32, i32, i32) {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as libc::time_t;
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&secs, &mut tm);
        (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

fn tar_reader(kind: Kind, f: File) -> Result<Box<dyn Read>, String> {
    let r = BufReader::new(f);
    Ok(match kind {
        Kind::Tar => Box::new(r),
        Kind::TarGz | Kind::Gz => Box::new(flate2::read::MultiGzDecoder::new(r)),
        Kind::TarBz2 | Kind::Bz2 => Box::new(bzip2::read::MultiBzDecoder::new(r)),
        Kind::TarXz | Kind::Xz => Box::new(xz2::read::XzDecoder::new_multi_decoder(r)),
        Kind::TarZst | Kind::Zst => Box::new(zstd::stream::read::Decoder::new(r).map_err(err)?),
        _ => return Err(crate::i18n::t("nepodržan format").into()),
    })
}

fn is_tar(k: Kind) -> bool {
    matches!(k, Kind::Tar | Kind::TarGz | Kind::TarBz2 | Kind::TarXz | Kind::TarZst)
}

// ------------------------------------------------------------------ listanje

pub fn list(archive: &Path) -> Result<Vec<ArcEntry>, String> {
    let kind = kind_of(archive).ok_or(crate::i18n::t("Nepoznat format arhive"))?;
    let mut v = Vec::new();
    match kind {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(BufReader::new(File::open(archive).map_err(err)?)).map_err(err)?;
            for i in 0..z.len() {
                let f = z.by_index_raw(i).map_err(err)?;
                let Ok(name) = f.name() else { continue };
                let Some(path) = norm(&name) else { continue };
                v.push(ArcEntry {
                    path,
                    is_dir: f.is_dir(),
                    size: f.size(),
                    mtime: f.last_modified().and_then(|d| dos_time(d.datepart(), d.timepart())),
                });
            }
        }
        k if is_tar(k) => {
            let mut a = tar::Archive::new(tar_reader(k, File::open(archive).map_err(err)?)?);
            for e in a.entries().map_err(err)? {
                let e = e.map_err(err)?;
                let Ok(p) = e.path() else { continue };
                let Some(path) = norm(&p.to_string_lossy()) else { continue };
                let h = e.header();
                v.push(ArcEntry {
                    path,
                    is_dir: h.entry_type().is_dir(),
                    size: h.size().unwrap_or(0),
                    mtime: h.mtime().ok().map(|t| UNIX_EPOCH + Duration::from_secs(t)),
                });
            }
        }
        Kind::Gz | Kind::Bz2 | Kind::Xz | Kind::Zst => {
            let md = fs::metadata(archive).map_err(err)?;
            v.push(ArcEntry {
                path: stem(archive),
                is_dir: false,
                size: md.len(),
                mtime: md.modified().ok(),
            });
        }
        Kind::SevenZ => {
            let r = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()).map_err(err)?;
            for f in &r.archive().files {
                let Some(path) = norm(&f.name) else { continue };
                v.push(ArcEntry {
                    path,
                    is_dir: f.is_directory,
                    size: f.size,
                    mtime: if f.has_last_modified_date { Some(f.last_modified_date.into()) } else { None },
                });
            }
        }
        Kind::Rar => {
            let a = unrar::Archive::new(archive).open_for_listing().map_err(err)?;
            for h in a {
                let h = h.map_err(err)?;
                let Some(path) = norm(&h.filename.to_string_lossy()) else { continue };
                v.push(ArcEntry {
                    path,
                    is_dir: h.is_directory(),
                    size: h.unpacked_size,
                    mtime: dos_time((h.file_time >> 16) as u16, (h.file_time & 0xffff) as u16),
                });
            }
        }
        _ => unreachable!(),
    }
    Ok(v)
}

// ------------------------------------------------------------------ raspakivanje

pub struct ExtractCtx<'a> {
    /// Unutrašnje putanje koje se raspakuju (fajlovi ili folderi). Prazan string = sve.
    pub items: &'a [String],
    /// Deo putanje koji se odseca (folder u arhivi u kom je korisnik).
    pub base: &'a str,
    pub dest: &'a Path,
    pub skip_existing: bool,
    pub on_bytes: &'a dyn Fn(u64),
    pub on_file: &'a dyn Fn(&str),
    pub cancelled: &'a dyn Fn() -> bool,
}

impl ExtractCtx<'_> {
    fn target(&self, path: &str) -> Option<PathBuf> {
        let sel = self
            .items
            .iter()
            .any(|i| i.is_empty() || path == i || path.starts_with(&format!("{i}/")));
        if !sel {
            return None;
        }
        let rel = if self.base.is_empty() {
            path
        } else {
            path.strip_prefix(&format!("{}/", self.base))?
        };
        let rel = Path::new(rel);
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        Some(self.dest.join(rel))
    }

    fn write_file(&self, t: &Path, r: &mut dyn Read, mode: Option<u32>, mtime: Option<SystemTime>) -> Result<(), String> {
        if (self.cancelled)() {
            return Err(crate::i18n::t("Operacija je otkazana.").into());
        }
        if let Some(p) = t.parent() {
            fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        if let Ok(m) = fs::symlink_metadata(t) {
            if self.skip_existing {
                return Ok(());
            }
            if m.is_dir() {
                return Err(tr!("„{}” je folder", t.display()));
            }
            let _ = fs::remove_file(t);
        }
        (self.on_file)(&t.display().to_string());
        let mut w = BufWriter::new(File::create(t).map_err(|e| format!("{}: {e}", t.display()))?);
        let mut buf = vec![0u8; 1 << 20];
        loop {
            if (self.cancelled)() {
                drop(w);
                let _ = fs::remove_file(t);
                return Err(crate::i18n::t("Operacija je otkazana.").into());
            }
            let n = r.read(&mut buf).map_err(|e| tr!("Greška pri čitanju arhive: {}", e))?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", t.display()))?;
            (self.on_bytes)(n as u64);
        }
        let f = w.into_inner().map_err(|e| e.to_string())?;
        if let Some(m) = mode {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(m & 0o7777));
        }
        if let Some(t) = mtime {
            let _ = f.set_modified(t);
        }
        Ok(())
    }

    fn make_dir(&self, t: &Path) -> Result<(), String> {
        fs::create_dir_all(t).map_err(|e| format!("{}: {e}", t.display()))
    }
}

pub fn extract(archive: &Path, cx: &ExtractCtx) -> Result<(), String> {
    let kind = kind_of(archive).ok_or(crate::i18n::t("Nepoznat format arhive"))?;
    match kind {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(BufReader::new(File::open(archive).map_err(err)?)).map_err(err)?;
            for i in 0..z.len() {
                let mut f = z.by_index(i).map_err(err)?;
                let Ok(name) = f.name().map(|n| n.to_string()) else { continue };
                let Some(path) = norm(&name) else { continue };
                let Some(t) = cx.target(&path) else { continue };
                if f.is_dir() {
                    cx.make_dir(&t)?;
                } else if f.is_symlink() {
                    let mut l = String::new();
                    f.read_to_string(&mut l).map_err(err)?;
                    if let Some(p) = t.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    let _ = fs::remove_file(&t);
                    let _ = std::os::unix::fs::symlink(l, &t);
                } else {
                    let mode = f.unix_mode();
                    let mt = f.last_modified().and_then(|d| dos_time(d.datepart(), d.timepart()));
                    cx.write_file(&t, &mut f, mode, mt)?;
                }
            }
        }
        k if is_tar(k) => {
            let mut a = tar::Archive::new(tar_reader(k, File::open(archive).map_err(err)?)?);
            for e in a.entries().map_err(err)? {
                let mut e = e.map_err(err)?;
                let Ok(p) = e.path() else { continue };
                let Some(path) = norm(&p.to_string_lossy()) else { continue };
                let Some(t) = cx.target(&path) else { continue };
                let h = e.header().clone();
                let et = h.entry_type();
                if et.is_dir() {
                    cx.make_dir(&t)?;
                } else if et.is_symlink() {
                    if let Ok(Some(l)) = e.link_name() {
                        if let Some(p) = t.parent() {
                            let _ = fs::create_dir_all(p);
                        }
                        let _ = fs::remove_file(&t);
                        let _ = std::os::unix::fs::symlink(l, &t);
                    }
                } else if et.is_file() || et == tar::EntryType::Continuous || et == tar::EntryType::GNUSparse {
                    let mt = h.mtime().ok().map(|s| UNIX_EPOCH + Duration::from_secs(s));
                    cx.write_file(&t, &mut e, h.mode().ok(), mt)?;
                }
            }
        }
        Kind::Gz | Kind::Bz2 | Kind::Xz | Kind::Zst => {
            let name = stem(archive);
            if let Some(t) = cx.target(&name) {
                let mut r = tar_reader(kind, File::open(archive).map_err(err)?)?;
                cx.write_file(&t, &mut r, None, fs::metadata(archive).and_then(|m| m.modified()).ok())?;
            }
        }
        Kind::SevenZ => {
            let mut r = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()).map_err(err)?;
            let mut res: Result<(), String> = Ok(());
            r.for_each_entries(|e, rd| {
                let Some(path) = norm(&e.name) else { return Ok(true) };
                let Some(t) = cx.target(&path) else {
                    // mora se pročitati da bi se išlo dalje kroz "solid" blok
                    io::copy(rd, &mut io::sink())?;
                    return Ok(true);
                };
                let r = if e.is_directory {
                    cx.make_dir(&t)
                } else {
                    let mt = if e.has_last_modified_date { Some(e.last_modified_date.into()) } else { None };
                    // unix prava su u gornjih 16 bita atributa (ako je 0x8000 postavljen)
                    let mode = (e.has_windows_attributes && e.windows_attributes & 0x8000 != 0)
                        .then(|| e.windows_attributes >> 16);
                    cx.write_file(&t, rd, mode, mt)
                };
                if let Err(x) = r {
                    res = Err(x);
                    return Ok(false);
                }
                Ok(true)
            })
            .map_err(err)?;
            res?;
        }
        Kind::Rar => {
            let mut a = unrar::Archive::new(archive).open_for_processing().map_err(err)?;
            while let Some(h) = a.read_header().map_err(err)? {
                let entry = h.entry();
                let target = norm(&entry.filename.to_string_lossy()).and_then(|p| cx.target(&p));
                a = match target {
                    None => h.skip().map_err(err)?,
                    Some(t) if entry.is_directory() => {
                        cx.make_dir(&t)?;
                        h.skip().map_err(err)?
                    }
                    Some(t) => {
                        if (cx.cancelled)() {
                            return Err(crate::i18n::t("Operacija je otkazana.").into());
                        }
                        if fs::symlink_metadata(&t).is_ok() {
                            if cx.skip_existing {
                                a = h.skip().map_err(err)?;
                                continue;
                            }
                            let _ = fs::remove_file(&t);
                        }
                        if let Some(p) = t.parent() {
                            fs::create_dir_all(p).map_err(err)?;
                        }
                        (cx.on_file)(&t.display().to_string());
                        let size = entry.unpacked_size;
                        let next = h.extract_to(&t).map_err(err)?;
                        (cx.on_bytes)(size);
                        next
                    }
                };
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

// ------------------------------------------------------------------ pakovanje

pub fn pack(
    sources: &[PathBuf],
    out: &Path,
    fmt: PackFormat,
    on_bytes: &dyn Fn(u64),
    on_file: &dyn Fn(&str),
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    // spisak (pravi put, ime u arhivi)
    let mut items: Vec<(PathBuf, String)> = Vec::new();
    fn walk(p: &Path, name: String, out: &mut Vec<(PathBuf, String)>) {
        out.push((p.to_path_buf(), name.clone()));
        if let Ok(m) = fs::symlink_metadata(p) {
            if m.is_dir() {
                if let Ok(rd) = fs::read_dir(p) {
                    let mut v: Vec<_> = rd.flatten().collect();
                    v.sort_by_key(|e| e.file_name());
                    for e in v {
                        walk(&e.path(), format!("{name}/{}", e.file_name().to_string_lossy()), out);
                    }
                }
            }
        }
    }
    for s in sources {
        let n = s.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        walk(s, n, &mut items);
    }

    let file = File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let res = (|| -> Result<(), String> {
        match fmt {
            PackFormat::Zip => {
                use zip::write::SimpleFileOptions;
                let mut z = zip::ZipWriter::new(BufWriter::new(file));
                for (p, name) in &items {
                    if cancelled() {
                        return Err(crate::i18n::t("Operacija je otkazana.").into());
                    }
                    let md = fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
                    use std::os::unix::fs::PermissionsExt;
                    let mut o = SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated)
                        .unix_permissions(md.permissions().mode() & 0o7777)
                        .large_file(md.len() > 0xffff_0000);
                    if let Ok(t) = md.modified() {
                        let (y, mo, d, h, mi, s) = to_local_parts(t);
                        if let Ok(dt) = zip::DateTime::from_date_and_time(
                            y.clamp(1980, 2107) as u16,
                            mo as u8,
                            d as u8,
                            h as u8,
                            mi as u8,
                            s.min(58) as u8,
                        ) {
                            o = o.last_modified_time(dt);
                        }
                    }
                    if md.file_type().is_symlink() {
                        let l = fs::read_link(p).map_err(err)?;
                        z.add_symlink(name.clone(), l.to_string_lossy().to_string(), o).map_err(err)?;
                    } else if md.is_dir() {
                        z.add_directory(format!("{name}/"), o).map_err(err)?;
                    } else if md.is_file() {
                        on_file(&p.display().to_string());
                        z.start_file(name.clone(), o).map_err(err)?;
                        copy_progress(p, &mut z, on_bytes, cancelled)?;
                    }
                }
                z.finish().map_err(err)?.flush().map_err(err)?;
            }
            _ => {
                let w: Box<dyn Write> = match fmt {
                    PackFormat::TarGz => Box::new(flate2::write::GzEncoder::new(BufWriter::new(file), flate2::Compression::default())),
                    PackFormat::TarXz => Box::new(xz2::write::XzEncoder::new(BufWriter::new(file), 6)),
                    PackFormat::TarZst => Box::new(zstd::stream::write::Encoder::new(BufWriter::new(file), 3).map_err(err)?.auto_finish()),
                    PackFormat::Zip => unreachable!(),
                };
                let mut b = tar::Builder::new(w);
                b.follow_symlinks(false);
                for (p, name) in &items {
                    if cancelled() {
                        return Err(crate::i18n::t("Operacija je otkazana.").into());
                    }
                    let md = fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
                    if md.is_file() {
                        on_file(&p.display().to_string());
                    }
                    b.append_path_with_name(p, name).map_err(|e| format!("{}: {e}", p.display()))?;
                    if md.is_file() {
                        on_bytes(md.len());
                    }
                }
                let mut w = b.into_inner().map_err(err)?;
                w.flush().map_err(err)?;
                drop(w);
            }
        }
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(out);
    }
    res
}

fn copy_progress(p: &Path, w: &mut dyn Write, on_bytes: &dyn Fn(u64), cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    let mut r = File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancelled() {
            return Err(crate::i18n::t("Operacija je otkazana.").into());
        }
        let n = r.read(&mut buf).map_err(|e| format!("{}: {e}", p.display()))?;
        if n == 0 {
            return Ok(());
        }
        w.write_all(&buf[..n]).map_err(err)?;
        on_bytes(n as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore] // traži test arhive na lokalnom disku
    fn roundtrip_all_formats() {
        let base = Path::new("/home/claude/demo/arh");
        for f in ["test.zip", "test.tar.gz", "test.tar.xz", "test.7z", "test.rar", "brojevi.txt.gz"] {
            let a = base.join(f);
            let l = list(&a).unwrap_or_else(|e| panic!("{f}: {e}"));
            println!("{f}: {} stavki: {:?}", l.len(), l.iter().map(|e| (&e.path, e.size, e.is_dir)).collect::<Vec<_>>());
            let out = PathBuf::from(format!("/tmp/xt/{f}"));
            let _ = fs::remove_dir_all(&out);
            fs::create_dir_all(&out).unwrap();
            let items = vec![String::new()];
            let cx = ExtractCtx { items: &items, base: "", dest: &out, skip_existing: false, on_bytes: &|_| {}, on_file: &|_| {}, cancelled: &|| false };
            extract(&a, &cx).unwrap_or_else(|e| panic!("{f}: {e}"));
            // samo podfolder, sa odsecanjem baze
            let out2 = PathBuf::from(format!("/tmp/xt2/{f}"));
            let _ = fs::remove_dir_all(&out2);
            fs::create_dir_all(&out2).unwrap();
            let items = vec!["projekat/podfolder".to_string(), "projekat/a.txt".to_string()];
            let cx = ExtractCtx { items: &items, base: "projekat", dest: &out2, skip_existing: false, on_bytes: &|_| {}, on_file: &|_| {}, cancelled: &|| false };
            extract(&a, &cx).unwrap();
        }
        for fmt in PackFormat::ALL {
            let out = PathBuf::from(format!("/tmp/xt/pack{}", fmt.ext()));
            pack(&[base.join("src/projekat")], &out, fmt, &|_| {}, &|_| {}, &|| false).unwrap();
            let l = list(&out).unwrap();
            println!("pack {}: {} stavki", fmt.ext(), l.len());
        }
    }
}
