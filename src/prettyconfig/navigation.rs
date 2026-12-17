// Navigation and state management for prettyconfig TUI
// Contains FocusArea enum, App struct, and navigation methods

use crate::configloader::{
    ArtPosition, BorderLineStyle, BoxStyle, Config, CoreToggles, GpuDisplayMode, HardwareToggles, NerdFontSetting,
    OsArtSetting, ThemePreset, UserspaceToggles,
};
use crate::dostuff;
use crate::modules::ascii;
use crate::modules::userspace::ColorSwatchStyle;
use crate::prettyconfig::helpers::theme_color_to_ratatui;
use crate::visuals::renderer::Section;

use ratatui::layout::Rect;
use ratatui::style::Color;

// Focus areas for Tab navigation
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FocusArea {
    General,   // Theme, Nerd Fonts toggle
    Art,       // Mode (Built-in / Custom Art / Image), Source path, Art Position
    Core,      // Core toggles
    Hardware,  // Hardware toggles
    Userspace, // Userspace toggles
}

impl FocusArea {
    pub fn next(self) -> Self {
        match self {
            Self::General => Self::Art,
            Self::Art => Self::Core,
            Self::Core => Self::Hardware,
            Self::Hardware => Self::Userspace,
            Self::Userspace => Self::General,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::General => Self::Userspace,
            Self::Art => Self::General,
            Self::Core => Self::Art,
            Self::Hardware => Self::Core,
            Self::Userspace => Self::Hardware,
        }
    }

    pub fn max_index(self) -> usize {
        match self {
            Self::General => 5,   // Theme, Nerd Fonts, Box Style, Border Lines, GPU Display, Color Style
            Self::Art => 3,       // upper bound; actual max is dynamic (see move_down)
            Self::Core => 5,      // OS, Kernel, Platform, Uptime, Init, OS Age
            Self::Hardware => 5,  // CPU, GPU, Memory, Storage, Battery, Screen
            Self::Userspace => 8, // User, Packages, Terminal, Shell, WM, UI, Editor, Term Font, Colors
        }
    }
}

// Application state
pub struct App {
    // Config values
    pub theme: ThemePreset,
    pub nerd_fonts: NerdFontSetting,
    pub os_art: OsArtSetting,
    pub custom_art: Option<String>,
    pub image: bool,
    pub image_path: Option<String>,
    pub box_style: BoxStyle,
    pub border_line_style: BorderLineStyle,
    pub gpu_display: GpuDisplayMode,
    pub art_position: ArtPosition,
    pub core: CoreToggles,
    pub hardware: HardwareToggles,
    pub userspace: UserspaceToggles,
    pub colors_style: ColorSwatchStyle,

    // Navigation - Tab switches focus area, Up/Down selects within area
    pub focus: FocusArea,
    pub index: usize,

    // Text editing
    pub editing: bool,
    pub edit_buffer: String,
    pub cursor_pos: usize,

    // Cached preview data
    pub preview_lines: Vec<String>,
    pub sections_only_lines: Vec<String>, // For image mode: just the sections without art
    pub cached_sections: (Section, Section, Section),

    // Status message
    pub status_message: Option<String>,

    // Exit flag
    pub should_exit: bool,

    // Layout regions for mouse hit-testing
    pub layout: LayoutRegions,
}

// Cached layout regions for mouse click detection
#[derive(Default, Clone)]
pub struct LayoutRegions {
    pub general_box: Rect,
    pub art_box: Rect,
    pub core_box: Rect,
    pub hardware_box: Rect,
    pub userspace_box: Rect,
    pub save_button: Rect,
    pub cancel_button: Rect,
}

impl App {
    // The settings the editor manages, as a config (colors follow the selected theme)
    pub fn to_config(&self) -> Config {
        let path =
            |p: &Option<String>| p.as_deref().filter(|p| !p.is_empty()).map(crate::configloader::expand_home_path);
        Config {
            os_art: self.os_art.clone(),
            art_position: self.art_position,
            theme: self.theme,
            colors: crate::configloader::ColorConfig::from_theme(self.theme),
            custom_art: path(&self.custom_art),
            image: self.image,
            image_path: path(&self.image_path),
            nerd_fonts: self.nerd_fonts,
            box_style: self.box_style,
            border_line_style: self.border_line_style,
            core: self.core.clone(),
            hardware: HardwareToggles { gpu_display: self.gpu_display, ..self.hardware.clone() },
            userspace: UserspaceToggles { colors_style: self.colors_style, ..self.userspace.clone() },
        }
    }

