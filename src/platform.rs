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

/// Kao set_mode, ali vraća grešku.
pub fn try_set_mode(f: &fs::File, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(mode & 0o7777))
    }
    #[cfg(windows)]
    {
        let _ = (f, mode);
        Ok(())
    }
}

/// Da li je trenutni korisnik vlasnik fajla (samo vlasnik sme da menja prava).
pub fn owns(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = unsafe { libc::geteuid() };
        uid == 0 || fs::metadata(p).is_ok_and(|m| m.uid() == uid)
    }
    #[cfg(windows)]
    {
        let _ = p;
        true
    }
}

/// Da li fajl izgleda kao program (Linux: ELF ili skripta sa #!).
pub fn looks_like_program(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut b = [0u8; 4];
        let n = fs::File::open(p).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
        (n == 4 && &b == b"\x7fELF") || (n >= 2 && &b[..2] == b"#!")
    }
    #[cfg(windows)]
    {
        let _ = p;
        false
    }
}

/// Pokreće program direktno (radni folder = folder programa).
pub fn run_program(p: &Path) -> bool {
    let mut c = Command::new(p);
    if let Some(d) = p.parent() {
        c.current_dir(d);
    }
    spawn(&mut c)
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

/// Uključuje zamućenje iza providnog prozora:
/// KWin na Wayland-u (org_kde_kwin_blur), KWin na X11 (_KDE_NET_WM_BLUR_BEHIND_REGION) ili Windows acrylic.
pub fn enable_blur<H>(handle: &H) -> bool
where
    H: raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle,
{
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
        let Ok(h) = handle.window_handle() else { return false };
        match h.as_raw() {
            RawWindowHandle::Xlib(x) => kde_blur_x11(x.window as u32).is_ok(),
            RawWindowHandle::Xcb(x) => kde_blur_x11(x.window.get()).is_ok(),
            RawWindowHandle::Wayland(w) => {
                let Ok(d) = handle.display_handle() else { return false };
                match d.as_raw() {
                    RawDisplayHandle::Wayland(d) => wl_blur::enable(d.display.as_ptr(), w.surface.as_ptr()).is_ok(),
                    _ => false,
                }
            }
            _ => false,
        }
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
fn kde_blur_x11(win: u32) -> Result<(), Box<dyn std::error::Error>> {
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

/// KWin zamućenje za Wayland prozor, preko KDE protokola (isto kao Konsole, Dolphin…).
#[cfg(target_os = "linux")]
mod wl_blur {
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols_plasma::blur::client::{org_kde_kwin_blur::OrgKdeKwinBlur, org_kde_kwin_blur_manager::OrgKdeKwinBlurManager};

    struct State;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<OrgKdeKwinBlurManager, ()> for State {
        fn event(_: &mut Self, _: &OrgKdeKwinBlurManager, _: <OrgKdeKwinBlurManager as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<OrgKdeKwinBlur, ()> for State {
        fn event(_: &mut Self, _: &OrgKdeKwinBlur, _: <OrgKdeKwinBlur as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }

    pub fn enable(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void) -> Result<(), Box<dyn std::error::Error>> {
        // Safety: pokazivači dolaze od winit-a i važe dok prozor postoji
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let conn = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let mgr: OrgKdeKwinBlurManager = globals.bind(&qh, 1..=1, ())?;
        let sid = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.cast())? };
        let surface = WlSurface::from_id(&conn, sid)?;
        let blur = mgr.create(&surface, &qh, ());
        blur.set_region(None); // ceo prozor
        blur.commit(); // primenjuje se uz sledeći commit površine (sledeći frejm)
        queue.roundtrip(&mut State)?;
        // objekti moraju da žive koliko i prozor
        std::mem::forget((blur, mgr, queue, conn));
        Ok(())
    }
}

// ------------------------------------------------------------------ KDE jačina zamućenja

/// Pokreće prvi dostupan program iz liste (npr. kreadconfig6 pa kreadconfig5) i vraća izlaz.
#[cfg(target_os = "linux")]
fn run_first(cmds: &[&str], args: &[&str]) -> Option<String> {
    cmds.iter().find_map(|c| {
        Command::new(c)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    })
}

#[cfg(target_os = "linux")]
fn kwin_dbus(method: &str, arg: &str) -> Option<String> {
    let out = Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--dest=org.kde.KWin",
            "/Effects",
            &format!("org.kde.kwin.Effects.{method}"),
            &format!("string:{arg}"),
        ])
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

/// Stanje KDE efekta zamućenja: (uključen, jačina 1–15). None ako nismo u KDE-u.
pub fn kde_blur_state() -> Option<(bool, u8)> {
    #[cfg(target_os = "linux")]
    {
        let loaded = kwin_dbus("isEffectLoaded", "blur")?.contains("boolean true");
        let strength = run_first(
            &["kreadconfig6", "kreadconfig5"],
            &["--file", "kwinrc", "--group", "Effect-blur", "--key", "BlurStrength", "--default", "5"],
        )
        .and_then(|s| s.parse().ok())
        .unwrap_or(5u8)
        .clamp(1, 15);
        Some((loaded, strength))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Uključuje/isključuje KDE efekat zamućenja (sistemski, kao u Podešavanjima sistema).
pub fn kde_set_blur_enabled(on: bool) {
    #[cfg(target_os = "linux")]
    {
        let v = if on { "true" } else { "false" };
        let _ = run_first(&["kwriteconfig6", "kwriteconfig5"], &["--file", "kwinrc", "--group", "Plugins", "--key", "blurEnabled", v]);
        let _ = kwin_dbus(if on { "loadEffect" } else { "unloadEffect" }, "blur");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = on;
}

/// Jačina KDE zamućenja 1–15 (sistemsko podešavanje, važi za sve prozore sa zamućenjem).
pub fn kde_set_blur_strength(n: u8) {
    #[cfg(target_os = "linux")]
    {
        let n = n.clamp(1, 15).to_string();
        let _ = run_first(&["kwriteconfig6", "kwriteconfig5"], &["--file", "kwinrc", "--group", "Effect-blur", "--key", "BlurStrength", &n]);
        let _ = kwin_dbus("reconfigureEffect", "blur");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = n;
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
