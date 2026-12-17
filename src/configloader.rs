// Configuration loader for zfetch.
//
// The config file is strict TOML (`~/.config/zfetch/config.toml`), deserialized with serde.
// Every key is optional; unknown keys and invalid values are reported with their location
// and zfetch falls back to the defaults instead of guessing.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Deserializer};

pub use crate::modules::userspace::ColorSwatchStyle;
pub use crate::themes::ThemePreset;

// Commented default config, printed by `zfetch --print-config`.
pub const DEFAULT_CONFIG: &str = include_str!("config.toml");

// Implement serde::Deserialize for a type through its FromStr impl, so config values
// get the exact same parsing (and error messages) as everything else.
macro_rules! deserialize_via_from_str {
    ($($t:ty),* $(,)?) => {$(
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                s.parse().map_err(serde::de::Error::custom)
            }
        }
    )*};
}

// Error for an unrecognised enum value, listing the accepted ones.
#[derive(Debug)]
pub struct InvalidValue {
    pub value: String,
    pub expected: &'static str,
}

impl fmt::Display for InvalidValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid value `{}`, expected {}", self.value, self.expected)
    }
}

impl std::error::Error for InvalidValue {}

// Shorthand for enum FromStr impls: case-insensitive match, error lists the options.
macro_rules! enum_from_str {
    ($t:ty, $expected:literal, { $($($name:literal)|+ => $variant:expr),+ $(,)? }) => {
        impl FromStr for $t {
            type Err = InvalidValue;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s.to_ascii_lowercase().as_str() {
                    $($($name)|+ => Ok($variant),)+
                    _ => Err(InvalidValue { value: s.to_string(), expected: $expected }),
                }
            }
        }
    };
}
pub(crate) use enum_from_str;

// What to show beside the info: a logo (zfetch's, a distro's, a window manager's or a desktop
// environment's), a built-in animation, an ASCII art file, or an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogoKind {
    #[default]
    Zfetch,
    Distro,
    Wm,
    De,
    Animation,
    File,
    Image,
}

enum_from_str!(LogoKind, "\"zfetch\", \"distro\", \"wm\", \"de\", \"animation\", \"file\" or \"image\"", {
    "zfetch" => Self::Zfetch,
    "distro" | "os" => Self::Distro,
    "wm" => Self::Wm,
    "de" | "desktop" => Self::De,
    "animation" => Self::Animation,
    "file" => Self::File,
    "image" => Self::Image,
});

impl LogoKind {
    pub const ALL: [LogoKind; 7] =
        [Self::Zfetch, Self::Distro, Self::Wm, Self::De, Self::Animation, Self::File, Self::Image];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Zfetch => "zfetch",
            Self::Distro => "distro",
            Self::Wm => "wm",
            Self::De => "de",
            Self::Animation => "animation",
            Self::File => "file",
            Self::Image => "image",
        }
    }

    // Kinds that pick from built-in names (logo_name)
    pub fn has_names(self) -> bool {
        matches!(self, Self::Distro | Self::Wm | Self::De | Self::Animation)
    }
}

// Theme color - RGB or one of the 16 ANSI palette colors (follows the terminal theme)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeColor {
    Rgb(u8, u8, u8),
    Ansi(u8),
}

impl FromStr for ThemeColor {
    type Err = InvalidValue;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || InvalidValue { value: s.to_string(), expected: "a hex color like \"#ff79c6\"" };
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(err());
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| err());
        Ok(Self::Rgb(channel(0)?, channel(2)?, channel(4)?))
    }
}

// Resolved colors used by the renderer
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorConfig {
    pub border: ThemeColor,
    pub title: ThemeColor,
    pub key: ThemeColor,
    pub value: ThemeColor,
    // ASCII art colors for the {0} through {7} placeholders
    pub art: [ThemeColor; 8],
}

// Default art colors - ANSI codes that respect the terminal color scheme
pub const DEFAULT_ART_COLORS: [ThemeColor; 8] = [
    ThemeColor::Ansi(9),  // Bright Red
    ThemeColor::Ansi(11), // Bright Yellow
    ThemeColor::Ansi(10), // Bright Green
    ThemeColor::Ansi(14), // Bright Cyan
    ThemeColor::Ansi(12), // Bright Blue
    ThemeColor::Ansi(13), // Bright Magenta
    ThemeColor::Ansi(1),  // Red
    ThemeColor::Ansi(5),  // Magenta
];

