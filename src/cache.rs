// Persistent cache for values that are expensive to detect (subprocesses, big /proc reads).
//
// Everything lives in one file, `$XDG_CACHE_HOME/zfetch/cache`, read once per run and written
// at most once (atomically) at exit. Each entry carries a fingerprint describing the state it
// was computed from (boot id, a file's mtime, ...); an entry is only used while its fingerprint
// still matches, so there is no arbitrary TTL and nothing goes stale.
//
// File format, one entry per line: `key \t fingerprint \t value` (tabs/newlines are escaped).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static FORCE_REFRESH: AtomicBool = AtomicBool::new(false);

struct Store {
    entries: HashMap<String, (String, String)>,
    dirty: bool,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

pub fn set_force_refresh(value: bool) {
    FORCE_REFRESH.store(value, Ordering::Relaxed);
}

fn cache_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("zfetch").join("cache"))
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse(content: &str) -> HashMap<String, (String, String)> {
    content
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let key = unescape(parts.next()?);
            let fingerprint = unescape(parts.next()?);
            let value = unescape(parts.next()?);
            Some((key, (fingerprint, value)))
        })
        .collect()
}

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| {
        let entries = if FORCE_REFRESH.load(Ordering::Relaxed) {
            HashMap::new()
        } else {
            cache_file()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|c| parse(&c))
                .unwrap_or_default()
        };
        Mutex::new(Store { entries, dirty: false })
    })
}

fn lock() -> std::sync::MutexGuard<'static, Store> {
    store().lock().unwrap_or_else(|e| e.into_inner())
}

// Cached value for `key`, if it was stored with the same fingerprint.
pub fn get(key: &str, fingerprint: &str) -> Option<String> {
    let store = lock();
    match store.entries.get(key) {
        Some((fp, value)) if fp == fingerprint => Some(value.clone()),
        _ => None,
    }
}

// Store a value. Persisted by `flush()`.
pub fn put(key: &str, fingerprint: &str, value: &str) {
    let mut store = lock();
    if store.entries.get(key).is_some_and(|(fp, v)| fp == fingerprint && v == value) {
        return;
    }
    store.entries.insert(key.to_string(), (fingerprint.to_string(), value.to_string()));
    store.dirty = true;
}

// Return the cached value or compute, store and return it.
// `None` results (detection failed) are never cached, so failures are retried next run.
pub fn get_or_compute(key: &str, fingerprint: &str, compute: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(v) = get(key, fingerprint) {
        return Some(v);
    }
    let value = compute()?;
    put(key, fingerprint, &value);
    Some(value)
}

// Write the cache back if anything changed. Atomic: write a temp file, then rename.
pub fn flush() {
    let Some(store) = STORE.get() else { return };
    let store = store.lock().unwrap_or_else(|e| e.into_inner());
    if !store.dirty {
        return;
    }
    let Some(path) = cache_file() else { return };
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }

    let mut keys: Vec<_> = store.entries.keys().collect();
    keys.sort();
    let mut out = String::new();
    for key in keys {
        let (fp, value) = &store.entries[key];
        out.push_str(&escape(key));
        out.push('\t');
        out.push_str(&escape(fp));
        out.push('\t');
        out.push_str(&escape(value));
        out.push('\n');
    }

    let tmp = dir.join(format!(".cache.{}", std::process::id()));
    if std::fs::write(&tmp, out).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

// Fingerprint that changes on every boot (hardware/driver state may change across reboots).
pub fn boot_id() -> &'static str {
    static BOOT_ID: OnceLock<String> = OnceLock::new();
    BOOT_ID.get_or_init(|| {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    })
}

// Fingerprint for a file: its mtime (ns) and size, or "-" if it doesn't exist.
pub fn file_fingerprint(path: &std::path::Path) -> String {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata(path) {
        Ok(m) => format!("{}.{}:{}", m.mtime(), m.mtime_nsec(), m.size()),
        Err(_) => "-".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_roundtrip() {
        for s in ["plain", "tab\there", "new\nline", "back\\slash\\t"] {
            assert_eq!(unescape(&escape(s)), s);
        }
    }

    #[test]
    fn parse_lines() {
        let m = parse("a\tfp\tvalue one\nbad line\nb\t\tx\\ty\n");
        assert_eq!(m["a"], ("fp".to_string(), "value one".to_string()));
        assert_eq!(m["b"], (String::new(), "x\ty".to_string()));
        assert_eq!(m.len(), 2);
    }
}
