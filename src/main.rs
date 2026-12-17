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
use configloader::{ArtPosition, LogoKind};

/// A beautiful, fast system info fetcher
#[derive(Parser)]
#[command(name = "zfetch", version, disable_version_flag = true)]
struct Args {
    /// Show a distro logo: detected, or a specific one (e.g. --os arch)
    #[arg(short = 'o', long = "os", num_args = 0..=1, default_missing_value = "auto", value_name = "DISTRO", group = "art")]
    os: Option<String>,

    /// Show a window manager logo: detected, or a specific one (e.g. --wm hyprland)
    #[arg(long = "wm", num_args = 0..=1, default_missing_value = "auto", value_name = "WM", group = "art")]
    wm: Option<String>,

    /// Show a desktop environment logo: detected, or a specific one (e.g. --de gnome)
    #[arg(long = "de", num_args = 0..=1, default_missing_value = "auto", value_name = "DE", group = "art")]
    de: Option<String>,

    /// Play a built-in animation (kitty, ghostty); optional name, see --list-logos
    #[arg(short = 'a', long = "animation", num_args = 0..=1, default_missing_value = "auto", value_name = "NAME", group = "art")]
    animation: Option<String>,

    /// Re-detect cached values (GPU, shell version, WM/desktop shell, font, package counts)
    #[arg(short = 'r', long = "refresh")]
    refresh: bool,

    /// Show an image or GIF instead of ASCII art (Kitty graphics protocol); optional path
    #[arg(short = 'i', long = "image", num_args = 0..=1, default_missing_value = "", value_name = "PATH", group = "art")]
    image: Option<String>,

    /// List the names accepted for each logo kind and animation
    #[arg(long = "list-logos")]
    list_logos: bool,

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

    if args.list_logos {
        for kind in LogoKind::ALL.into_iter().filter(|k| k.has_names() && *k != LogoKind::De) {
            let label = if kind == LogoKind::Wm { "wm / de" } else { kind.as_str() };
            println!("{label}: {}", modules::ascii::logo_names(kind).join(", "));
        }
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

    // What to draw: a command-line choice wins over the config
    let (kind, name) = match (&args.os, &args.wm, &args.de, &args.animation, &args.image) {
        (Some(n), ..) => (LogoKind::Distro, n.to_ascii_lowercase()),
        (_, Some(n), ..) => (LogoKind::Wm, n.to_ascii_lowercase()),
        (_, _, Some(n), ..) => (LogoKind::De, n.to_ascii_lowercase()),
        (.., Some(n), _) => (LogoKind::Animation, n.to_ascii_lowercase()),
        (.., Some(_)) => (LogoKind::Image, String::new()),
        _ => (config.logo, config.logo_name.clone()),
    };

    if matches!(kind, LogoKind::Animation | LogoKind::Image) {
        // An explicit CLI path wins; otherwise the configured path; otherwise the built-in image
        let image_path: Option<PathBuf> = match args.image.as_deref() {
            Some(p) if !p.is_empty() => Some(configloader::expand_home_path(p)),
            _ => config.image_path.clone(),
        };
        let source = match (kind, &image_path) {
            (LogoKind::Animation, _) => modules::image::Source::Animation(&name),
            (_, Some(path)) => modules::image::Source::File(path),
            _ => modules::image::Source::Builtin,
        };
        if modules::image::source_supported(&source) {
            visuals::imagerender::draw_image_layout(&sections, &source, art_right);
            return;
        }
        let what = if kind == LogoKind::Animation { "play animations" } else { "show images" };
        eprintln!("zfetch: this terminal can't {what} (Kitty graphics protocol), showing the distro logo");
    }

    let art = modules::ascii::select_art(kind, &name, config.art_file.as_deref(), modules::core::os_release());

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