    pub fn from_config(config: &Config) -> Self {
        let theme = config.theme;

        // Load sections with ALL toggles enabled for preview
        let full_config = Config {
            hardware: HardwareToggles { gpu_display: config.hardware.gpu_display, ..HardwareToggles::default() },
            userspace: UserspaceToggles { colors_style: config.userspace.colors_style, ..UserspaceToggles::default() },
            ..Config::default()
        };
        let sections = dostuff::load_sections(&full_config);

        let mut app = Self {
            theme,
            nerd_fonts: config.nerd_fonts,
            os_art: config.os_art.clone(),
            custom_art: config.custom_art.as_ref().map(|p| p.display().to_string()),
            image: config.image,
            image_path: config.image_path.as_ref().map(|p| p.display().to_string()),
            box_style: config.box_style,
            border_line_style: config.border_line_style,
            gpu_display: config.hardware.gpu_display,
            art_position: config.art_position,
            core: config.core.clone(),
            hardware: config.hardware.clone(),
            userspace: config.userspace.clone(),
            colors_style: config.userspace.colors_style,

            focus: FocusArea::General,
            index: 0,

            editing: false,
            edit_buffer: String::new(),
            cursor_pos: 0,

            preview_lines: Vec::new(),
            sections_only_lines: Vec::new(),
            cached_sections: sections,

            status_message: None,
            should_exit: false,

            layout: LayoutRegions::default(),
        };

        app.update_preview();
        app
    }

    pub fn colors(&self) -> (Color, Color, Color, Color) {
        let (border, title, key, value) = self.theme.colors();
        (
            theme_color_to_ratatui(border),
            theme_color_to_ratatui(title),
            theme_color_to_ratatui(key),
            theme_color_to_ratatui(value),
        )
    }

    pub fn get_art_for_preview(&self) -> (Vec<String>, Vec<String>, Option<Vec<String>>) {
        let custom = self.custom_art.as_deref().filter(|p| !p.is_empty()).map(crate::configloader::expand_home_path);
        let art = ascii::select_art(custom.as_deref(), &self.os_art, crate::modules::core::os_release());
        (art.wide, art.narrow, art.small)
    }

    // Navigation methods
    pub fn next_focus(&mut self) {
        self.focus = self.focus.next();
        self.index = 0;
    }

    pub fn prev_focus(&mut self) {
        self.focus = self.focus.prev();
        self.index = 0;
    }

    pub fn move_up(&mut self) {
        if self.index > 0 {
            self.index -= 1;
        }
    }

    pub fn move_down(&mut self) {
        let max = if self.focus == FocusArea::Art {
            // Built-in: Mode(0) + OS Art(1) + Art Position(2)
            // Custom Art / Image: Mode(0) + Source(1) + Art Position(2)
            2
        } else {
            self.focus.max_index()
        };
        if self.index < max {
            self.index += 1;
        }
    }

    pub fn cycle_nerd_fonts_next(&mut self) {
        self.nerd_fonts = match self.nerd_fonts {
            NerdFontSetting::Auto => NerdFontSetting::ForceOn,
            NerdFontSetting::ForceOn => NerdFontSetting::ForceOff,
            NerdFontSetting::ForceOff => NerdFontSetting::Auto,
        };
        self.reload_sections_for_nerd_fonts();
    }

    pub fn cycle_nerd_fonts_prev(&mut self) {
        self.nerd_fonts = match self.nerd_fonts {
            NerdFontSetting::Auto => NerdFontSetting::ForceOff,
            NerdFontSetting::ForceOn => NerdFontSetting::Auto,
            NerdFontSetting::ForceOff => NerdFontSetting::ForceOn,
        };
        self.reload_sections_for_nerd_fonts();
    }

    pub fn cycle_box_style_next(&mut self) {
        self.box_style = match self.box_style {
            BoxStyle::Rounded => BoxStyle::Square,
            BoxStyle::Square => BoxStyle::Rounded,
        };
    }

    pub fn cycle_box_style_prev(&mut self) {
        self.cycle_box_style_next(); // Only 2 options, so prev == next
    }

    pub fn cycle_border_line_style_next(&mut self) {
        self.border_line_style = match self.border_line_style {
            BorderLineStyle::Solid => BorderLineStyle::Dotted,
            BorderLineStyle::Dotted => BorderLineStyle::Double,
            BorderLineStyle::Double => BorderLineStyle::Solid,
        };
    }

    pub fn cycle_border_line_style_prev(&mut self) {
        self.border_line_style = match self.border_line_style {
            BorderLineStyle::Solid => BorderLineStyle::Double,
            BorderLineStyle::Dotted => BorderLineStyle::Solid,
            BorderLineStyle::Double => BorderLineStyle::Dotted,
        };
    }

    pub fn cycle_gpu_display_next(&mut self) {
        self.gpu_display = match self.gpu_display {
            GpuDisplayMode::Auto => GpuDisplayMode::Integrated,
            GpuDisplayMode::Integrated => GpuDisplayMode::Discrete,
            GpuDisplayMode::Discrete => GpuDisplayMode::Both,
            GpuDisplayMode::Both => GpuDisplayMode::Auto,
        };
        self.reload_sections_for_gpu_display();
    }

