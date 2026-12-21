// Upisuje datum builda i git commit u program (prikazuje se u "O programu").
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    // datum iz broja dana (UTC), bez spoljnih biblioteka
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    println!(
        "cargo:rustc-env=DVOPANEL_BUILD_DATE={:04}-{:02}-{:02} {:02}:{:02} UTC",
        y,
        m,
        d,
        rem / 3600,
        rem % 3600 / 60
    );
    let commit = Command::new("git")
        .args(["rev-parse", "--short=10", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=DVOPANEL_COMMIT={commit}");

    // Windows: ikonica i opis u .exe fajlu
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/dvopanel.ico");
        res.set("ProductName", "Dvopanel");
        res.set("FileDescription", "Dvopanel - two-panel file manager");
        res.set("LegalCopyright", "Unlicense (public domain)");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Windows resursi nisu ugrađeni: {e}");
        }
    }
}
