use std::time::{SystemTime, UNIX_EPOCH};

// Birth time of the root filesystem's top directory, i.e. roughly when the OS was installed
fn root_birth_time() -> Option<i64> {
    let mut stx: libc::statx = unsafe { std::mem::zeroed() };
    // SAFETY: path is NUL-terminated and stx is a valid statx buffer
    let rc = unsafe {
        libc::syscall(
            libc::SYS_statx,
            libc::AT_FDCWD,
            c"/".as_ptr(),
            libc::AT_NO_AUTOMOUNT | libc::AT_SYMLINK_NOFOLLOW,
            libc::STATX_BTIME,
            &mut stx as *mut libc::statx,
        )
    };
    (rc == 0 && stx.stx_mask & libc::STATX_BTIME != 0 && stx.stx_btime.tv_sec > 0).then_some(stx.stx_btime.tv_sec)
}

// How long ago the OS was installed
pub fn os_age() -> Option<String> {
    let birth = root_birth_time()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(format_age((now - birth).max(0) as u64))
}

fn format_age(seconds: u64) -> String {
    const DAY: u64 = 86_400;
    let days = seconds / DAY;
    // Average month/year lengths keep long ages accurate
    let years = days * 100 / 36_525;
    let months = (days * 100 - years * 36_525) / 3_044;
    match (years, months, days) {
        (0, 0, 0) => "< 1d".into(),
        (0, 0, d) => format!("{d}d"),
        (0, m, _) => format!("{m}mo"),
        (y, 0, _) => format!("{y}y"),
        (y, m, _) => format!("{y}y {m}mo"),
    }
}

#[cfg(test)]
mod tests {
    use super::format_age;

    #[test]
    fn formats() {
        assert_eq!(format_age(3600), "< 1d");
        assert_eq!(format_age(12 * 86_400), "12d");
        assert_eq!(format_age(45 * 86_400), "1mo");
        assert_eq!(format_age(366 * 86_400), "1y");
        assert_eq!(format_age(800 * 86_400), "2y 2mo");
    }
}
