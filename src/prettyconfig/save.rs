// Saving from the config editor. The user's file is edited in place with toml_edit, so their
// comments, ordering and any settings the editor doesn't manage (custom colors) are preserved.

use std::path::PathBuf;

use toml_edit::{DocumentMut, Item, Table, value};

use crate::configloader::{DEFAULT_CONFIG, OsArtSetting, config_file_path};
use crate::prettyconfig::navigation::App;

fn table<'a>(doc: &'a mut DocumentMut, name: &str) -> &'a mut Table {
    let item = doc.entry(name).or_insert_with(|| Item::Table(Table::new()));
    if !item.is_table() {
        *item = Item::Table(Table::new());
    }
    item.as_table_mut().expect("just ensured a table")
}

// Set a key, or remove it when it equals the default (keeps the file minimal)
fn set<V: Into<toml_edit::Value>>(t: &mut Table, key: &str, v: V, is_default: bool) {
    if is_default {
        t.remove(key);
    } else {
        t[key] = value(v);
    }
}

fn collapse_home(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => match path.strip_prefix(&home) {
            Some(rest) if rest.starts_with('/') => format!("~{rest}"),
            _ => path.to_string(),
        },
        _ => path.to_string(),
    }
}

pub fn apply(doc: &mut DocumentMut, app: &App) {
    let d = table(doc, "display");
    let os_art = match &app.os_art {
        OsArtSetting::Disabled => "off".to_string(),
        OsArtSetting::Auto => "auto".to_string(),
        OsArtSetting::Specific(name) => name.clone(),
    };
    set(d, "os_art", os_art, app.os_art == OsArtSetting::Disabled);
    let custom = app.custom_art.as_deref().filter(|p| !p.is_empty() && !app.image);
    set(d, "custom_art", custom.map(collapse_home).unwrap_or_default(), custom.is_none());
    set(d, "image", app.image, !app.image);
    let image_path = app.image_path.as_deref().filter(|p| !p.is_empty());
    set(d, "image_path", image_path.map(collapse_home).unwrap_or_default(), image_path.is_none());
    set(d, "art_position", app.art_position.as_str(), app.art_position == Default::default());
    set(d, "nerd_fonts", app.nerd_fonts.as_str(), app.nerd_fonts == Default::default());
    set(d, "box_style", app.box_style.as_str(), app.box_style == Default::default());
    set(d, "border_line_style", app.border_line_style.as_str(), app.border_line_style == Default::default());

    let c = table(doc, "colors");
    set(c, "theme", app.theme.as_str(), app.theme == Default::default());

    let core = table(doc, "core");
    for (k, v) in [
        ("os", app.core.os),
        ("kernel", app.core.kernel),
        ("platform", app.core.platform),
        ("uptime", app.core.uptime),
        ("init", app.core.init),
        ("os_age", app.core.os_age),
    ] {
        set(core, k, v, v);
    }

    let hw = table(doc, "hardware");
    for (k, v) in [
        ("cpu", app.hardware.cpu),
        ("gpu", app.hardware.gpu),
        ("memory", app.hardware.memory),
        ("storage", app.hardware.storage),
        ("battery", app.hardware.battery),
        ("screen", app.hardware.screen),
    ] {
        set(hw, k, v, v);
    }
    set(hw, "gpu_display", app.gpu_display.as_str(), app.gpu_display == Default::default());

    let us = table(doc, "userspace");
    for (k, v) in [
        ("user", app.userspace.user),
        ("packages", app.userspace.packages),
        ("terminal", app.userspace.terminal),
        ("shell", app.userspace.shell),
        ("wm", app.userspace.wm),
        ("ui", app.userspace.ui),
        ("editor", app.userspace.editor),
        ("terminal_font", app.userspace.terminal_font),
        ("colors", app.userspace.colors),
    ] {
        set(us, k, v, v);
    }
    set(us, "colors_style", app.colors_style.as_str(), app.colors_style == Default::default());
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
    apply(&mut doc, app);

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, doc.to_string()).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(path)
}
