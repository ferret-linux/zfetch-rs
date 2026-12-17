// Window manager and desktop shell ("UI") detection.
//
// XDG_CURRENT_DESKTOP (a colon-separated list) identifies full desktops directly. Standalone
// compositors/WMs have no desktop shell, so their "UI" is whichever bar/shell is running; that
// needs a /proc scan (~ms), which is cached for the login session.

use std::env;
use std::sync::OnceLock;

use crate::cache;

struct Desktop {
    wm: Option<String>,
    ui: Option<String>,
}

// Full desktop environments: XDG_CURRENT_DESKTOP entry -> (WM, UI)
fn known_desktop(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name.to_ascii_lowercase().as_str() {
        "gnome" | "gnome-classic" | "gnome-flashback" => ("Mutter", "GNOME Shell"),
        "kde" | "plasma" => ("KWin", "Plasma"),
        "xfce" => ("Xfwm4", "Xfce"),
        "x-cinnamon" | "cinnamon" => ("Muffin", "Cinnamon"),
        "mate" => ("Marco", "MATE"),
        "budgie" | "budgie-desktop" => ("Magpie", "Budgie"),
        "cosmic" => ("cosmic-comp", "COSMIC"),
        "pantheon" => ("Gala", "Pantheon"),
        "unity" => ("Compiz", "Unity"),
        "deepin" | "dde" => ("KWin", "DDE"),
        "lxqt" => ("", "LXQt"),
        "lxde" => ("Openbox", "LXDE"),
        "enlightenment" => ("Enlightenment", "Enlightenment"),
        _ => return None,
    })
}

// Standalone WMs/compositors by process name (exact comm match) -> display name
const WMS: &[(&str, &str)] = &[
    ("Hyprland", "Hyprland"),
    ("sway", "Sway"),
    ("niri", "Niri"),
    ("river", "River"),
    ("wayfire", "Wayfire"),
    ("labwc", "labwc"),
    ("mango", "MangoWC"),
    ("dwl", "dwl"),
    ("hikari", "Hikari"),
    ("cage", "Cage"),
    ("gamescope", "Gamescope"),
    ("weston", "Weston"),
    ("kwin_wayland", "KWin"),
    ("kwin_x11", "KWin"),
    ("gnome-shell", "Mutter"),
    ("openbox", "Openbox"),
    ("i3", "i3"),
    ("bspwm", "bspwm"),
    ("dwm", "dwm"),
    ("awesome", "Awesome"),
    ("xmonad", "XMonad"),
    ("qtile", "Qtile"),
    ("herbstluftwm", "herbstluftwm"),
    ("xfwm4", "Xfwm4"),
    ("marco", "Marco"),
    ("metacity", "Metacity"),
    ("compiz", "Compiz"),
    ("fluxbox", "Fluxbox"),
    ("icewm", "IceWM"),
    ("spectrwm", "spectrwm"),
    ("leftwm", "LeftWM"),
    ("enlightenment", "Enlightenment"),
];

// Bars / desktop shells used with standalone WMs, by comm
const SHELLS: &[(&str, &str)] = &[
    ("quickshell", "Quickshell"),
    ("qs", "Quickshell"),
    ("waybar", "Waybar"),
    ("hyprpanel", "HyprPanel"),
    ("ags", "AGS"),
    ("astal", "Astal"),
    ("eww", "Eww"),
    ("ironbar", "Ironbar"),
    ("nwg-panel", "nwg-panel"),
    ("sfwbar", "SFWBar"),
    ("yambar", "Yambar"),
    ("swaybar", "swaybar"),
    ("i3bar", "i3bar"),
    ("polybar", "Polybar"),
    ("lemonbar", "Lemonbar"),
    ("xmobar", "xmobar"),
    ("tint2", "tint2"),
    ("plasmashell", "Plasma"),
    ("gnome-shell", "GNOME Shell"),
    ("lxqt-panel", "LXQt"),
    ("xfce4-panel", "Xfce"),
];

// comm names of all processes (computed at most once)
fn process_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
        let mut path = String::with_capacity(32);
        dir.flatten()
            .filter_map(|e| {
                let name = e.file_name();
                let pid = name.to_str()?;
                if !pid.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                path.clear();
                path.push_str("/proc/");
                path.push_str(pid);
                path.push_str("/comm");
                let comm = std::fs::read_to_string(&path).ok()?;
                Some(comm.trim_end().to_string())
            })
            .collect()
    })
}

fn find_process(table: &[(&str, &'static str)]) -> Option<&'static str> {
    let names = process_names();
    // Table order is priority order
    table.iter().find(|(comm, _)| names.iter().any(|n| n == comm)).map(|(_, display)| *display)
}

// Fingerprint for the current graphical session: changes on reboot, relogin or compositor restart
fn session_fingerprint() -> String {
    let var = |k: &str| env::var(k).unwrap_or_default();
    format!(
        "{}|{}|{}|{}|{}",
        cache::boot_id(),
        var("XDG_SESSION_ID"),
        var("HYPRLAND_INSTANCE_SIGNATURE"),
        var("WAYLAND_DISPLAY"),
        var("DISPLAY")
    )
}

fn wm_from_env(entries: &[&str]) -> Option<&'static str> {
    entries.iter().find_map(|e| WMS.iter().find(|(comm, _)| comm.eq_ignore_ascii_case(e)).map(|(_, d)| *d))
}

fn detect() -> Desktop {
    let xdg = env::var("XDG_CURRENT_DESKTOP").or_else(|_| env::var("XDG_SESSION_DESKTOP")).unwrap_or_default();
    let entries: Vec<&str> = xdg.split(':').filter(|s| !s.is_empty()).collect();

    // Full desktop environment: no process scan needed (unless its WM is unknown)
    if let Some((wm, ui)) = entries.iter().find_map(|e| known_desktop(e)) {
        let wm = if wm.is_empty() {
            cache::get_or_compute("wm", &session_fingerprint(), || find_process(WMS).map(str::to_string))
        } else {
            Some(wm.to_string())
        };
        return Desktop { wm, ui: Some(ui.to_string()) };
    }

    let fp = session_fingerprint();
    let wm = wm_from_env(&entries)
        .map(str::to_string)
        .or_else(|| cache::get_or_compute("wm", &fp, || find_process(WMS).map(str::to_string)))
        .or_else(|| entries.first().map(|s| s.to_string()));
    let ui = cache::get_or_compute("ui", &fp, || find_process(SHELLS).map(str::to_string));
    Desktop { wm, ui }
}

fn desktop() -> &'static Desktop {
    static D: OnceLock<Desktop> = OnceLock::new();
    D.get_or_init(detect)
}

// Window manager / compositor
pub fn wm() -> Option<String> {
    desktop().wm.clone()
}

// Desktop environment from XDG_CURRENT_DESKTOP (no process scan), e.g. "GNOME Shell", "Plasma"
pub fn desktop_environment() -> Option<&'static str> {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").ok()?;
    desktops.split(':').find_map(known_desktop).map(|(_, de)| de)
}

// Desktop shell or bar
pub fn ui() -> Option<String> {
    desktop().ui.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops() {
        assert_eq!(known_desktop("GNOME"), Some(("Mutter", "GNOME Shell")));
        assert_eq!(known_desktop("X-Cinnamon").map(|d| d.1), Some("Cinnamon"));
        assert_eq!(known_desktop("Hyprland"), None);
        assert_eq!(wm_from_env(&["ubuntu", "sway"]), Some("Sway"));
        assert_eq!(wm_from_env(&["Hyprland"]), Some("Hyprland"));
    }
}
