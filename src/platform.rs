//! Sve što se razlikuje između Linux-a i Windows-a, na jednom mestu.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const IS_WINDOWS: bool = cfg!(windows);

// ------------------------------------------------------------------ putanje i prava

/// Da li trenutni korisnik sme da piše u dati folder.
#[cfg(unix)]
pub fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes())
        .map(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 })
        .unwrap_or(false)
}

/// Na Windows-u se pravo upisa najpouzdanije proverava probom (npr. "Program Files").
#[cfg(windows)]
pub fn writable(p: &Path) -> bool {
    if !p.is_dir() {
        return false;
    }
    let probe = p.join(format!(".dvopanel-probe-{}", std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(e) => e.kind() == io::ErrorKind::AlreadyExists,
    }
}

/// (slobodno, ukupno) u bajtovima.
#[cfg(unix)]
pub fn disk_space(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut s) != 0 {
            return None;
        }
        let f = s.f_frsize as u64;
        Some((s.f_bavail as u64 * f, s.f_blocks as u64 * f))
    }
}

#[cfg(windows)]
pub fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn disk_space(p: &Path) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(p.as_os_str());
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then_some((avail, total))
}

pub fn home() -> PathBuf {
    let var = if IS_WINDOWS { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(if IS_WINDOWS { "C:\\" } else { "/" }))
}

/// Oznaka korisnika za privremene foldere.
pub fn user_tag() -> String {
    #[cfg(unix)]
    {
        unsafe { libc::getuid() }.to_string()
    }
    #[cfg(windows)]
    {
        std::env::var("USERNAME").unwrap_or_else(|_| "user".into())
    }
}

pub fn is_cross_device(e: &io::Error) -> bool {
    #[cfg(unix)]
    {
        e.raw_os_error() == Some(libc::EXDEV)
    }
    #[cfg(windows)]
    {
        e.raw_os_error() == Some(17) // ERROR_NOT_SAME_DEVICE
    }
}

pub fn make_symlink(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        // simbolički linkovi na Windows-u traže posebna prava; ako ne uspe, preskače se
        let abs = link.parent().map(|p| p.join(target)).unwrap_or_else(|| target.to_path_buf());
        if abs.is_dir() {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }
}

/// Unix prava fajla (na Windows-u izvedeno: 755 za foldere/programe, 644 za ostalo).
pub fn file_mode(md: &fs::Metadata, path: &Path) -> u32 {
    #[cfg(unix)]
    {
        let _ = path;
        use std::os::unix::fs::PermissionsExt;
        md.permissions().mode() & 0o7777
    }
    #[cfg(windows)]
    {
        if md.is_dir() || is_exec(md, path) { 0o755 } else { 0o644 }
    }
}

pub fn set_mode(f: &fs::File, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = f.set_permissions(fs::Permissions::from_mode(mode & 0o7777));
    }
    #[cfg(windows)]
    {
        let _ = (f, mode);
    }
}

pub fn is_exec(md: &fs::Metadata, path: &Path) -> bool {
    if md.is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        let _ = path;
        use std::os::unix::fs::PermissionsExt;
        md.permissions().mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        let _ = md;
        let e = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        matches!(e.as_str(), "exe" | "bat" | "cmd" | "ps1" | "msi" | "com")
    }
}

pub fn is_hidden(name: &str, md: Option<&fs::Metadata>) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if md.is_some_and(|m| m.file_attributes() & 0x2 != 0) {
            return true;
        }
    }
    #[cfg(unix)]
    let _ = md;
    name.starts_with('.')
}

// ------------------------------------------------------------------ spoljni programi

fn spawn(cmd: &mut Command) -> bool {
    crate::util::spawn_detached(cmd)
}

/// Otvara fajl podrazumevanim programom.
pub fn open_external(f: &Path) -> bool {
    #[cfg(windows)]
    {
        spawn(Command::new("explorer").arg(f))
    }
    #[cfg(not(windows))]
    {
        spawn(Command::new("xdg-open").arg(f))
    }
}

/// Otvara terminal u datom folderu.
pub fn open_terminal(dir: &Path) -> bool {
    #[cfg(windows)]
    {
        spawn(Command::new("wt").arg("-d").arg(dir))
            || spawn(Command::new("cmd").args(["/C", "start", "", "powershell", "-NoExit"]).current_dir(dir))
    }
    #[cfg(not(windows))]
    {
        spawn(Command::new("konsole").arg("--workdir").arg(dir).current_dir(dir))
            || spawn(Command::new("x-terminal-emulator").current_dir(dir))
            || spawn(Command::new("gnome-terminal").arg("--working-directory").arg(dir))
    }
}

// ------------------------------------------------------------------ zamućenje pozadine

/// Uključuje zamućenje iza providnog prozora: KWin (X11/XWayland) ili Windows acrylic.
pub fn enable_blur(handle: &impl raw_window_handle::HasWindowHandle) -> bool {
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::RawWindowHandle;
        let Ok(h) = handle.window_handle() else { return false };
        let win: u32 = match h.as_raw() {
            RawWindowHandle::Xlib(x) => x.window as u32,
            RawWindowHandle::Xcb(x) => x.window.get(),
            _ => return false,
        };
        kde_blur(win).is_ok()
    }
    #[cfg(windows)]
    {
        window_vibrancy::apply_acrylic(handle, Some((0, 0, 0, 0))).is_ok()
            || window_vibrancy::apply_blur(handle, Some((0, 0, 0, 0))).is_ok()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = handle;
        false
    }
}

#[cfg(target_os = "linux")]
fn kde_blur(win: u32) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode};
    use x11rb::wrapper::ConnectionExt as _;
    let (conn, _) = x11rb::connect(None)?;
    let atom = conn.intern_atom(false, b"_KDE_NET_WM_BLUR_BEHIND_REGION")?.reply()?.atom;
    // prazan region = ceo prozor
    conn.change_property32(PropMode::REPLACE, win, atom, AtomEnum::CARDINAL, &[])?;
    conn.flush()?;
    Ok(())
}

// ------------------------------------------------------------------ Windows: UAC

/// Pokreće ovaj program kao administrator (UAC) da izvrši operaciju opisanu u `job_file`.
/// Vraća Ok(kod izlaza) ili Err(true) ako je korisnik odbio.
#[cfg(windows)]
pub fn run_elevated(job_file: &Path, result_file: &Path) -> Result<u32, bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let exe = std::env::current_exe().map_err(|_| false)?;
    let params = format!("--elevated-job \"{}\" \"{}\"", job_file.display(), result_file.display());
    let verb = wide(std::ffi::OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let par = wide(std::ffi::OsStr::new(&params));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = par.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(GetLastError() == 1223); // ERROR_CANCELLED = korisnik je odbio
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}
