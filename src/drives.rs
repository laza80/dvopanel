use crate::util::disk_space;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Drive {
    pub label: String,
    pub mount: PathBuf,
    pub free: u64,
    pub total: u64,
    pub removable: bool,
}

#[cfg(unix)]
const FS_TYPES: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "f2fs",
    "iso9660", "udf", "zfs", "nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "hfsplus", "jfs",
    "bcachefs",
];

#[cfg(unix)]
const SKIP_PREFIX: &[&str] = &[
    "/boot", "/snap", "/var", "/proc", "/sys", "/dev", "/tmp", "/usr", "/efi", "/run",
];

#[cfg(unix)]
/// /proc/mounts kodira razmake i sl. kao \040
fn unescape(s: &str) -> PathBuf {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 4 <= b.len()
            && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c))
        {
            let v = (b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0');
            out.push(v);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    PathBuf::from(OsString::from_vec(out))
}

#[cfg(unix)]
pub fn list() -> Vec<Drive> {
    let txt = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut v: Vec<Drive> = Vec::new();
    for line in txt.lines() {
        let mut it = line.split_whitespace();
        let _dev = it.next();
        let (Some(mp), Some(fst)) = (it.next(), it.next()) else {
            continue;
        };
        if !FS_TYPES.contains(&fst) {
            continue;
        }
        let mount = unescape(mp);
        let ms = mount.to_string_lossy().to_string();
        let removable = ms.starts_with("/media/") || ms.starts_with("/run/media/");
        if !removable
            && ms != "/"
            && SKIP_PREFIX
                .iter()
                .any(|s| ms == *s || ms.starts_with(&format!("{s}/")))
        {
            continue;
        }
        if v.iter().any(|d| d.mount == mount) {
            continue;
        }
        let label = if ms == "/" {
            "/".to_string()
        } else {
            mount
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(ms.clone())
        };
        let (free, total) = disk_space(&mount).unwrap_or((0, 0));
        v.push(Drive {
            label,
            mount,
            free,
            total,
            removable,
        });
    }
    v.sort_by(|a, b| {
        let ka = (a.mount != Path::new("/"), a.removable, a.mount.clone());
        let kb = (b.mount != Path::new("/"), b.removable, b.mount.clone());
        ka.cmp(&kb)
    });
    v
}

/// Windows: slova diskova (C:, D:, …).
#[cfg(windows)]
pub fn list() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    let mut v = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = PathBuf::from(format!("{letter}:\\"));
        let w = crate::platform::wide(root.as_os_str());
        let ty = unsafe { GetDriveTypeW(w.as_ptr()) };
        if ty < 2 {
            continue; // nepoznat ili nepostojeći
        }
        let (free, total) = if ty == 5 { (0, 0) } else { disk_space(&root).unwrap_or((0, 0)) };
        v.push(Drive { label: format!("{letter}:"), mount: root, free, total, removable: ty == 2 || ty == 5 });
    }
    v
}

/// Indeks diska kome pripada putanja (najduži prefiks).
pub fn drive_of(drives: &[Drive], p: &Path) -> Option<usize> {
    drives
        .iter()
        .enumerate()
        .filter(|(_, d)| p.starts_with(&d.mount))
        .max_by_key(|(_, d)| d.mount.as_os_str().len())
        .map(|(i, _)| i)
}
