// zfetch by Zodium Project

mod cache;
mod configloader;
mod dbus;
mod dostuff;
mod helpers;
mod modules;
mod prettyconfig;
mod themes;
mod visuals;

use std::io::Write;
use std::path::PathBuf;

use clap::{ArgAction, Parser};
use configloader::{ArtPosition, OsArtSetting};

/// A beautiful, fast system info fetcher
#[derive(Parser)]
#[command(name = "zfetch", version, disable_version_flag = true)]
struct Args {
    /// Show distro art: auto-detect, or force a specific one (e.g. --os arch)
    #[arg(short = 'o', long = "os", num_args = 0..=1, default_missing_value = "auto", value_name = "DISTRO")]
    os_art: Option<String>,

    /// Re-detect cached values (GPU, shell version, WM/desktop shell, font, package counts)
    #[arg(short = 'r', long = "refresh")]
    refresh: bool,

    /// Show an image instead of ASCII art (Kitty graphics protocol); optional path
    #[arg(short = 'i', long = "image", num_args = 0..=1, default_missing_value = "", value_name = "PATH")]
    image: Option<String>,

    /// Open the interactive config editor
    #[arg(short = 'c', long = "config")]
    config: bool,

    /// Print the default, fully commented config file
    #[arg(long = "print-config")]
    print_config: bool,

    /// Print version
    #[arg(short = 'v', long = "version", action = ArgAction::Version)]
    version: Option<bool>,
}

fn main() {
    let args = Args::parse();

    if args.print_config {
        print!("{}", configloader::DEFAULT_CONFIG);
        return;
    }

    if args.config {
        if let Err(e) = prettyconfig::run() {
            eprintln!("zfetch: config editor failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    cache::set_force_refresh(args.refresh);

    let config = dostuff::timed("config", configloader::load_config);
    visuals::colorcontrol::set_colors(config.colors);
    visuals::renderer::set_box_styles(config.box_style, config.border_line_style);
    helpers::set_nerd_font_override(config.nerd_fonts);

    let (core, hardware, userspace) = dostuff::timed("all modules", || dostuff::load_sections(&config));
    dostuff::timed("cache flush", cache::flush);

    let sections: Vec<_> = [core, hardware, userspace].into_iter().filter(|s| !s.lines.is_empty()).collect();

    let art_right = config.art_position == ArtPosition::Right;

    let image_arg = args.image.as_deref();
    if image_arg.is_some() || config.image {
        // An explicit CLI path wins; otherwise the configured path; otherwise the built-in image
        let image_path: Option<PathBuf> = match image_arg {
            Some(p) if !p.is_empty() => Some(configloader::expand_home_path(p)),
            _ => config.image_path.clone(),
        };
        if modules::image::terminal_supports_kitty_graphics() {
            visuals::imagerender::draw_image_layout(&sections, image_path.as_deref(), art_right);
            return;
        }
        eprintln!("zfetch: this terminal does not support the Kitty graphics protocol, showing ASCII art");
    }

    let os_art = match args.os_art {
        Some(name) => name.parse().unwrap_or(OsArtSetting::Auto),
        None => config.os_art.clone(),
    };
    let art = modules::ascii::select_art(config.custom_art.as_deref(), &os_art, modules::core::os_release());

    let mut output = dostuff::timed("render", || {
        visuals::renderer::draw_layout(&art.wide, &art.narrow, &sections, art.small.as_deref(), art_right)
    });
    // https://no-color.org: any non-empty NO_COLOR disables colors
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        output = visuals::renderer::strip_sgr(&output);
    }
    let mut out = std::io::stdout().lock();
    // A closed pipe (e.g. `zfetch | head`) is not an error worth reporting
    let _ = out.write_all(output.as_bytes()).and_then(|_| out.flush());
}
