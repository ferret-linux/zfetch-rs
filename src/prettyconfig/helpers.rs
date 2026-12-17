// Helper functions for prettyconfig TUI
// Color conversion and widget builders

use crate::configloader::{ThemeColor, ThemePreset};
use ratatui::style::Color;

// Convert ThemeColor to ratatui Color
pub fn theme_color_to_ratatui(color: ThemeColor) -> Color {
    match color {
        ThemeColor::Rgb(r, g, b) => Color::Rgb(r, g, b),
        ThemeColor::Ansi(code) => Color::Indexed(code),
    }
}

// Get all available theme presets for cycling
pub static THEME_PRESETS: &[ThemePreset] = &[
    ThemePreset::Default,
    ThemePreset::Dracula,
    ThemePreset::Catppuccin,
    ThemePreset::Nord,
    ThemePreset::Gruvbox,
    ThemePreset::Eldritch,
    ThemePreset::Kanagawa,
    ThemePreset::RosePine,
    ThemePreset::TokyoNight,
    ThemePreset::OneDark,
];

// Get theme name for display
pub fn theme_name(preset: ThemePreset) -> &'static str {
    match preset {
        ThemePreset::Default => "Default",
        ThemePreset::Dracula => "Dracula",
        ThemePreset::Catppuccin => "Catppuccin",
        ThemePreset::Nord => "Nord",
        ThemePreset::Gruvbox => "Gruvbox",
        ThemePreset::Eldritch => "Eldritch",
        ThemePreset::Kanagawa => "Kanagawa",
        ThemePreset::RosePine => "Rosé Pine",
        ThemePreset::TokyoNight => "Tokyo Night",
        ThemePreset::OneDark => "One Dark",
    }
}

fn theme_index(current: ThemePreset) -> usize {
    THEME_PRESETS.iter().position(|&t| t == current).unwrap_or(0)
}

// Get next theme in cycle
pub fn next_theme(current: ThemePreset) -> ThemePreset {
    THEME_PRESETS[(theme_index(current) + 1) % THEME_PRESETS.len()]
}

// Get previous theme in cycle
pub fn prev_theme(current: ThemePreset) -> ThemePreset {
    THEME_PRESETS[(theme_index(current) + THEME_PRESETS.len() - 1) % THEME_PRESETS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_cycle_wraps_both_ways() {
        let mut t = ThemePreset::Default;
        for _ in 0..THEME_PRESETS.len() {
            t = next_theme(t);
        }
        assert!(t == ThemePreset::Default);
        assert!(prev_theme(ThemePreset::Default) == ThemePreset::OneDark);
        assert!(next_theme(prev_theme(ThemePreset::Nord)) == ThemePreset::Nord);
    }
}
