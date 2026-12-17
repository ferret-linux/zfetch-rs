use std::path::Path;

use crate::helpers::{create_bar, icon, read_trimmed};

// The system battery: a power supply of type "Battery" that powers the system
// (scope "Device" marks peripherals such as mice and controllers)
pub fn battery() -> Option<String> {
    let entries = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let bat = entries.flatten().map(|e| e.path()).find(|p| {
        read_trimmed(p.join("type")).as_deref() == Some("Battery")
            && read_trimmed(p.join("scope")).as_deref() != Some("Device")
            && p.join("capacity").exists()
    })?;
    format_battery(&bat)
}

fn format_battery(bat: &Path) -> Option<String> {
    let capacity: u8 = read_trimmed(bat.join("capacity"))?.parse().ok()?;
    let status = read_trimmed(bat.join("status")).unwrap_or_default();
    let state = match status.as_str() {
        "Charging" => icon("󰂄", "(charging)"),
        "Discharging" => icon("󱟤", "(discharging)"),
        "Full" => icon("󰁹", "(full)"),
        "Not charging" => icon("", "(not charging)"),
        _ => "",
    };
    let bar = create_bar(capacity as f64);
    Some(if state.is_empty() { format!("{bar} {capacity}%") } else { format!("{bar} {capacity}% {state}") })
}
