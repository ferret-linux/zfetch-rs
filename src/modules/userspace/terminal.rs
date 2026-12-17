// Terminal and shell detection by walking zfetch's ancestor processes.
//
// Environment variables leak into child processes (kitty started from ghostty still has
// GHOSTTY_RESOURCES_DIR), so the process tree is the primary source and env vars are only a
// fallback, e.g. inside tmux or over ssh where the terminal is not an ancestor.

use std::env;
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct ProcessInfo {
    // The interactive shell zfetch was started from: (display name, executable)
    pub shell: Option<(String, PathBuf)>,
    // The terminal emulator, pretty-printed
    pub terminal: Option<&'static str>,
}

const SHELLS: &[&str] = &[
    "bash", "zsh", "fish", "sh", "dash", "ksh", "mksh", "oksh", "loksh", "pdksh", "tcsh", "csh", "nu", "elvish",
    "xonsh", "ion", "pwsh", "oil", "osh", "ysh", "murex", "brush", "yash", "rc", "es",
];

// comm (max 15 chars, as the kernel truncates it) -> display name
fn terminal_name(comm: &str) -> Option<&'static str> {
    Some(match comm {
        "ghostty" => "Ghostty",
        "kitty" => "Kitty",
        "alacritty" => "Alacritty",
        "foot" | "footclient" => "Foot",
        "wezterm-gui" | "wezterm" => "WezTerm",
        "konsole" => "Konsole",
        "gnome-terminal-" | "gnome-terminal" => "GNOME Terminal",
        "kgx" => "GNOME Console",
        "ptyxis-agent" | "ptyxis" => "Ptyxis",
        "xterm" => "XTerm",
        "urxvt" | "urxvtd" | "rxvt" => "URxvt",
        "st" => "st",
        "tilix" => "Tilix",
        "terminator" => "Terminator",
        "xfce4-terminal" => "Xfce Terminal",
        "lxterminal" => "LXTerminal",
        "qterminal" => "QTerminal",
        "mate-terminal" => "MATE Terminal",
        "deepin-terminal" => "Deepin Terminal",
        "cosmic-term" => "COSMIC Terminal",
        "rio" => "Rio",
        "warp" | "warp-terminal" => "Warp",
        "contour" => "Contour",
        "wayst" => "Wayst",
        "sakura" => "Sakura",
        "termite" => "Termite",
        "blackbox" => "Black Box",
        "tabby" => "Tabby",
        "hyper" => "Hyper",
        "wave" | "waveterm" => "Wave",
        "cool-retro-term" => "Cool Retro Term",
        "code" | "code-oss" | "codium" | "vscodium" => "VS Code",
        "zed" | "zed-editor" => "Zed",
        "zellij" => "Zellij",
        "tmux: server" | "tmux" => "tmux",
        "screen" => "Screen",
        "sshd" | "sshd-session" => "SSH",
        _ => return None,
    })
}

// Fallback from well-known environment variables
fn terminal_from_env() -> Option<&'static str> {
    let has = |k: &str| env::var_os(k).is_some();
    if has("GHOSTTY_RESOURCES_DIR") {
        return Some("Ghostty");
    }
    if has("KITTY_PID") || has("KITTY_WINDOW_ID") {
        return Some("Kitty");
    }
    if has("WEZTERM_PANE") {
        return Some("WezTerm");
    }
    if has("ALACRITTY_WINDOW_ID") || has("ALACRITTY_SOCKET") {
        return Some("Alacritty");
    }
    if has("KONSOLE_VERSION") {
        return Some("Konsole");
    }
    if has("PTYXIS_VERSION") {
        return Some("Ptyxis");
    }
    if has("GNOME_TERMINAL_SCREEN") {
        return Some("GNOME Terminal");
    }
    match env::var("TERM_PROGRAM").ok()?.as_str() {
        "kgx" => Some("GNOME Console"),
        "vscode" => Some("VS Code"),
        "WarpTerminal" => Some("Warp"),
        "rio" => Some("Rio"),
        "zed" => Some("Zed"),
        "WezTerm" => Some("WezTerm"),
        "ghostty" => Some("Ghostty"),
        "tmux" => Some("tmux"),
        _ => None,
    }
}

// Parse `/proc/<pid>/stat` into (comm, ppid). comm may contain spaces and parens.
fn stat(pid: u32) -> Option<(String, u32)> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    let comm = s.get(open + 1..close)?.to_string();
    let ppid = s.get(close + 2..)?.split(' ').nth(1)?.parse().ok()?;
    Some((comm, ppid))
}

fn walk() -> ProcessInfo {
    let mut info = ProcessInfo { shell: None, terminal: None };
    let mut pid = std::os::unix::process::parent_id();
    let mut multiplexer = None;

    for _ in 0..32 {
        if pid <= 1 {
            break;
        }
        let Some((comm, ppid)) = stat(pid) else { break };
        let base = comm.strip_prefix('-').unwrap_or(&comm); // login shells: "-zsh"

        if info.shell.is_none() && SHELLS.contains(&base) {
            let exe = std::fs::read_link(format!("/proc/{pid}/exe")).unwrap_or_else(|_| PathBuf::from(base));
            info.shell = Some((base.to_string(), exe));
        } else if let Some(name) = terminal_name(base) {
            if matches!(name, "tmux" | "Screen" | "Zellij") {
                // Keep looking: the real terminal may still be an ancestor (zellij), or not (tmux)
                multiplexer.get_or_insert(name);
            } else {
                info.terminal = Some(name);
                break;
            }
        }
        pid = ppid;
    }

    info.terminal = info.terminal.or_else(terminal_from_env).or(multiplexer);
    info
}

pub fn process_info() -> &'static ProcessInfo {
    static INFO: OnceLock<ProcessInfo> = OnceLock::new();
    INFO.get_or_init(walk)
}

// The active terminal emulator's name
pub fn terminal() -> &'static str {
    static TERM: OnceLock<String> = OnceLock::new();
    if let Some(t) = process_info().terminal {
        return t;
    }
    TERM.get_or_init(|| {
        // Last resort: TERM, minus color suffixes (e.g. "xterm-256color" -> "xterm")
        let term = env::var("TERM").unwrap_or_default();
        let name = term.split("-256color").next().unwrap_or(&term);
        let name = name.split("-color").next().unwrap_or(name);
        if name.is_empty() { "unknown".to_string() } else { name.to_string() }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_stat_parses() {
        let (comm, ppid) = stat(std::process::id()).unwrap();
        assert!(!comm.is_empty());
        assert_eq!(ppid, std::os::unix::process::parent_id());
    }

    #[test]
    fn names() {
        assert_eq!(terminal_name("gnome-terminal-"), Some("GNOME Terminal"));
        assert_eq!(terminal_name("bash"), None);
    }
}