    pub fn cycle_os_art_next(&mut self) {
        self.os_art = match &self.os_art {
            OsArtSetting::Disabled => OsArtSetting::Auto,
            OsArtSetting::Auto => OsArtSetting::Disabled,
            OsArtSetting::Specific(_) => OsArtSetting::Disabled,
        };
        self.update_preview();
    }

    pub fn cycle_os_art_prev(&mut self) {
        self.os_art = match &self.os_art {
            OsArtSetting::Disabled => OsArtSetting::Auto,
            OsArtSetting::Auto => OsArtSetting::Disabled,
            OsArtSetting::Specific(_) => OsArtSetting::Auto,
        };
        self.update_preview();
    }

    pub fn cycle_art_mode_next(&mut self) {
        // Cycle: Built-in → Custom Art → Image → Built-in
        if self.image {
            // Image → Built-in
            self.image = false;
            self.custom_art = None;
        } else if self.custom_art.is_some() {
            // Custom Art → Image
            self.image = true;
        } else {
            // Built-in → Custom Art (start with empty path)
            self.custom_art = Some(String::new());
        }
        self.update_preview();
    }

    pub fn cycle_art_mode_prev(&mut self) {
        // Cycle: Built-in → Image → Custom Art → Built-in
        if self.image {
            self.image = false;
            self.custom_art = Some(String::new());
        } else if self.custom_art.is_some() {
            self.custom_art = None;
        } else {
            self.image = true;
        }
        self.update_preview();
    }

    pub fn cycle_colors_style_next(&mut self) {
        self.colors_style = match self.colors_style {
            ColorSwatchStyle::Circle => ColorSwatchStyle::Ring,
            ColorSwatchStyle::Ring => ColorSwatchStyle::Box,
            ColorSwatchStyle::Box => ColorSwatchStyle::Circle,
        };
        self.userspace.colors_style = self.colors_style;
        self.reload_sections_for_gpu_display(); // full reload
    }

    pub fn cycle_colors_style_prev(&mut self) {
        self.colors_style = match self.colors_style {
            ColorSwatchStyle::Circle => ColorSwatchStyle::Box,
            ColorSwatchStyle::Ring => ColorSwatchStyle::Circle,
            ColorSwatchStyle::Box => ColorSwatchStyle::Ring,
        };
        self.userspace.colors_style = self.colors_style;
        self.reload_sections_for_gpu_display(); // full reload
    }

    pub fn cycle_art_position(&mut self) {
        self.art_position = match self.art_position {
            ArtPosition::Left => ArtPosition::Right,
            ArtPosition::Right => ArtPosition::Left,
        };
    }

    pub fn cycle_gpu_display_prev(&mut self) {
        self.gpu_display = match self.gpu_display {
            GpuDisplayMode::Auto => GpuDisplayMode::Both,
            GpuDisplayMode::Integrated => GpuDisplayMode::Auto,
            GpuDisplayMode::Discrete => GpuDisplayMode::Integrated,
            GpuDisplayMode::Both => GpuDisplayMode::Discrete,
        };
        self.reload_sections_for_gpu_display();
    }

    fn reload_sections_for_nerd_fonts(&mut self) {
        crate::helpers::set_nerd_font_override(self.nerd_fonts);
        self.reload_sections();
    }

    fn reload_sections_for_gpu_display(&mut self) {
        self.reload_sections();
    }

    // Re-detect all modules (every toggle on) so the preview can show any combination
    fn reload_sections(&mut self) {
        let mut config = Config {
            hardware: HardwareToggles { gpu_display: self.gpu_display, ..HardwareToggles::default() },
            userspace: UserspaceToggles { colors_style: self.colors_style, ..UserspaceToggles::default() },
            core: CoreToggles::default(),
            ..Config::default()
        };
        config.nerd_fonts = self.nerd_fonts;
        self.cached_sections = dostuff::load_sections(&config);
    }

    // Text editing methods
    pub fn start_editing(&mut self, initial: String) {
        self.editing = true;
        self.edit_buffer = initial;
        self.cursor_pos = self.edit_buffer.len();
    }

    pub fn finish_editing(&mut self) {
        self.editing = false;
        let value = if self.edit_buffer.is_empty() { None } else { Some(self.edit_buffer.clone()) };

        match self.focus {
            // Source is always index 1 when visible (only shown for Custom Art or Image)
            FocusArea::Art if self.index == 1 => {
                if self.image {
                    self.image_path = value;
                } else {
                    self.custom_art = value;
                }
                self.update_preview();
            }
            _ => {}
        }

        self.edit_buffer.clear();
    }
}

// Import preview module for update_preview
use crate::prettyconfig::preview;

impl App {
    pub fn update_preview(&mut self) {
        preview::update_preview(self);
    }
}
