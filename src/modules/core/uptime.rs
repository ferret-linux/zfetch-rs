// Time since boot (CLOCK_BOOTTIME includes suspend, like /proc/uptime)
pub fn uptime() -> Option<String> {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    // SAFETY: ts is a valid timespec
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) } != 0 {
        return None;
    }
    Some(format_uptime(ts.tv_sec.max(0) as u64))
}

fn format_uptime(seconds: u64) -> String {
    let d = seconds / 86_400;
    let h = seconds % 86_400 / 3600;
    let m = seconds % 3600 / 60;
    match (d, h) {
        (0, 0) => format!("{m}m"),
        (0, _) => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::format_uptime;

    #[test]
    fn formats() {
        assert_eq!(format_uptime(59), "0m");
        assert_eq!(format_uptime(3 * 3600 + 120), "3h 2m");
        assert_eq!(format_uptime(26 * 3600 + 21 * 60), "1d 2h 21m");
    }
}
