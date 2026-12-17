use std::path::Path;

use crate::dbus;
use crate::helpers::{create_bar, icon, read_trimmed};

#[derive(Debug, PartialEq)]
enum State {
    Charging,
    Discharging,
    Full,
    NotCharging,
    Unknown,
}

// UPower first: it already holds the values, while reading capacity/status from sysfs makes
// the kernel query the embedded controller over ACPI, which takes ~70 ms on many laptops.
// sysfs is the fallback when UPower isn't running.
pub fn battery() -> Option<String> {
    let (capacity, state) = from_upower().or_else(from_sysfs)?;
    Some(format_battery(capacity, state))
}

fn from_upower() -> Option<(u8, State)> {
    // DisplayDevice is UPower's aggregate of all system batteries
    let props = dbus::get_properties(
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
        &["IsPresent", "Type", "Percentage", "State"],
    )?;
    let [present, kind, percentage, state] = <[_; 4]>::try_from(props).ok()?;
    // Type 2 = battery; a desktop without one reports IsPresent false or another type
    if present?.as_bool() != Some(true) || kind?.as_u32() != Some(2) {
        return None;
    }
    let capacity = percentage?.as_f64()?.round().clamp(0.0, 100.0) as u8;
    let state = match state.and_then(|s| s.as_u32()) {
        Some(1) => State::Charging,
        Some(2) | Some(6) => State::Discharging,
        Some(4) => State::Full,
        Some(5) => State::NotCharging,
        _ => State::Unknown,
    };
    Some((capacity, state))
}

// The system battery: a power supply of type "Battery" that powers the system
// (scope "Device" marks peripherals such as mice and controllers)
fn from_sysfs() -> Option<(u8, State)> {
    let entries = std::fs::read_dir("/sys/class/power_supply").ok()?;
    let bat = entries.flatten().map(|e| e.path()).find(|p| {
        read_trimmed(p.join("type")).as_deref() == Some("Battery")
            && read_trimmed(p.join("scope")).as_deref() != Some("Device")
            && p.join("capacity").exists()
    })?;
    read_sysfs(&bat)
}

fn read_sysfs(bat: &Path) -> Option<(u8, State)> {
    let capacity: u8 = read_trimmed(bat.join("capacity"))?.parse().ok()?;
    let state = match read_trimmed(bat.join("status")).as_deref() {
        Some("Charging") => State::Charging,
        Some("Discharging") => State::Discharging,
        Some("Full") => State::Full,
        Some("Not charging") => State::NotCharging,
        _ => State::Unknown,
    };
    Some((capacity.min(100), state))
}

fn format_battery(capacity: u8, state: State) -> String {
    let state = match state {
        State::Charging => icon("󰂄", "(charging)"),
        State::Discharging => icon("󱟤", "(discharging)"),
        State::Full => icon("󰁹", "(full)"),
        State::NotCharging => icon("\u{eea1}", "(not charging)"),
        State::Unknown => "",
    };
    let bar = create_bar(capacity as f64);
    if state.is_empty() { format!("{bar} {capacity}%") } else { format!("{bar} {capacity}% {state}") }
}
