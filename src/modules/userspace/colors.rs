use crate::configloader::{InvalidValue, enum_from_str};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorSwatchStyle {
    #[default]
    Circle,
    Ring,
    Box,
}

enum_from_str!(ColorSwatchStyle, "\"circle\", \"ring\" or \"box\"", {
    "circle" => Self::Circle,
    "ring" => Self::Ring,
    "box" => Self::Box,
});

impl ColorSwatchStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Ring => "ring",
            Self::Box => "box",
        }
    }
}

// Swatches for the 8 base palette colors, so they follow the terminal theme
pub fn colors(style: ColorSwatchStyle) -> String {
    use std::fmt::Write;
    let swatch = match style {
        ColorSwatchStyle::Circle => '●',
        ColorSwatchStyle::Ring => '◉',
        ColorSwatchStyle::Box => '■',
    };
    let mut out = String::with_capacity(8 * 16);
    for idx in 30..38 {
        if idx > 30 {
            out.push(' ');
        }
        let _ = write!(out, "\x1b[{idx}m{swatch}\x1b[0m");
    }
    out
}
