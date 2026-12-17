// Terminal font detection: reads the active terminal's config (following includes).
// Values that need a subprocess (fc-match, gsettings, dconf) are cached against the
// config they came from.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::cache;
use crate::helpers::command_text;
use crate::modules::userspace::terminal;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn config_home() -> PathBuf {
    crate::configloader::config_base_dir().unwrap_or_else(|| home().join(".config"))
}

// Raw font family of the active terminal, e.g. "JetBrainsMono Nerd Font"
pub fn terminal_font() -> &'static str {
    static FONT: OnceLock<String> = OnceLock::new();
    FONT.get_or_init(|| detect().unwrap_or_default())
}

// Display name for the Terminal Font row; None if the font could not be determined
pub fn terminal_font_display() -> Option<String> {
    let font = terminal_font();
    (!font.is_empty()).then(|| clean_font_name(font))
}

fn detect() -> Option<String> {
    let cfg = config_home();
    let family = match terminal() {
        "Kitty" => from_kitty(&cfg),
        "Ghostty" => from_ghostty(&cfg),
        "Alacritty" => from_alacritty(&cfg),
        "Foot" => from_foot(&cfg),
        "WezTerm" => from_wezterm(&cfg),
        "Konsole" => from_konsole(&cfg),
        "GNOME Terminal" => from_gnome_terminal(),
        "GNOME Console" => from_gsettings_app("org.gnome.Console", "custom-font"),
        "Ptyxis" => from_gsettings_app("org.gnome.Ptyxis", "font-name"),
        _ => None,
    }?;
    let family = family.trim().trim_matches(['"', '\'']).trim();
    if is_generic_family(family) {
        resolve_font_alias(family)
    } else {
        (!family.is_empty()).then(|| family.to_string())
    }
}

fn is_generic_family(f: &str) -> bool {
    matches!(f.to_ascii_lowercase().as_str(), "monospace" | "mono" | "sans-serif" | "sans" | "serif" | "system-ui")
}

// ---- key/value configs with include directives (kitty, ghostty) ----

// Look up the last value of `key` in a config, following include directives up to a small depth.
// `split` turns a line into (key, value); `include` recognises include lines and returns the path.
fn last_value(
    path: &Path,
    key: &str,
    split: fn(&str) -> Option<(&str, &str)>,
    include: fn(&str, &str) -> Option<String>,
    depth: u8,
) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let dir = path.parent().unwrap_or(Path::new("/"));
    let mut found = None;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = split(line) else { continue };
        if k == key {
            let v = v.trim();
            // An empty value resets to the default
            found = (!v.is_empty()).then(|| v.to_string());
        } else if depth > 0 {
            if let Some(inc) = include(k, v.trim()) {
                let inc_path = resolve_path(dir, &inc);
                if let Some(v) = last_value(&inc_path, key, split, include, depth - 1) {
                    found = Some(v);
                }
            }
        }
    }
    found
}

fn resolve_path(dir: &Path, p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest)
    } else if Path::new(p).is_absolute() {
        PathBuf::from(p)
    } else {
        dir.join(p)
    }
}

fn from_kitty(cfg: &Path) -> Option<String> {
    fn split(l: &str) -> Option<(&str, &str)> {
        l.split_once(char::is_whitespace).or(Some((l, "")))
    }
    let include = |k: &str, v: &str| (k == "include").then(|| v.to_string());
    let v = last_value(&cfg.join("kitty/kitty.conf"), "font_family", split, include, 3)
        .unwrap_or_else(|| "monospace".into());
    // Newer kitty syntax: font_family family="JetBrains Mono" style=...
    if let Some(rest) = v.strip_prefix("family=") {
        let rest = rest.trim_start_matches(['"', '\'']);
        let end = rest.find(['"', '\'']).unwrap_or(rest.len());
        return Some(rest[..end].to_string());
    }
    Some(v)
}

fn from_ghostty(cfg: &Path) -> Option<String> {
    fn split(l: &str) -> Option<(&str, &str)> {
        l.split_once('=').map(|(k, v)| (k.trim(), v))
    }
    // config-file = path (a leading '?' marks it optional)
    let include =
        |k: &str, v: &str| (k == "config-file").then(|| v.trim_matches('"').trim_start_matches('?').to_string());
    let dir = cfg.join("ghostty");
    ["config", "config.ghostty"]
        .iter()
        .filter_map(|f| last_value(&dir.join(f), "font-family", split, include, 3))
        .next_back()
        // Ghostty's built-in default
        .or_else(|| Some("JetBrains Mono".into()))
}

