// ASCII art selection and colorization.

use std::path::Path;

use crate::configloader::LogoKind;
use crate::modules::core::OsRelease;
use crate::visuals::asciiengine::AsciiArtColorizer;
use crate::visuals::colorcontrol::get_art_colors;

macro_rules! art {
    ($path:literal) => {
        include_str!(concat!("../assets/", $path))
    };
}

const ZFETCH_WIDE: &str = art!("default/wide.txt");
const ZFETCH_NARROW: &str = art!("default/narrow.txt");

struct Logo {
    // os-release IDs (and names accepted by `os_art = "..."`) for this logo
    ids: &'static [&'static str],
    full: &'static str,
    small: Option<&'static str>,
}

// Order matters only for names given by the user; detection matches IDs exactly.
const LOGOS: &[Logo] = &[
    Logo { ids: &["archbtw"], full: art!("distros/meme/arch-meme.txt"), small: None },
    Logo { ids: &["nixbtw"], full: art!("distros/meme/nix-meme.txt"), small: None },
    Logo {
        ids: &["omarchy"],
        full: art!("distros/full/omarchy.txt"),
        small: Some(art!("distros/small/omarchy-small.txt")),
    },
    Logo {
        ids: &["cachyos", "cachy"],
        full: art!("distros/full/cachy.txt"),
        small: Some(art!("distros/small/cachy-small.txt")),
    },
    Logo {
        ids: &["arch", "archlinux", "archarm"],
        full: art!("distros/full/arch.txt"),
        small: Some(art!("distros/small/arch-small.txt")),
    },
    Logo {
        ids: &["bazzite"],
        full: art!("distros/full/bazzite.txt"),
        small: Some(art!("distros/small/bazzite-small.txt")),
    },
    Logo {
        ids: &["aurora"],
        full: art!("distros/full/aurora.txt"),
        small: Some(art!("distros/small/aurora-small.txt")),
    },
    Logo {
        ids: &["nobara"],
        full: art!("distros/full/nobara.txt"),
        small: Some(art!("distros/small/nobara-small.txt")),
    },
    Logo {
        ids: &["fedora"],
        full: art!("distros/full/fedora.txt"),
        small: Some(art!("distros/small/fedora-small.txt")),
    },
    Logo {
        ids: &["almalinux", "alma"],
        full: art!("distros/full/alma.txt"),
        small: Some(art!("distros/small/alma-small.txt")),
    },
    Logo {
        ids: &["rhel", "redhat"],
        full: art!("distros/full/rhel.txt"),
        small: Some(art!("distros/small/rhel-small.txt")),
    },
    Logo {
        ids: &["linuxmint", "mint"],
        full: art!("distros/full/mint.txt"),
        small: Some(art!("distros/small/mint-small.txt")),
    },
    Logo {
        ids: &["pika", "pikaos"],
        full: art!("distros/full/pika.txt"),
        small: Some(art!("distros/small/pika-small.txt")),
    },
    Logo {
        ids: &["ubuntu"],
        full: art!("distros/full/ubuntu.txt"),
        small: Some(art!("distros/small/ubuntu-small.txt")),
    },
    Logo {
        ids: &["debian"],
        full: art!("distros/full/debian.txt"),
        small: Some(art!("distros/small/debian-small.txt")),
    },
    Logo {
        ids: &["nixos", "nix"],
        full: art!("distros/full/nix.txt"),
        small: Some(art!("distros/small/nix-small.txt")),
    },
    Logo {
        ids: &["gentoo"],
        full: art!("distros/full/gentoo.txt"),
        small: Some(art!("distros/small/gentoo-small.txt")),
    },
    Logo { ids: &["void"], full: art!("distros/full/void.txt"), small: Some(art!("distros/small/void-small.txt")) },
    Logo {
        ids: &["manjaro", "manjaro-arm"],
        full: art!("distros/full/manjaro.txt"),
        small: Some(art!("distros/small/manjaro-small.txt")),
    },
    Logo {
        ids: &["endeavouros", "endeavour"],
        full: art!("distros/full/endeavour.txt"),
        small: Some(art!("distros/small/endeavour-small.txt")),
    },
    Logo {
        ids: &["pop", "pop_os", "popos"],
        full: art!("distros/full/pop.txt"),
        small: Some(art!("distros/small/pop-small.txt")),
    },
    Logo {
        ids: &["zorin", "zorinos"],
        full: art!("distros/full/zorin.txt"),
        small: Some(art!("distros/small/zorin-small.txt")),
    },
    Logo {
        ids: &["rocky", "rockylinux"],
        full: art!("distros/full/rocky.txt"),
        small: Some(art!("distros/small/rocky-small.txt")),
    },
    Logo {
        ids: &["alpine"],
        full: art!("distros/full/alpine.txt"),
        small: Some(art!("distros/small/alpine-small.txt")),
    },
    Logo {
        ids: &["opensuse", "opensuse-tumbleweed", "opensuse-leap", "opensuse-slowroll", "opensuse-microos", "suse"],
        full: art!("distros/full/opensuse.txt"),
        small: Some(art!("distros/small/opensuse-small.txt")),
    },
];

