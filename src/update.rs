//! Automatsko ažuriranje sa GitHub Releases.
//!
//! Jednom dnevno se proverava poslednja verzija. Ako je novija, korisnik dobija
//! dugme u naslovnoj traci; posle potvrde skida se novi program, proverava se
//! njegov SHA-256 i zamenjuje se postojeći (bez sudo, jer je u ~/.local/bin).

use crate::i18n::t;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const REPO: &str = "laza80/dvopanel";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(windows)]
pub const ASSET: &str = "dvopanel-x86_64-windows.exe";
#[cfg(not(windows))]
pub const ASSET: &str = "dvopanel-x86_64-linux";

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Downloading(String),
    Ready(String),
    Error(String),
}

#[derive(Clone)]
pub struct Updater {
    pub st: Arc<Mutex<State>>,
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        // sistemski sertifikati (kao browser), uključujući eventualni proxy firme
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// "1.10.2" -> (1, 10, 2)
fn parse(v: &str) -> (u32, u32, u32) {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    parse(remote) > parse(local)
}

/// Gde je program instaliran; None ako se ne sme ažurirati (razvojni build, druga arhitektura).
pub fn install_path() -> Option<PathBuf> {
    if !cfg!(target_arch = "x86_64") || std::env::var_os("DVOPANEL_NO_UPDATE").is_some() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    if exe.components().any(|c| c.as_os_str() == "target") {
        return None; // pokrenuto iz cargo build foldera
    }
    Some(exe)
}

impl Updater {
    pub fn new() -> Self {
        Updater { st: Arc::new(Mutex::new(State::Idle)) }
    }

    pub fn state(&self) -> State {
        self.st.lock().unwrap().clone()
    }

    pub fn check(&self, ctx: eframe::egui::Context) {
        if install_path().is_none() {
            return;
        }
        *self.st.lock().unwrap() = State::Checking;
        let st = self.st.clone();
        std::thread::spawn(move || {
            let r = latest(REPO);
            *st.lock().unwrap() = match r {
                Ok(v) if is_newer(&v, VERSION) => State::Available(v),
                Ok(_) => State::UpToDate,
                Err(_) => State::Idle, // bez mreže: ćutimo, probaćemo sledeći put
            };
            ctx.request_repaint();
        });
    }
}

/// Poslednja objavljena verzija (bez "v").
pub fn latest(repo: &str) -> Result<String, String> {
            (|| -> Result<String, String> {
                let url = format!("https://api.github.com/repos/{repo}/releases/latest");
                let body = agent()
                    .get(&url)
                    .header("User-Agent", "dvopanel")
                    .header("Accept", "application/vnd.github+json")
                    .call()
                    .map_err(|e| e.to_string())?
                    .body_mut()
                    .read_to_string()
                    .map_err(|e| e.to_string())?;
                parse_tag(&body)
            })()
}

/// Bez JSON biblioteke: traži "tag_name": "vX.Y.Z"
fn parse_tag(body: &str) -> Result<String, String> {
    let i = body.find("\"tag_name\"").ok_or("nema tag_name")?;
    let rest = &body[i + 10..];
    let rest = &rest[rest.find(':').ok_or("loš odgovor")? + 1..];
    let start = rest.find('"').ok_or("loš odgovor")? + 1;
    let end = rest[start..].find('"').ok_or("loš odgovor")? + start;
    Ok(rest[start..end].trim_start_matches('v').to_string())
}

impl Updater {
    pub fn download(&self, version: String, ctx: eframe::egui::Context) {
        let Some(exe) = install_path() else { return };
        *self.st.lock().unwrap() = State::Downloading(version.clone());
        let st = self.st.clone();
        std::thread::spawn(move || {
            let r = install(&version, &exe);
            *st.lock().unwrap() = match r {
                Ok(()) => State::Ready(version),
                Err(e) => State::Error(e),
            };
            ctx.request_repaint();
        });
    }
}

pub(crate) fn install(version: &str, exe: &PathBuf) -> Result<(), String> {
    let dir = exe.parent().ok_or(t("nepoznat folder programa"))?;
    if !crate::util::writable(dir) {
        return Err(tr!("Program je u „{}”, gde nemaš dozvolu za upis.\nAžuriraj komandom:\ncurl -fsSL https://raw.githubusercontent.com/{}/main/install.sh | sh", dir.display(), REPO));
    }
    let root = std::env::var("DVOPANEL_UPDATE_URL").unwrap_or_else(|_| format!("https://github.com/{REPO}/releases/download"));
    let base = format!("{root}/v{version}/{ASSET}");
    let a = agent();
    let expected = a
        .get(format!("{base}.sha256"))
        .header("User-Agent", "dvopanel")
        .call()
        .map_err(|e| tr!("Preuzimanje nije uspelo: {}", e))?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let expected = expected.split_whitespace().next().unwrap_or("").to_lowercase();

    let tmp = dir.join(".dvopanel.new");
    let mut resp = a
        .get(&base)
        .header("User-Agent", "dvopanel")
        .call()
        .map_err(|e| tr!("Preuzimanje nije uspelo: {}", e))?;
    let mut reader = resp.body_mut().as_reader();
    let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf).map_err(|e| tr!("Preuzimanje prekinuto: {}", e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    drop(f);
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != expected {
        let _ = fs::remove_file(&tmp);
        return Err(t("Preuzeti fajl nije ispravan (SHA-256 se ne poklapa). Ažuriranje je otkazano.").into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    // Windows ne dozvoljava prepisivanje pokrenutog programa, ali dozvoljava preimenovanje
    #[cfg(windows)]
    {
        let old = exe.with_extension("old.exe");
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old).map_err(|e| e.to_string())?;
    }
    // zamena pokrenutog programa je bezbedna na Linuxu (stari ostaje u memoriji)
    fs::rename(&tmp, exe).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(())
}

/// Pokreće novu verziju; stari prozor se zatim zatvara.
pub fn restart() -> bool {
    match std::env::current_exe() {
        // posle zamene current_exe može da ima sufiks " (deleted)"
        Ok(p) => {
            let p = PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)").to_string());
            crate::util::spawn_detached(&mut std::process::Command::new(p))
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::is_newer("0.10.0", "0.9.9"));
        assert!(super::is_newer("v1.0.0", "0.2.0"));
        assert!(!super::is_newer("0.2.0", "0.2.0"));
    }
    #[test]
    #[ignore]
    fn local_install() {
        let exe = std::path::PathBuf::from("/tmp/updtest/bin/dvopanel");
        super::install(&std::env::var("DVOPANEL_TEST_VER").unwrap_or("9.9.9".into()), &exe).unwrap();
        // pokvaren checksum mora da odbije
        unsafe { std::env::set_var("DVOPANEL_UPDATE_URL", "http://127.0.0.1:8765/bad") };
        assert!(super::install("9.9.9", &exe).is_err());
    }
    #[test]
    fn tag_parsing() {
        let body = r#"{"url":"x","html_url":"y","id":1,"tag_name": "v0.3.1","name":"Dvopanel 0.3.1"}"#;
        assert_eq!(super::parse_tag(body).unwrap(), "0.3.1");
        assert_eq!(super::parse_tag(r#"{"tag_name":"1.2.0"}"#).unwrap(), "1.2.0");
    }
}
