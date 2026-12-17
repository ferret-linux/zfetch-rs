use crate::helpers::create_bar;

// Value in KiB of a /proc/meminfo line
fn meminfo_kib(content: &str, key: &str) -> Option<u64> {
    content.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':')?.split_whitespace().next()?.parse().ok())
}

// Memory usage bar, used and total (binary units, as the kernel reports them)
pub fn memory() -> Option<String> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    let total = meminfo_kib(&content, "MemTotal").filter(|&t| t > 0)?;
    let available = meminfo_kib(&content, "MemAvailable").unwrap_or(0).min(total);
    let used = total - available;
    let gib = |kib: u64| kib as f64 / 1_048_576.0;
    Some(format!(
        "{} {:.1}GiB/{:.1}GiB",
        create_bar(used as f64 * 100.0 / total as f64),
        gib(used),
        gib(total)
    ))
}

#[cfg(test)]
mod tests {
    use super::meminfo_kib;

    #[test]
    fn parse() {
        let m = "MemTotal:       32599048 kB\nMemFree:  1 kB\nMemAvailable:   18000000 kB\n";
        assert_eq!(meminfo_kib(m, "MemTotal"), Some(32_599_048));
        assert_eq!(meminfo_kib(m, "MemAvailable"), Some(18_000_000));
        assert_eq!(meminfo_kib(m, "Mem"), None);
    }
}
