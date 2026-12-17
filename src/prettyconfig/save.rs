// Saving from the config editor. The user's file is edited in place with toml_edit:
// keys that are already there are updated with their comments kept, missing keys are added only
// when they differ from the default, and nothing else in the file (comments, ordering, settings
// the editor doesn't manage such as custom colors) is touched.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, Value};

use crate::configloader::{Config, DEFAULT_CONFIG, OsArtSetting, config_file_path};
use crate::prettyconfig::navigation::App;

fn table<'a>(doc: &'a mut DocumentMut, name: &str) -> &'a mut Table {
    let item = doc.entry(name).or_insert_with(|| {
        // Implicit: only written out once it holds a key
        let mut t = Table::new();
        t.set_implicit(true);
        Item::Table(t)
    });
    if !item.is_table() {
        *item = Item::Table(Table::new());
    }
    item.as_table_mut().expect("just ensured a table")
}

fn set(t: &mut Table, key: &str, v: impl Into<Value>, is_default: bool) {
    let mut v = v.into();
    match t.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            *v.decor_mut() = old.decor().clone();
            *old = v;
        }
        None if !is_default => {
            t.insert(key, Item::Value(v));
        }
        None => {}
    }
}

fn collapse_home(path: &Path) -> String {
    let path = path.display().to_string();
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => match path.strip_prefix(&home) {
            Some(rest) if rest.starts_with('/') => format!("~{rest}"),
            _ => path,
        },
        _ => path,
    }
}

pub fn apply(doc: &mut DocumentMut, cfg: &Config) {
    let def = Config::default();

    let d = table(doc, "display");
    let os_art = match &cfg.os_art {
        OsArtSetting::Disabled => "off".to_string(),
        OsArtSetting::Auto => "auto".to_string(),
        OsArtSetting::Specific(name) => name.clone(),
    };
    set(d, "os_art", os_art, cfg.os_art == def.os_art);
    let custom = cfg.custom_art.as_deref().map(collapse_home).unwrap_or_default();
    set(d, "custom_art", custom, cfg.custom_art.is_none());
    set(d, "art_position", cfg.art_position.as_str(), cfg.art_position == def.art_position);
    set(d, "image", cfg.image, cfg.image == def.image);
    let image_path = cfg.image_path.as_deref().map(collapse_home).unwrap_or_default();
    set(d, "image_path", image_path, cfg.image_path.is_none());
    set(d, "nerd_fonts", cfg.nerd_fonts.as_str(), cfg.nerd_fonts == def.nerd_fonts);
    set(d, "box_style", cfg.box_style.as_str(), cfg.box_style == def.box_style);
    set(d, "border_line_style", cfg.border_line_style.as_str(), cfg.border_line_style == def.border_line_style);

    let c = table(doc, "colors");
    set(c, "theme", cfg.theme.as_str(), cfg.theme == def.theme);

    let (core, dc) = (&cfg.core, &def.core);
    let t = table(doc, "core");
    for (k, v, d) in [
        ("os", core.os, dc.os),
        ("kernel", core.kernel, dc.kernel),
        ("platform", core.platform, dc.platform),
        ("uptime", core.uptime, dc.uptime),
        ("init", core.init, dc.init),
        ("os_age", core.os_age, dc.os_age),
    ] {
        set(t, k, v, v == d);
    }

    let (hw, dh) = (&cfg.hardware, &def.hardware);
    let t = table(doc, "hardware");
    for (k, v, d) in [
        ("cpu", hw.cpu, dh.cpu),
        ("gpu", hw.gpu, dh.gpu),
        ("memory", hw.memory, dh.memory),
        ("storage", hw.storage, dh.storage),
        ("battery", hw.battery, dh.battery),
        ("screen", hw.screen, dh.screen),
    ] {
        set(t, k, v, v == d);
    }
    set(t, "gpu_display", hw.gpu_display.as_str(), hw.gpu_display == dh.gpu_display);

    let (us, du) = (&cfg.userspace, &def.userspace);
    let t = table(doc, "userspace");
    for (k, v, d) in [
        ("user", us.user, du.user),
        ("packages", us.packages, du.packages),
        ("terminal", us.terminal, du.terminal),
        ("shell", us.shell, du.shell),
        ("wm", us.wm, du.wm),
        ("ui", us.ui, du.ui),
        ("editor", us.editor, du.editor),
        ("terminal_font", us.terminal_font, du.terminal_font),
        ("colors", us.colors, du.colors),
    ] {
        set(t, k, v, v == d);
    }
    set(t, "colors_style", us.colors_style.as_str(), us.colors_style == du.colors_style);
}

// Write the editor's settings to the config file (created from the commented default if missing)
pub fn save_config(app: &App) -> Result<PathBuf, String> {
    let path = config_file_path().ok_or("could not determine the config path ($HOME is not set)")?;
    let existing = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_CONFIG.to_string(),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let mut doc: DocumentMut =
        existing.parse().map_err(|e| format!("{} is not valid TOML, fix or remove it first:\n{e}", path.display()))?;
    apply(&mut doc, &app.to_config());

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, doc.to_string()).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configloader::{BoxStyle, ColorConfig, GpuDisplayMode, parse_config};
    use crate::themes::ThemePreset;

    fn changed() -> Config {
        let mut cfg = Config { theme: ThemePreset::Nord, box_style: BoxStyle::Square, ..Config::default() };
        cfg.colors = ColorConfig::from_theme(cfg.theme);
        cfg.os_art = OsArtSetting::Specific("arch".into());
        cfg.custom_art = Some(PathBuf::from("/opt/art.txt"));
        cfg.hardware.battery = false;
        cfg.hardware.gpu_display = GpuDisplayMode::Both;
        cfg.userspace.editor = false;
        cfg
    }

    #[test]
    fn roundtrips_through_the_default_template() {
        let mut doc: DocumentMut = DEFAULT_CONFIG.parse().unwrap();
        apply(&mut doc, &changed());
        assert!(parse_config(&doc.to_string()).unwrap() == changed());

        // And back to defaults
        apply(&mut doc, &Config::default());
        assert!(parse_config(&doc.to_string()).unwrap() == Config::default());
    }

    #[test]
    fn keeps_user_content_and_adds_only_what_differs() {
        let user = "# mine\n[colors]\nkey = \"#ff0000\"  # custom\n\n[hardware]\nbattery = true  # keep this comment\n";
        let mut doc: DocumentMut = user.parse().unwrap();
        let mut cfg = Config::default();
        cfg.hardware.battery = false;
        apply(&mut doc, &cfg);
        let out = doc.to_string();
        assert!(out.starts_with("# mine\n"));
        assert!(out.contains("key = \"#ff0000\"  # custom"));
        assert!(out.contains("battery = false  # keep this comment"));
        // Sections that would be empty are not written
        assert!(!out.contains("[core]") && !out.contains("[display]") && !out.contains("[userspace]"));

        let parsed = parse_config(&out).unwrap();
        assert!(!parsed.hardware.battery);
    }
}