// Window manager and desktop environment logos (real logos, drawn in Braille by
// tools/logo_gen.py). IDs include the WM a desktop runs on, so either name finds it.
const WM_DE_LOGOS: &[Logo] = &[
    Logo { ids: &["hyprland"], full: art!("wm/hyprland.txt"), small: Some(art!("wm/hyprland-small.txt")) },
    Logo { ids: &["sway", "swayfx"], full: art!("wm/sway.txt"), small: Some(art!("wm/sway-small.txt")) },
    Logo { ids: &["niri"], full: art!("wm/niri.txt"), small: Some(art!("wm/niri-small.txt")) },
    Logo { ids: &["i3", "i3wm"], full: art!("wm/i3.txt"), small: Some(art!("wm/i3-small.txt")) },
    Logo { ids: &["bspwm"], full: art!("wm/bspwm.txt"), small: Some(art!("wm/bspwm-small.txt")) },
    Logo { ids: &["awesome", "awesomewm"], full: art!("wm/awesome.txt"), small: Some(art!("wm/awesome-small.txt")) },
    Logo {
        ids: &["gnome", "gnome shell", "mutter"],
        full: art!("wm/gnome.txt"),
        small: Some(art!("wm/gnome-small.txt")),
    },
    Logo { ids: &["plasma", "kde plasma"], full: art!("wm/plasma.txt"), small: Some(art!("wm/plasma-small.txt")) },
    Logo { ids: &["kde", "kwin"], full: art!("wm/kde.txt"), small: Some(art!("wm/kde-small.txt")) },
    Logo { ids: &["xfce", "xfwm4"], full: art!("wm/xfce.txt"), small: Some(art!("wm/xfce-small.txt")) },
    Logo { ids: &["cinnamon", "muffin"], full: art!("wm/cinnamon.txt"), small: Some(art!("wm/cinnamon-small.txt")) },
    Logo {
        ids: &["pantheon", "gala", "elementary"],
        full: art!("wm/pantheon.txt"),
        small: Some(art!("wm/pantheon-small.txt")),
    },
];

fn find(table: &'static [Logo], id: &str) -> Option<&'static Logo> {
    let id = id.to_ascii_lowercase();
    table.iter().find(|l| l.ids.contains(&id.as_str()))
}

fn logo_by_id(id: &str) -> Option<&'static Logo> {
    find(LOGOS, id)
}
// The distro's own logo, else its closest parent's (ID_LIKE is ordered most specific first)
fn detect_logo(os: &OsRelease) -> Option<&'static Logo> {
    os.id.iter().chain(&os.id_like).find_map(|id| logo_by_id(id))
}

// Colorized art lines
pub struct Art {
    pub wide: Vec<String>,
    pub narrow: Vec<String>,
    pub small: Option<Vec<String>>,
}

pub fn colorize(art: &str) -> Vec<String> {
    AsciiArtColorizer::with_colors(art, &get_art_colors(), true).collect()
}

fn zfetch_art() -> Art {
    Art { wide: colorize(ZFETCH_WIDE), narrow: colorize(ZFETCH_NARROW), small: None }
}

fn logo_art(logo: &Logo) -> Art {
    let full = colorize(logo.full);
    Art { wide: full.clone(), narrow: full, small: logo.small.map(colorize) }
}

fn file_art(path: &Path) -> Option<Art> {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            let lines = colorize(&content);
            Some(Art { wide: lines.clone(), narrow: lines, small: None })
        }
        Err(e) => {
            eprintln!("zfetch: could not read art file {}: {e}", path.display());
            None
        }
    }
}

