// Shared helpers: subprocesses with timeouts, small file reads, bars, nerd-font state.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::Duration;

use crate::configloader::NerdFontSetting;

// Default timeout for helper subprocesses: a fetch tool must never hang.
pub const COMMAND_TIMEOUT: Duration = Duration::from_millis(1500);

// Run a command with stdin closed, stderr discarded and a timeout; return its stdout.
// Exit status is ignored (several tools exit non-zero with valid output); callers that care
// can check the output itself. Returns None if the program is missing or timed out.
pub fn command_output(program: &str, args: &[&str], timeout: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });

    match rx.recv_timeout(timeout) {
        Ok(buf) => {
            let _ = child.wait();
            Some(buf)
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    }
}

// Like `command_output`, but as trimmed UTF-8 text; None when empty.
pub fn command_text(program: &str, args: &[&str]) -> Option<String> {
    let out = command_output(program, args, COMMAND_TIMEOUT)?;
    let s = String::from_utf8_lossy(&out).trim().to_string();
    (!s.is_empty()).then_some(s)
}

// Read the first line of a file (without the line ending)
pub fn read_first_line(path: impl AsRef<std::path::Path>) -> Option<String> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?).read_line(&mut line).ok()?;
    let trimmed_len = line.trim_end_matches(['\n', '\r']).len();
    line.truncate(trimmed_len);
    Some(line)
}

// Read a small sysfs/procfs value, trimmed
pub fn read_trimmed(path: impl AsRef<std::path::Path>) -> Option<String> {
    let s = std::fs::read_to_string(path).ok()?;
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

// Capitalize the first letter of a string
pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().chain(c).collect(),
    }
}

// ---- Nerd font icons ----

// 0 = auto, 1 = force on, 2 = force off
static NERD_FONT_OVERRIDE: AtomicU8 = AtomicU8::new(0);

pub fn set_nerd_font_override(setting: NerdFontSetting) {
    let v = match setting {
        NerdFontSetting::Auto => 0,
        NerdFontSetting::ForceOn => 1,
        NerdFontSetting::ForceOff => 2,
    };
    NERD_FONT_OVERRIDE.store(v, Ordering::Relaxed);
}

// Whether to use nerd font glyphs
pub fn nerd_fonts() -> bool {
    match NERD_FONT_OVERRIDE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            static AUTO: OnceLock<bool> = OnceLock::new();
            *AUTO.get_or_init(|| {
                // These terminals bundle the nerd font symbols, whatever the configured font
                let term = crate::modules::userspace::terminal();
                matches!(term, "Ghostty" | "WezTerm" | "Kitty")
                    || crate::modules::font::is_nerd_font(crate::modules::font::terminal_font())
            })
        }
    }
}

// Pick the nerd glyph or the plain fallback
pub fn icon(nerd: &'static str, plain: &'static str) -> &'static str {
    if nerd_fonts() { nerd } else { plain }
}

// ---- Usage bars ----

fn filled_blocks(usage_percent: f64) -> usize {
    ((usage_percent / 10.0).round().max(0.0) as usize).min(10)
}

// 10-segment bar drawn with nerd font progress glyphs
pub fn create_bar_pretty(usage_percent: f64) -> String {
    let filled = filled_blocks(usage_percent);
    let mut bar = String::with_capacity(40);
    for i in 0..10 {
        let full = i < filled;
        bar.push(match (i, full) {
            (0, true) => '\u{ee03}',
            (0, false) => '\u{ee00}',
            (9, true) => '\u{ee05}',
            (9, false) => '\u{ee02}',
            (_, true) => '\u{ee04}',
            (_, false) => '\u{ee01}',
        });
    }
    bar
}

// 10-segment bar drawn with plain Unicode
// Whether `value` starts with a bar from create_bar (used to line bars up across rows)
pub fn starts_with_bar(value: &str) -> bool {
    value.chars().next().is_some_and(|c| ('\u{ee00}'..='\u{ee05}').contains(&c) || c == '🬋' || c == '═')
}

pub fn create_bar_ascii(usage_percent: f64) -> String {
    let filled = filled_blocks(usage_percent);
    let mut bar = "🬋".repeat(filled);
    bar.push_str(&"═".repeat(10 - filled));
    bar
}

// Usage bar in the style matching the font
pub fn create_bar(usage_percent: f64) -> String {
    if nerd_fonts() { create_bar_pretty(usage_percent) } else { create_bar_ascii(usage_percent) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars() {
        assert_eq!(create_bar_pretty(0.0).chars().count(), 10);
        assert_eq!(
            create_bar_pretty(100.0),
            "\u{ee03}\u{ee04}\u{ee04}\u{ee04}\u{ee04}\u{ee04}\u{ee04}\u{ee04}\u{ee04}\u{ee05}"
        );
        assert_eq!(
            create_bar_pretty(0.0),
            "\u{ee00}\u{ee01}\u{ee01}\u{ee01}\u{ee01}\u{ee01}\u{ee01}\u{ee01}\u{ee01}\u{ee02}"
        );
        assert_eq!(create_bar_ascii(50.0), "🬋🬋🬋🬋🬋═════");
        assert_eq!(create_bar_ascii(250.0).chars().count(), 10);
        assert_eq!(create_bar_ascii(-5.0), "══════════");
    }

    #[test]
    fn capitalize_works() {
        assert_eq!(capitalize("zsh"), "Zsh");
        assert_eq!(capitalize(""), "");
        assert_eq!(capitalize("éa"), "Éa");
    }

    #[test]
    fn command_timeout_and_missing() {
        assert!(command_output("definitely-not-a-real-binary-zf", &[], COMMAND_TIMEOUT).is_none());
        let t = std::time::Instant::now();
        assert!(command_output("sleep", &["5"], Duration::from_millis(100)).is_none());
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(command_output("echo", &["hi"], COMMAND_TIMEOUT).unwrap(), b"hi\n");
    }
}
