use crate::util::disk_space;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Drive {
    pub label: String,
    pub mount: PathBuf,
    pub free: u64,
    pub total: u64,
    pub removable: bool,
}

const FS_TYPES: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "f2fs",
    "iso9660", "udf", "zfs", "nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "hfsplus", "jfs",
    "bcachefs",
];

const SKIP_PREFIX: &[&str] = &[
    "/boot", "/snap", "/var", "/proc", "/sys", "/dev", "/tmp", "/usr", "/efi", "/run",
];

/// /proc/mounts kodira razmake i sl. kao \040
fn unescape(s: &str) -> PathBuf {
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

/// Indeks diska kome pripada putanja (najduži prefiks).
pub fn drive_of(drives: &[Drive], p: &Path) -> Option<usize> {
    drives
        .iter()
        .enumerate()
        .filter(|(_, d)| p.starts_with(&d.mount))
        .max_by_key(|(_, d)| d.mount.as_os_str().len())
        .map(|(i, _)| i)
}
