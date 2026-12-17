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

// Approximate RGB of a theme color (ANSI colors use the xterm default palette)
pub fn theme_rgb(color: ThemeColor) -> [u8; 3] {
    const BASE: [[u8; 3]; 16] = [
        [0, 0, 0],
        [205, 49, 49],
        [13, 188, 121],
        [229, 229, 16],
        [36, 114, 200],
        [188, 63, 188],
        [17, 168, 205],
        [229, 229, 229],
        [102, 102, 102],
        [241, 76, 76],
        [35, 209, 139],
        [245, 245, 67],
        [59, 142, 234],
        [214, 112, 214],
        [41, 184, 219],
        [255, 255, 255],
    ];
    match color {
        ThemeColor::Rgb(r, g, b) => [r, g, b],
        ThemeColor::Ansi(n @ 0..=15) => BASE[n as usize],
        ThemeColor::Ansi(n @ 16..=231) => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            [level(n / 36), level(n / 6 % 6), level(n % 6)]
        }
        ThemeColor::Ansi(n) => [8 + (n - 232) * 10; 3],
    }
}

// The art palette ({0}..{7}) as RGB, for drawn animations
pub fn art_rgb() -> [[u8; 3]; 8] {
    colors().art.map(theme_rgb)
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
