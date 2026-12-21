use std::path::PathBuf;
use std::time::SystemTime;

pub fn human_size(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if b < 1024 {
        return format!("{b} B");
    }
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 100.0 {
        format!("{:.0} {}", v, U[i])
    } else {
        format!("{:.1} {}", v, U[i])
    }
}

pub fn format_time(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t).format("%d.%m.%Y  %H:%M").to_string()
}

pub use crate::platform::{disk_space, home, writable};

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// "~/x" -> "/home/korisnik/x"
pub fn expand(s: &str) -> PathBuf {
    let s = s.trim();
    if s == "~" {
        home()
    } else if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        home().join(rest)
    } else {
        PathBuf::from(s)
    }
}

/// Pokreće spoljni program bez čekanja (i bez zombi procesa).
pub fn spawn_detached(cmd: &mut std::process::Command) -> bool {
    use std::process::Stdio;
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

/// Novi privremeni folder samo za ovog korisnika.
pub fn temp_dir() -> std::io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let base = std::env::temp_dir().join(format!("dvopanel-{}", crate::platform::user_tag()));
    std::fs::create_dir_all(&base)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700));
    }
    let d = base.join(format!("{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

/// Briše privremene foldere ovog procesa (poziva se pri izlasku).
pub fn cleanup_temp() {
    let base = std::env::temp_dir().join(format!("dvopanel-{}", crate::platform::user_tag()));
    let pre = format!("{}-", std::process::id());
    if let Ok(rd) = std::fs::read_dir(&base) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(&pre) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// Poređenje imena sa šablonom: "*.rs", "foto?.jpg"; bez * i ? = sadrži (bez obzira na velika slova).
pub fn name_matches(name: &str, pattern: &str) -> bool {
    let n = name.to_lowercase();
    let p = pattern.trim().to_lowercase();
    if p.is_empty() {
        return true;
    }
    if !p.contains('*') && !p.contains('?') {
        return n.contains(&p);
    }
    fn m(n: &[char], p: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => m(n, &p[1..]) || (!n.is_empty() && m(&n[1..], p)),
            (Some('?'), Some(_)) => m(&n[1..], &p[1..]),
            (Some(a), Some(b)) if a == b => m(&n[1..], &p[1..]),
            _ => false,
        }
    }
    let n: Vec<char> = n.chars().collect();
    let p: Vec<char> = p.chars().collect();
    m(&n, &p)
}

/// Više šablona odvojenih sa ";" — dovoljno je da jedan odgovara.
pub fn name_matches_any(name: &str, patterns: &str) -> bool {
    let ps: Vec<&str> = patterns.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
    ps.is_empty() || ps.iter().any(|p| name_matches(name, p))
}