impl ColorConfig {
    // Colors of a theme preset, without any per-key overrides
    pub fn from_theme(theme: ThemePreset) -> Self {
        let (border, title, key, value) = theme.colors();
        Self { border, title, key, value, art: theme.art_colors().unwrap_or(DEFAULT_ART_COLORS) }
    }
}

impl Default for ColorConfig {
    fn default() -> Self {
        Self::from_theme(ThemePreset::default())
    }
}

// Nerd font icons: detect from the terminal font, or force on/off
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NerdFontSetting {
    #[default]
    Auto,
    ForceOn,
    ForceOff,
}

enum_from_str!(NerdFontSetting, "\"auto\", \"on\" or \"off\"", {
    "auto" => Self::Auto,
    "on" => Self::ForceOn,
    "off" => Self::ForceOff,
});

impl NerdFontSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ForceOn => "on",
            Self::ForceOff => "off",
        }
    }
}

// Which side the ASCII art/image appears on
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArtPosition {
    #[default]
    Left,
    Right,
}

enum_from_str!(ArtPosition, "\"left\" or \"right\"", {
    "left" => Self::Left,
    "right" => Self::Right,
});

impl ArtPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

// Which GPU(s) to show
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuDisplayMode {
    #[default]
    Auto, // dGPU if present, else iGPU
    Integrated, // only the integrated GPU
    Discrete,   // only the discrete GPU
    Both,       // both, tree-style
}

enum_from_str!(GpuDisplayMode, "\"auto\", \"igpu\", \"dgpu\" or \"both\"", {
    "auto" => Self::Auto,
    "igpu" | "integrated" => Self::Integrated,
    "dgpu" | "discrete" => Self::Discrete,
    "both" => Self::Both,
});

impl GpuDisplayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Integrated => "igpu",
            Self::Discrete => "dgpu",
            Self::Both => "both",
        }
    }
}

// Box corner style
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoxStyle {
    #[default]
    Rounded,
    Square,
}

enum_from_str!(BoxStyle, "\"rounded\" or \"square\"", {
    "rounded" => Self::Rounded,
    "square" => Self::Square,
});

impl BoxStyle {
    // Corner characters (top-left, top-right, bottom-left, bottom-right)
    pub fn corners(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Rounded => ("╭", "╮", "╰", "╯"),
            Self::Square => ("┌", "┐", "└", "┘"),
        }
    }

    // Double-line corners (there is no rounded double variant)
    pub fn corners_double(self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("╔", "╗", "╚", "╝")
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rounded => "rounded",
            Self::Square => "square",
        }
    }
}

// Border line style
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderLineStyle {
    #[default]
    Solid,
    Dotted,
    Double,
}

enum_from_str!(BorderLineStyle, "\"solid\", \"dotted\" or \"double\"", {
    "solid" => Self::Solid,
    "dotted" => Self::Dotted,
    "double" => Self::Double,
});

