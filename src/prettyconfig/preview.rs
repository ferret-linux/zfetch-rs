// Preview generation for prettyconfig TUI
// Handles live preview updates and section filtering

use crate::configloader::{ColorConfig, CoreToggles, HardwareToggles, UserspaceToggles};
use crate::helpers;
use crate::prettyconfig::navigation::App;
use crate::visuals::colorcontrol;
use crate::visuals::renderer::{self, Section};

// Update the preview based on current app state
pub fn update_preview(app: &mut App) {
    helpers::set_nerd_font_override(app.nerd_fonts);
    colorcontrol::set_colors(ColorConfig::from_theme(app.theme));
    renderer::set_box_styles(app.box_style, app.border_line_style);

    // Filter sections based on toggles
    let core = filter_core_section(&app.cached_sections.0, &app.core);
    let hardware = filter_hardware_section(&app.cached_sections.1, &app.hardware);
    let userspace = filter_userspace_section(&app.cached_sections.2, &app.userspace);

    let sections: Vec<_> = [core, hardware, userspace].into_iter().filter(|s| !s.lines.is_empty()).collect();

    // Generate full preview (art + sections)
    let (wide, narrow, small) = app.get_art_for_preview();
    let output = renderer::draw_layout(
        &wide,
        &narrow,
        &sections,
        small.as_deref(),
        matches!(app.art_position, crate::configloader::ArtPosition::Right),
    );
    app.preview_lines = output.lines().map(String::from).collect();

    // Generate sections-only preview for image mode
    app.sections_only_lines = renderer::build_sections_lines(&sections, None);
}

// Filter core section based on toggles
fn filter_core_section(section: &Section, toggles: &CoreToggles) -> Section {
    let lines: Vec<_> = section
        .lines
        .iter()
        .filter(|(key, _)| match key.as_str() {
            "OS" => toggles.os,
            "Kernel" => toggles.kernel,
            "Platform" => toggles.platform,
            "Uptime" => toggles.uptime,
            "Init" => toggles.init,
            "OS Age" => toggles.os_age,
            _ => true,
        })
        .cloned()
        .collect();
    Section::new(&section.title, lines)
}

// Filter hardware section based on toggles
fn filter_hardware_section(section: &Section, toggles: &HardwareToggles) -> Section {
    // Branch keys (├─, ╰─) are shared between GPU Both-mode trees and multi-display
    // trees. Track which parent header owns the current branch run to apply the
    // correct toggle instead of blindly mapping all branches to toggles.screen.
    #[derive(Clone, Copy)]
    enum TreeOwner {
        Gpu,
        Screen,
        None,
    }
    let mut owner = TreeOwner::None;
    let mut lines: Vec<(String, String)> = Vec::with_capacity(section.lines.len());

    for (key, value) in &section.lines {
        let keep = match key.as_str() {
            "CPU" => {
                owner = TreeOwner::None;
                toggles.cpu
            }
            "GPU" => {
                owner = TreeOwner::None;
                toggles.gpu
            }
            "GPUs" => {
                owner = TreeOwner::Gpu;
                toggles.gpu
            }
            "Memory" => {
                owner = TreeOwner::None;
                toggles.memory
            }
            "Storage" => {
                owner = TreeOwner::None;
                toggles.storage
            }
            "Battery" => {
                owner = TreeOwner::None;
                toggles.battery
            }
            "Display" | "Displays" => {
                owner = TreeOwner::Screen;
                toggles.screen
            }
            k if k.starts_with("├") || k.starts_with("╰") => match owner {
                TreeOwner::Gpu => toggles.gpu,
                TreeOwner::Screen => toggles.screen,
                TreeOwner::None => true,
            },
            _ => true,
        };

        if keep {
            lines.push((key.clone(), value.clone()));
        } else if matches!(key.as_str(), "GPUs" | "Displays") {
            // Header was filtered — reset owner so its branches don't survive
            owner = TreeOwner::None;
        }
    }

    // Guard: if a "GPUs" header lost all its children somehow, strip the orphan
    if lines.last().map(|(k, _)| k.as_str()) == Some("GPUs") {
        lines.pop();
    }

    Section::new(&section.title, lines)
}

// Filter userspace section based on toggles
fn filter_userspace_section(section: &Section, toggles: &UserspaceToggles) -> Section {
    let lines: Vec<_> = section
        .lines
        .iter()
        .filter(|(key, _)| match key.as_str() {
            "User" => toggles.user,
            "Packages" => toggles.packages,
            "Terminal" => toggles.terminal,
            "Shell" => toggles.shell,
            "WM" => toggles.wm,
            "UI" => toggles.ui,
            "Editor" => toggles.editor,
            "Terminal Font" => toggles.terminal_font,
            "Colors" => toggles.colors,
            _ => true,
        })
        .cloned()
        .collect();
    Section::new(&section.title, lines)
}
