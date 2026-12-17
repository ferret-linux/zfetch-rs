// Color control for zfetch: the active color config and helpers to paint text with it.
// The TUI preview swaps the active colors at runtime, so they live behind an RwLock;
// ColorConfig is Copy, so reading it is a cheap memcpy.

use std::sync::RwLock;

use crate::configloader::{ColorConfig, ThemeColor};
use crate::visuals::asciiengine::{AnsiColor, ApplyTerminalColor, TerminalColor};

static COLORS: RwLock<Option<ColorConfig>> = RwLock::new(None);

// Set the active colors (at startup, and on every TUI preview change)
pub fn set_colors(colors: ColorConfig) {
    *COLORS.write().unwrap_or_else(|e| e.into_inner()) = Some(colors);
}

fn colors() -> ColorConfig {
    COLORS.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}

fn to_terminal_color(color: ThemeColor) -> TerminalColor {
    match color {
        ThemeColor::Rgb(r, g, b) => TerminalColor::Rgb(r, g, b),
        ThemeColor::Ansi(code) => TerminalColor::Ansi(AnsiColor::from_code(code)),
    }
}

// ASCII art colors for the {0} through {7} placeholders
pub fn get_art_colors() -> [TerminalColor; 8] {
    colors().art.map(to_terminal_color)
}

fn apply_color(text: &str, color: ThemeColor) -> String {
    match color {
        ThemeColor::Rgb(r, g, b) => text.with_rgb(r, g, b).to_string(),
        ThemeColor::Ansi(code) => text.with_ansi(AnsiColor::from_code(code)).to_string(),
    }
}

pub fn color_border(text: &str) -> String {
    apply_color(text, colors().border)
}

pub fn color_title(text: &str) -> String {
    apply_color(text, colors().title)
}

pub fn color_key(text: &str) -> String {
    apply_color(text, colors().key)
}

pub fn color_value(text: &str) -> String {
    apply_color(text, colors().value)
}