fn from_foot(cfg: &Path) -> Option<String> {
    fn split(l: &str) -> Option<(&str, &str)> {
        l.split_once('=').map(|(k, v)| (k.trim(), v))
    }
    let include = |k: &str, v: &str| (k == "include").then(|| v.to_string());
    let v = last_value(&cfg.join("foot/foot.ini"), "font", split, include, 3).unwrap_or_else(|| "monospace".into());
    // "JetBrains Mono:size=11,Noto Color Emoji" -> "JetBrains Mono"
    Some(v.split([',', ':']).next().unwrap_or("").to_string())
}

// ---- alacritty (TOML) ----

fn from_alacritty(cfg: &Path) -> Option<String> {
    fn find(path: &Path, depth: u8) -> Option<String> {
        let doc: toml_edit::DocumentMut = std::fs::read_to_string(path).ok()?.parse().ok()?;
        let own = doc
            .get("font")
            .and_then(|f| f.get("normal"))
            .and_then(|n| n.get("family"))
            .and_then(|f| f.as_str())
            .map(str::to_string);
        if own.is_some() || depth == 0 {
            return own;
        }
        // Imported files are applied first, so the main file wins; search imports last-to-first
        let imports = doc
            .get("general")
            .and_then(|g| g.get("import"))
            .or_else(|| doc.get("import"))
            .and_then(|i| i.as_array())?;
        let dir = path.parent().unwrap_or(Path::new("/"));
        imports
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .find_map(|p| find(&resolve_path(dir, p), depth - 1))
    }
    find(&cfg.join("alacritty/alacritty.toml"), 3).or_else(|| Some("monospace".into()))
}

// ---- wezterm (Lua; best effort) ----

fn from_wezterm(cfg: &Path) -> Option<String> {
    let content = std::fs::read_to_string(cfg.join("wezterm/wezterm.lua"))
        .or_else(|_| std::fs::read_to_string(home().join(".wezterm.lua")))
        .ok();
    let Some(content) = content else {
        return Some("JetBrains Mono".into()); // WezTerm's built-in default
    };
    let call = content.find("wezterm.font")?;
    let after = &content[call..];
    // Only look inside the call's argument list
    let open = after.find(['(', '{'])?;
    let args = &after[open..];
    let args = &args[..args.find(')').unwrap_or(args.len())];
    let search = match args.find("family") {
        Some(p) => &args[p..],
        None => args,
    };
    let start = search.find(['"', '\''])?;
    let quote = search.as_bytes()[start] as char;
    let rest = &search[start + 1..];
    Some(rest[..rest.find(quote)?].to_string())
}

// ---- konsole ----

fn from_konsole(cfg: &Path) -> Option<String> {
    let read_font = |path: &Path| -> Option<String> {
        let content = std::fs::read_to_string(path).ok()?;
        let line = content.lines().find_map(|l| l.trim().strip_prefix("Font="))?;
        Some(line.split(',').next()?.trim().to_string())
    };
    let profile = std::fs::read_to_string(cfg.join("konsolerc"))
        .ok()
        .and_then(|rc| rc.lines().find_map(|l| l.trim().strip_prefix("DefaultProfile=").map(str::to_string)));
    if let Some(profile) = profile {
        let local = home().join(".local/share/konsole").join(&profile);
        if let Some(f) = read_font(&local).or_else(|| read_font(&Path::new("/usr/share/konsole").join(&profile))) {
            return Some(f);
        }
    }
    // Konsole's default is the system monospace font
    Some("monospace".into())
}

// ---- GNOME (gsettings / dconf), cached against the dconf database ----

fn dconf_fingerprint() -> String {
    cache::file_fingerprint(&config_home().join("dconf/user"))
}

fn gsettings_font(schema: &str, key: &str) -> Option<String> {
    let raw = command_text("gsettings", &["get", schema, key])?;
    strip_font_size(raw.trim_matches('\''))
}

// "JetBrains Mono 11" -> "JetBrains Mono"
fn strip_font_size(font: &str) -> Option<String> {
    let name = match font.rsplit_once(' ') {
        Some((name, size)) if size.parse::<f32>().is_ok() => name,
        _ => font,
    };
    (!name.is_empty()).then(|| name.to_string())
}

fn system_monospace() -> Option<String> {
    gsettings_font("org.gnome.desktop.interface", "monospace-font-name")
}

fn from_gsettings_app(schema: &'static str, font_key: &'static str) -> Option<String> {
    cache::get_or_compute(&format!("font:{schema}"), &dconf_fingerprint(), || {
        match command_text("gsettings", &["get", schema, "use-system-font"]).as_deref() {
            Some("false") => gsettings_font(schema, font_key).or_else(system_monospace),
            _ => system_monospace(),
        }
    })
}

