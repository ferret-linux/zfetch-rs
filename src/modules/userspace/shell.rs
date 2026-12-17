use std::path::{Path, PathBuf};

use crate::cache;
use crate::helpers::{COMMAND_TIMEOUT, capitalize, command_output};

use super::terminal::process_info;

// Shells that don't understand `--version` (running them with it could even start a shell)
const NO_VERSION_FLAG: &[&str] = &["sh", "dash", "csh", "rc", "es", "ksh", "pdksh", "oksh", "loksh"];

fn display_name(name: &str) -> String {
    match name {
        "nu" => "Nushell".into(),
        "pwsh" => "PowerShell".into(),
        "xonsh" => "Xonsh".into(),
        _ => capitalize(name),
    }
}

// Extract a version number like "5.2.26" from `--version` output
fn parse_version(output: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(output).ok()?;
    let first_line = text.lines().find(|l| !l.trim().is_empty())?;
    first_line
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| w.trim_start_matches(['v', 'V']))
        .find(|w| w.as_bytes().first().is_some_and(u8::is_ascii_digit) && w.contains('.'))
        .map(|v| {
            // "5.2.26(1)-release" -> "5.2.26"
            let end = v.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(v.len());
            v[..end].trim_end_matches('.').to_string()
        })
}

fn version(name: &str, exe: &Path) -> Option<String> {
    if NO_VERSION_FLAG.contains(&name) {
        return None;
    }
    let key = format!("shell:{}", exe.display());
    cache::get_or_compute(&key, &cache::file_fingerprint(exe), || {
        let out = command_output(exe.to_str()?, &["--version"], COMMAND_TIMEOUT)?;
        parse_version(&out)
    })
}

// The shell zfetch was run from (falls back to the login shell), with its version
pub fn shell() -> String {
    let (name, exe) = match &process_info().shell {
        Some((name, exe)) => (name.clone(), exe.clone()),
        None => {
            let Some(path) = std::env::var_os("SHELL").map(PathBuf::from) else {
                return "unknown".into();
            };
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
                return "unknown".into();
            };
            (name, path)
        }
    };

    match version(&name, &exe) {
        Some(v) => format!("{} {}", display_name(&name), v),
        None => display_name(&name),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_version;

    #[test]
    fn versions() {
        assert_eq!(
            parse_version(b"GNU bash, version 5.2.26(1)-release (x86_64-pc-linux-gnu)\n").as_deref(),
            Some("5.2.26")
        );
        assert_eq!(parse_version(b"zsh 5.9 (x86_64-pc-linux-gnu)\n").as_deref(), Some("5.9"));
        assert_eq!(parse_version(b"fish, version 4.0.2\n").as_deref(), Some("4.0.2"));
        assert_eq!(parse_version(b"0.101.0\n").as_deref(), Some("0.101.0"));
        assert_eq!(
            parse_version(b"tcsh 6.24.13 (Astron) 2024-06-12 (x86_64-unknown-linux)\n").as_deref(),
            Some("6.24.13")
        );
        assert_eq!(parse_version(b"PowerShell 7.4.6\n").as_deref(), Some("7.4.6"));
        assert_eq!(parse_version(b"no version here\n"), None);
    }
}
