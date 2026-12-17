use std::collections::HashSet;
use std::ffi::CString;

use crate::helpers::create_bar;

// Filesystems that never hold user data (images, pseudo filesystems)
const SKIP_FSTYPES: &[&str] = &["squashfs", "iso9660", "udf", "erofs", "overlay", "tmpfs", "devtmpfs", "ramfs"];

// /proc/mounts escapes space, tab, newline and backslash as octal (\040 ...)
fn unescape_mount(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1..i + 4).is_some_and(|o| o.iter().all(|c| (b'0'..=b'7').contains(c))) {
            out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// (fsid, total bytes, used bytes)
fn fs_stats(path: &str) -> Option<(u64, u64, u64)> {
    let c_path = CString::new(path).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: valid NUL-terminated path and statvfs buffer
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let bs = st.f_frsize as u64;
    let total = st.f_blocks as u64 * bs;
    let used = (st.f_blocks as u64).saturating_sub(st.f_bfree as u64) * bs;
    Some((st.f_fsid as u64, total, used))
}

// Decimal size with a unit that keeps it short: "535GB", "1.9TB"
pub fn format_size(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb >= 999.5 {
        let tb = gb / 1000.0;
        if tb >= 9.95 || (tb - tb.round()).abs() < 0.05 { format!("{:.0}TB", tb) } else { format!("{:.1}TB", tb) }
    } else {
        format!("{:.0}GB", gb)
    }
}

// Combined usage of all mounted block-device filesystems, each counted once
pub fn storage() -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    let mut seen = HashSet::new();
    let (mut total, mut used) = (0u64, 0u64);

    for line in mounts.lines() {
        let mut f = line.split(' ');
        let (Some(dev), Some(mnt), Some(fstype)) = (f.next(), f.next(), f.next()) else { continue };
        if !dev.starts_with("/dev/") || dev.starts_with("/dev/loop") || SKIP_FSTYPES.contains(&fstype) {
            continue;
        }
        // The same filesystem mounted several times (bind mounts, btrfs subvolumes) shares a fsid/device
        if !seen.insert(dev.to_string()) {
            continue;
        }
        if let Some((fsid, t, u)) = fs_stats(&unescape_mount(mnt)) {
            if t > 0 && seen.insert(format!("fsid:{fsid}")) {
                total += t;
                used += u;
            }
        }
    }

    (total > 0).then(|| {
        format!("{} {}/{}", create_bar(used as f64 * 100.0 / total as f64), format_size(used), format_size(total))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescape() {
        assert_eq!(unescape_mount("/mnt/My\\040Disk"), "/mnt/My Disk");
        assert_eq!(unescape_mount("/plain"), "/plain");
        assert_eq!(unescape_mount("/a\\134b"), "/a\\b");
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(535_000_000_000), "535GB");
        assert_eq!(format_size(2_000_398_934_016), "2TB");
        assert_eq!(format_size(1_920_000_000_000), "1.9TB");
        assert_eq!(format_size(12_400_000_000_000), "12TB");
    }
}