fn from_gnome_terminal() -> Option<String> {
    cache::get_or_compute("font:gnome-terminal", &dconf_fingerprint(), || {
        let base = "/org/gnome/terminal/legacy/profiles:/";
        let uuid = command_text("dconf", &["read", &format!("{base}default")])
            .map(|s| s.trim_matches('\'').to_string())
            .or_else(|| {
                // No explicit default: the first profile in the list
                let list = command_text("dconf", &["read", &format!("{base}list")])?;
                list.split('\'').nth(1).map(str::to_string)
            })?;
        let profile = format!("{base}:{uuid}/");
        match command_text("dconf", &["read", &format!("{profile}use-system-font")]).as_deref() {
            Some("false") => command_text("dconf", &["read", &format!("{profile}font")])
                .and_then(|f| strip_font_size(f.trim_matches('\'')))
                .or_else(system_monospace),
            _ => system_monospace(),
        }
    })
}

// Resolve a generic family (monospace, ...) to the installed font via fontconfig
fn resolve_font_alias(alias: &str) -> Option<String> {
    let fp = format!(
        "{}|{}|{}",
        cache::file_fingerprint(&config_home().join("fontconfig/fonts.conf")),
        cache::file_fingerprint(Path::new("/etc/fonts/local.conf")),
        cache::file_fingerprint(Path::new("/etc/fonts/conf.d")),
    );
    cache::get_or_compute(&format!("fc:{alias}"), &fp, || command_text("fc-match", &[alias, "-f", "%{family[0]}"]))
}

// Whether a font family is a Nerd Font patched font
pub fn is_nerd_font(font: &str) -> bool {
    let lower = font.to_ascii_lowercase();
    lower.contains("nerd font")
        || lower.contains("nerdfont")
        || lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| matches!(w, "nf" | "nfm" | "nfp"))
}

// Shorten a font family for display: drop style suffixes, "Nerd Font" -> "NF"
pub fn clean_font_name(font: &str) -> String {
    const STYLES: &[&str] =
        &[" regular", " medium", " bold", " italic", " light", " thin", " semibold", " extrabold", " black"];
    let mut name = font.trim().to_string();
    let lower = name.to_ascii_lowercase();
    if let Some(s) = STYLES.iter().find(|s| lower.ends_with(**s)) {
        name.truncate(name.len() - s.len());
    }
    name = name.replace("Nerd Font Mono", "NFM").replace("Nerd Font Propo", "NFP").replace("Nerd Font", "NF");
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nerd_detection() {
        assert!(is_nerd_font("JetBrainsMono Nerd Font"));
        assert!(is_nerd_font("Hack NF"));
        assert!(is_nerd_font("CaskaydiaCove NFM"));
        assert!(is_nerd_font("FiraCode Nerd Font Propo"));
        assert!(!is_nerd_font("Adwaita Mono"));
        assert!(!is_nerd_font("Inconsolata"));
    }

    #[test]
    fn cleaning() {
        assert_eq!(clean_font_name("JetBrainsMono Nerd Font Bold"), "JetBrainsMono NF");
        assert_eq!(clean_font_name("Hack Nerd Font Mono"), "Hack NFM");
        assert_eq!(clean_font_name("Source Code Pro"), "Source Code Pro");
        assert_eq!(strip_font_size("Adwaita Mono 11").as_deref(), Some("Adwaita Mono"));
        assert_eq!(strip_font_size("Monaco").as_deref(), Some("Monaco"));
    }

    #[test]
    fn config_includes() {
        let dir = std::env::temp_dir().join(format!("zfetch-font-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ghostty")).unwrap();
        std::fs::write(dir.join("ghostty/config"), "# x\nfont-family = \"Old\"\nconfig-file = ?theme.conf\n").unwrap();
        std::fs::write(dir.join("ghostty/theme.conf"), "font-family = Iosevka Nerd Font\n").unwrap();
        assert_eq!(from_ghostty(&dir).as_deref(), Some("Iosevka Nerd Font"));

        std::fs::create_dir_all(dir.join("kitty")).unwrap();
        std::fs::write(dir.join("kitty/kitty.conf"), "include fonts.conf\n").unwrap();
        std::fs::write(dir.join("kitty/fonts.conf"), "font_family      family=\"Fira Code\" style=Retina\n").unwrap();
        assert_eq!(from_kitty(&dir).as_deref(), Some("Fira Code"));

        std::fs::create_dir_all(dir.join("alacritty")).unwrap();
        std::fs::write(dir.join("alacritty/alacritty.toml"), "[general]\nimport = [\"f.toml\"]\n").unwrap();
        std::fs::write(dir.join("alacritty/f.toml"), "[font.normal]\nfamily = \"Hack\"\n").unwrap();
        assert_eq!(from_alacritty(&dir).as_deref(), Some("Hack"));

        std::fs::create_dir_all(dir.join("foot")).unwrap();
        std::fs::write(dir.join("foot/foot.ini"), "[main]\nfont = Iosevka:size=11, Noto Emoji\n").unwrap();
        assert_eq!(from_foot(&dir).as_deref(), Some("Iosevka"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
