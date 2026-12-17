use std::io::Read;

use crate::helpers::{read_first_line, read_trimmed};

// The first CPU's entry of /proc/cpuinfo. Reading only the first chunk is ~15x faster than the
// whole file on many-core machines (the kernel formats every CPU, sampling frequencies).
fn cpuinfo_head() -> Option<String> {
    let mut f = std::fs::File::open("/proc/cpuinfo").ok()?;
    let mut buf = vec![0u8; 8192];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    String::from_utf8(buf).ok()
}

fn field<'a>(cpuinfo: &'a str, key: &str) -> Option<&'a str> {
    cpuinfo.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim()).filter(|v| !v.is_empty())
    })
}

// "AMD Ryzen 7 7840HS w/ Radeon 780M Graphics" -> "AMD Ryzen 7 7840HS"
// "Intel(R) Core(TM) i9-14900HX" -> "Intel Core i9-14900HX"
pub fn clean_cpu_name(raw: &str) -> String {
    let mut words = Vec::new();
    for w in raw.split_whitespace() {
        let lw = w.to_ascii_lowercase();
        // Integrated graphics or clock speed suffixes end the model name
        if matches!(lw.as_str(), "with" | "w/" | "@") {
            break;
        }
        let w = w.replace("(R)", "").replace("(r)", "").replace("(TM)", "").replace("(tm)", "");
        if w.is_empty() || matches!(lw.as_str(), "cpu" | "processor") || lw.ends_with("-core") {
            continue;
        }
        words.push(w);
    }
    words.join(" ")
}

fn model_name() -> Option<String> {
    let info = cpuinfo_head()?;
    if let Some(name) =
        field(&info, "model name").or_else(|| field(&info, "Model Name")).or_else(|| field(&info, "cpu model"))
    {
        return Some(clean_cpu_name(name));
    }
    // ARM boards often only expose the SoC/board name
    field(&info, "Hardware")
        .map(str::to_string)
        .or_else(|| read_trimmed("/proc/device-tree/model").map(|m| m.trim_end_matches('\0').to_string()))
        .or_else(|| field(&info, "uarch").map(str::to_string))
}

// CPU model, logical CPU count and max clock, e.g. "Intel Core i9-14900HX (32) @ 5.60GHz"
pub fn cpu() -> Option<String> {
    let model = model_name()?;
    // SAFETY: sysconf has no preconditions
    let threads = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    let mut out = model;
    if threads > 0 {
        out.push_str(&format!(" ({threads})"));
    }
    let max_khz = read_first_line("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .and_then(|s| s.trim().parse::<u64>().ok());
    if let Some(khz) = max_khz.filter(|&k| k > 0) {
        out.push_str(&format!(" @ {:.2}GHz", khz as f64 / 1e6));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::clean_cpu_name;

    #[test]
    fn names() {
        assert_eq!(clean_cpu_name("Intel(R) Core(TM) i9-14900HX"), "Intel Core i9-14900HX");
        assert_eq!(clean_cpu_name("AMD Ryzen 9 7950X 16-Core Processor"), "AMD Ryzen 9 7950X");
        assert_eq!(clean_cpu_name("AMD Ryzen 7 7840HS w/ Radeon 780M Graphics"), "AMD Ryzen 7 7840HS");
        assert_eq!(clean_cpu_name("Intel(R) Core(TM) i7-8700 CPU @ 3.20GHz"), "Intel Core i7-8700");
        assert_eq!(clean_cpu_name("Intel(R) Core(TM) Ultra 7 155H"), "Intel Core Ultra 7 155H");
    }
}