// The detected WM's or desktop's logo
fn detect_wm_de(kind: LogoKind) -> Option<&'static Logo> {
    let name = match kind {
        LogoKind::Wm => crate::modules::userspace::wm()?,
        _ => crate::modules::userspace::desktop_environment()?.to_string(),
    };
    find(WM_DE_LOGOS, &name)
}

// Pick the ASCII art for `kind` (animation and image kinds are drawn elsewhere; here they get
// the distro logo, used when the terminal can't show images). `name` is "auto" or a logo name.
// Detection falls back WM/DE -> distro -> zfetch; an unknown name or unreadable file -> zfetch.
pub fn select_art(kind: LogoKind, name: &str, art_file: Option<&Path>, os: &OsRelease) -> Art {
    let auto = name.eq_ignore_ascii_case("auto");
    let named = |table: &'static [Logo]| {
        let logo = find(table, name);
        if logo.is_none() {
            eprintln!("zfetch: no {} logo `{name}`, available: {}", kind.as_str(), logo_names(kind).join(", "));
        }
        logo
    };
    let logo = match kind {
        LogoKind::Zfetch => None,
        LogoKind::File => return art_file.and_then(file_art).unwrap_or_else(zfetch_art),
        LogoKind::Distro if !auto => named(LOGOS),
        LogoKind::Wm | LogoKind::De if !auto => named(WM_DE_LOGOS),
        LogoKind::Wm | LogoKind::De => detect_wm_de(kind).or_else(|| detect_logo(os)),
        LogoKind::Distro | LogoKind::Animation | LogoKind::Image => detect_logo(os),
    };
    logo.map_or_else(zfetch_art, logo_art)
}

// Names accepted as logo_name for each kind
pub fn logo_names(kind: LogoKind) -> Vec<&'static str> {
    match kind {
        LogoKind::Distro => LOGOS.iter().map(|l| l.ids[0]).collect(),
        LogoKind::Wm | LogoKind::De => WM_DE_LOGOS.iter().map(|l| l.ids[0]).collect(),
        LogoKind::Animation => crate::modules::animation::NAMES.to_vec(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(id: &str, like: &[&str]) -> OsRelease {
        OsRelease { id: Some(id.into()), id_like: like.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn detection() {
        assert_eq!(detect_logo(&os("omarchy", &["arch"])).unwrap().ids[0], "omarchy");
        assert_eq!(detect_logo(&os("endeavouros", &["arch"])).unwrap().ids[0], "endeavouros");
        assert_eq!(detect_logo(&os("manjaro", &["arch"])).unwrap().ids[0], "manjaro");
        // Derivatives without their own art fall back to the parent's
        assert_eq!(detect_logo(&os("garuda", &["arch"])).unwrap().ids[0], "arch");
        assert_eq!(detect_logo(&os("rocky", &["rhel", "centos", "fedora"])).unwrap().ids[0], "rocky");
        assert_eq!(detect_logo(&os("rhel", &["fedora"])).unwrap().ids[0], "rhel");
        assert_eq!(detect_logo(&os("pop", &["ubuntu", "debian"])).unwrap().ids[0], "pop");
        assert_eq!(detect_logo(&os("zorin", &["ubuntu", "debian"])).unwrap().ids[0], "zorin");
        assert_eq!(detect_logo(&os("kubuntu", &["ubuntu", "debian"])).unwrap().ids[0], "ubuntu");
        assert_eq!(detect_logo(&os("opensuse-tumbleweed", &["opensuse", "suse"])).unwrap().ids[0], "opensuse");
        assert_eq!(detect_logo(&os("alpine", &[])).unwrap().ids[0], "alpine");
        assert!(detect_logo(&os("someos", &[])).is_none());
    }

    #[test]
    fn wm_de_lookup() {
        assert_eq!(find(WM_DE_LOGOS, "Hyprland").unwrap().ids[0], "hyprland");
        assert_eq!(find(WM_DE_LOGOS, "GNOME Shell").unwrap().ids[0], "gnome");
        assert_eq!(find(WM_DE_LOGOS, "KWin").unwrap().ids[0], "kde");
        assert!(find(WM_DE_LOGOS, "dwl").is_none());
    }

    #[test]
    fn all_art_has_lines() {
        for l in LOGOS.iter().chain(WM_DE_LOGOS) {
            assert!(l.full.lines().count() > 2, "{:?}", l.ids);
        }
    }
}
