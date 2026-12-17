![zfetch Logo](https://raw.githubusercontent.com/zodium-project/zfetch-rs/refs/heads/stable/zfetch.png)

Official Fetch Script/Application on Zodium Project.

Why use zfetch ?
1. written in rust .
2. minimal .
3. looks good .
4. easy to configure ( has a tui menu to configure looks) .
5. has multiple build in themes .
6. resizes itself accoring to terminals dimentions.

## Command Line Arguments

| Argument | Description |
|----------|-------------|
| `-o, --os [DISTRO]` | Show a distro logo: detected, or a specific one (e.g. `--os arch`) |
| `--wm [WM]` | Show a window manager logo: detected, or a specific one (e.g. `--wm hyprland`) |
| `--de [DE]` | Show a desktop environment logo: detected, or a specific one (e.g. `--de gnome`) |
| `-a, --animation [NAME]` | Play a built-in animation in kitty / ghostty (orbit, rings, pulse, lava, donut) |
| `--list-logos` | List every distro, WM/DE logo and animation name |
| `-i, --image [PATH]` | Show an image instead of ASCII art (Kitty graphics protocol: kitty, ghostty, wezterm, konsole). Optional path. Animated GIFs keep playing in kitty and ghostty after zfetch exits |
| `-c, --config` | Open the interactive config editor |
| `-r, --refresh` | Re-detect cached values (GPU, shell version, WM/desktop shell, font, package counts) |
| `--print-config` | Print the default, fully commented config file |
| `-v, --version` | Print the version |

### Environment

| Variable | Effect |
|----------|--------|
| `NO_COLOR` | Any non-empty value disables colors ([no-color.org](https://no-color.org)) |
| `ZFETCH_TIMINGS=1` | Print how long each module took, and when it finished, to stderr |

## Configuration

Configure through the editor (`zfetch -c`) or by hand in `~/.config/zfetch/config.toml`
(`$XDG_CONFIG_HOME/zfetch/config.toml`). The file is optional and every key in it is optional.

To start from the commented defaults:

```sh
mkdir -p ~/.config/zfetch && zfetch --print-config > ~/.config/zfetch/config.toml
```

The file is strict TOML: an unknown key or an invalid value is reported with its line and column,
and zfetch falls back to the defaults rather than guessing. A short example:

```toml
[display]
logo = "wm"              # zfetch | distro | wm | de | animation | file | image
logo_name = "auto"       # detected, or a name: "arch", "hyprland", "gnome", "orbit", ...
box_style = "square"     # "rounded" | "square"
nerd_fonts = "auto"      # "auto" | "on" | "off"

[colors]
theme = "catppuccin"
key = "#cba6f7"          # per-element override
art = ["#f38ba8", "#fab387"]

[hardware]
gpu_display = "both"     # "auto" | "igpu" | "dgpu" | "both"
battery = false
```

The config editor writes back into your file and keeps your comments and any settings it doesn't manage.

## Cache

Values that are expensive to detect are kept in `~/.cache/zfetch/cache`. Each one is tied to what it was
computed from (boot ID, the shell binary, the terminal's config, the login session), so it is refreshed
automatically when that changes. `zfetch -r` forces a refresh.

## Contributing

PR's and Bug reports are welcome , contributions will be accepted .

## Installation

To install zfetch, clone this repo and use the following command from the root of the project:

```
cargo install --path .
```
or 
```
you can use the provided precompiled binary in release section.
```
## Credits 

Slowfetch => zfetch is a fork of slowfetch , you can find slowfetch at : https://github.com/tuibird/slowfetch

## Screenshots

![zfetch preview 1](https://raw.githubusercontent.com/zodium-project/zfetch-rs/refs/heads/stable/preview-1.png)

![zfetch preview 2](https://raw.githubusercontent.com/zodium-project/zfetch-rs/refs/heads/stable/preview-2.png)

![zfetch preview 3](https://raw.githubusercontent.com/zodium-project/zfetch-rs/refs/heads/stable/preview-3.png)