impl BorderLineStyle {
    // Horizontal and vertical line characters
    pub fn lines(self) -> (&'static str, &'static str) {
        match self {
            Self::Solid => ("─", "│"),
            Self::Dotted => ("╌", "┊"),
            Self::Double => ("═", "║"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dotted => "dotted",
            Self::Double => "double",
        }
    }
}

deserialize_via_from_str!(
    LogoKind,
    ThemeColor,
    NerdFontSetting,
    ArtPosition,
    GpuDisplayMode,
    BoxStyle,
    BorderLineStyle,
    ThemePreset,
    ColorSwatchStyle,
);

// Toggles for the Core section
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CoreToggles {
    pub os: bool,
    pub kernel: bool,
    pub platform: bool,
    pub uptime: bool,
    pub init: bool,
    pub os_age: bool,
}

impl Default for CoreToggles {
    fn default() -> Self {
        Self { os: true, kernel: true, platform: true, uptime: true, init: true, os_age: true }
    }
}

// Toggles for the Hardware section
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HardwareToggles {
    pub cpu: bool,
    pub gpu: bool,
    pub gpu_display: GpuDisplayMode,
    pub memory: bool,
    pub storage: bool,
    pub battery: bool,
    pub screen: bool,
}

impl Default for HardwareToggles {
    fn default() -> Self {
        Self {
            cpu: true,
            gpu: true,
            gpu_display: GpuDisplayMode::default(),
            memory: true,
            storage: true,
            battery: true,
            screen: true,
        }
    }
}

// Toggles for the Userspace section
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UserspaceToggles {
    pub user: bool,
    pub packages: bool,
    pub terminal: bool,
    pub shell: bool,
    pub wm: bool,
    pub ui: bool,
    pub editor: bool,
    pub terminal_font: bool,
    pub colors: bool,
    pub colors_style: ColorSwatchStyle,
}

impl Default for UserspaceToggles {
    fn default() -> Self {
        Self {
            user: true,
            packages: true,
            terminal: true,
            shell: true,
            wm: true,
            ui: true,
            editor: true,
            terminal_font: true,
            colors: true,
            colors_style: ColorSwatchStyle::default(),
        }
    }
}

// Resolved runtime configuration
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub logo: LogoKind,
    // For distro/wm/de/animation: "auto" (detected; for animations the first one) or a name
    pub logo_name: String,
    pub art_position: ArtPosition,
    pub theme: ThemePreset,
    pub colors: ColorConfig,
    pub art_file: Option<PathBuf>,
    pub image_path: Option<PathBuf>,
    pub nerd_fonts: NerdFontSetting,
    pub box_style: BoxStyle,
    pub border_line_style: BorderLineStyle,
    pub core: CoreToggles,
    pub hardware: HardwareToggles,
    pub userspace: UserspaceToggles,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            logo: LogoKind::default(),
            logo_name: "auto".into(),
            art_position: ArtPosition::default(),
            theme: ThemePreset::default(),
            colors: ColorConfig::default(),
            art_file: None,
            image_path: None,
            nerd_fonts: NerdFontSetting::default(),
            box_style: BoxStyle::default(),
            border_line_style: BorderLineStyle::default(),
            core: CoreToggles::default(),
            hardware: HardwareToggles::default(),
            userspace: UserspaceToggles::default(),
        }
    }
}

// ---- On-disk file model ----

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct FileConfig {
    display: FileDisplay,
    colors: FileColors,
    core: CoreToggles,
    hardware: HardwareToggles,
    userspace: UserspaceToggles,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct FileDisplay {
    logo: LogoKind,
    logo_name: Option<String>,
    art_file: Option<String>,
    art_position: ArtPosition,
    image_path: Option<String>,
    nerd_fonts: NerdFontSetting,
    box_style: BoxStyle,
    border_line_style: BorderLineStyle,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct FileColors {
    theme: ThemePreset,
    border: Option<ThemeColor>,
    title: Option<ThemeColor>,
    key: Option<ThemeColor>,
    value: Option<ThemeColor>,
    // Up to 8 colors overriding the theme's art colors, in placeholder order
    art: Vec<ThemeColor>,
}

impl FileConfig {
    fn resolve(self) -> Result<Config, String> {
        let d = self.display;
        let c = self.colors;
        if c.art.len() > 8 {
            return Err(format!("colors.art has {} entries, at most 8 are allowed", c.art.len()));
        }

        let mut colors = ColorConfig::from_theme(c.theme);
        colors.border = c.border.unwrap_or(colors.border);
        colors.title = c.title.unwrap_or(colors.title);
        colors.key = c.key.unwrap_or(colors.key);
        colors.value = c.value.unwrap_or(colors.value);
        for (slot, color) in colors.art.iter_mut().zip(c.art) {
            *slot = color;
        }

        let path = |p: Option<String>| p.filter(|s| !s.is_empty()).map(|s| expand_home_path(&s));
        Ok(Config {
            logo: d.logo,
            logo_name: d
                .logo_name
                .map(|n| n.trim().to_ascii_lowercase())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "auto".into()),
            art_position: d.art_position,
            theme: c.theme,
            colors,
            art_file: path(d.art_file),
            image_path: path(d.image_path),
            nerd_fonts: d.nerd_fonts,
            box_style: d.box_style,
            border_line_style: d.border_line_style,
            core: self.core,
            hardware: self.hardware,
            userspace: self.userspace,
        })
    }
}

// Parse config text. Errors carry the line/column and a description of the problem.
pub fn parse_config(content: &str) -> Result<Config, String> {
    toml_edit::de::from_str::<FileConfig>(content).map_err(|e| e.to_string().trim_end().to_string())?.resolve()
}

// Base config directory per the XDG spec: XDG_CONFIG_HOME only counts when absolute.
pub fn config_base_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        && p.is_absolute()
    {
        return Some(p);
    }
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join(".config"))
}

// The zfetch config file path (may not exist)
pub fn config_file_path() -> Option<PathBuf> {
    Some(config_base_dir()?.join("zfetch").join("config.toml"))
}

// Load the config. A missing file means defaults; a broken file is reported and ignored.
pub fn load_config() -> Config {
    let Some(path) = config_file_path() else {
        return Config::default();
    };
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Config::default(),
        Err(e) => {
            eprintln!("zfetch: could not read {}: {}", path.display(), e);
            return Config::default();
        }
    };
    parse_config(&content).unwrap_or_else(|e| {
        eprintln!("zfetch: ignoring invalid config {}:\n{}", path.display(), e);
        Config::default()
    })
}

// Expand a leading `~/` to the home directory
pub fn expand_home_path(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_default_configs() {
        assert_eq!(parse_config("").unwrap(), Config::default());
        assert_eq!(parse_config(DEFAULT_CONFIG).unwrap(), Config::default());
    }

    #[test]
    fn inline_comments_and_crlf() {
        let cfg = parse_config("[core]\r\nos = false  # hide\r\nkernel = true\r\n").unwrap();
        assert!(!cfg.core.os);
        assert!(cfg.core.kernel);
    }

    #[test]
    fn unknown_keys_and_bad_values_are_errors() {
        assert!(parse_config("[core]\nbogus = true\n").is_err());
        assert!(parse_config("[core]\nos = \"yes\"\n").is_err());
        assert!(parse_config("[hardware]\nos = false\n").is_err());
        let e = parse_config("[display]\nbox_style = \"round\"\n").unwrap_err();
        assert!(e.contains("rounded"), "{e}");
    }

    #[test]
    fn enums() {
        let cfg = parse_config(
            "[display]\nbox_style = \"square\"\nart_position = \"right\"\nnerd_fonts = \"off\"\n[hardware]\ngpu_display = \"both\"\n",
        )
        .unwrap();
        assert_eq!(cfg.box_style, BoxStyle::Square);
        assert_eq!(cfg.art_position, ArtPosition::Right);
        assert_eq!(cfg.nerd_fonts, NerdFontSetting::ForceOff);
        assert_eq!(cfg.hardware.gpu_display, GpuDisplayMode::Both);
    }

    #[test]
    fn logo() {
        let c = parse_config("").unwrap();
        assert_eq!((c.logo, c.logo_name.as_str()), (LogoKind::Zfetch, "auto"));
        let c = parse_config("[display]\nlogo = \"wm\"\nlogo_name = \"Hyprland\"").unwrap();
        assert_eq!((c.logo, c.logo_name.as_str()), (LogoKind::Wm, "hyprland"));
        assert_eq!(parse_config("[display]\nlogo = \"os\"").unwrap().logo, LogoKind::Distro);
        assert!(parse_config("[display]\nlogo = \"banana\"").is_err());
        // The old keys are gone
        assert!(parse_config("[display]\nos_art = \"auto\"").is_err());
    }

    #[test]
    fn colors_override_theme() {
        let cfg = parse_config("[colors]\nborder = \"#010203\"\ntheme = \"dracula\"\nart = [\"#ffffff\"]\n").unwrap();
        assert_eq!(cfg.theme, ThemePreset::Dracula);
        assert_eq!(cfg.colors.border, ThemeColor::Rgb(1, 2, 3));
        assert_eq!(cfg.colors.key, ThemePreset::Dracula.colors().2);
        assert_eq!(cfg.colors.art[0], ThemeColor::Rgb(255, 255, 255));
        assert!(parse_config("[colors]\nborder = \"#12345\"").is_err());
    }
}
