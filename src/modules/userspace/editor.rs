use crate::helpers::icon;

// Pretty names for common editors, by executable name
fn display_name(cmd: &str) -> String {
    let name = cmd.rsplit('/').next().unwrap_or(cmd);
    match name {
        "nvim" => "Neovim",
        "vim" => "Vim",
        "vi" => "Vi",
        "hx" | "helix" => "Helix",
        "kak" => "Kakoune",
        "emacs" | "emacsclient" => "Emacs",
        "nano" => "Nano",
        "micro" => "Micro",
        "code" | "code-oss" | "codium" => "VS Code",
        "zed" | "zeditor" | "zed-editor" => "Zed",
        "subl" => "Sublime Text",
        "gedit" => "gedit",
        "gnome-text-editor" => "GNOME Text Editor",
        "kate" => "Kate",
        "msedit" | "edit" => "Edit",
        _ => return name.to_string(),
    }
    .to_string()
}

// $VISUAL / $EDITOR may contain arguments ("code --wait"): only the program counts
fn editor_from(var: &str) -> Option<String> {
    let value = std::env::var(var).ok()?;
    let cmd = value.split_whitespace().next()?;
    Some(display_name(cmd))
}

// The user's preferred editor(s) from $VISUAL and $EDITOR
pub fn editor() -> Option<String> {
    match (editor_from("VISUAL"), editor_from("EDITOR")) {
        (Some(v), Some(e)) if v != e => Some(format!("{} {} | {} {}", icon("󰍹", "GUI:"), v, icon("", "TUI:"), e)),
        (Some(v), _) => Some(v),
        (None, e) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::display_name;

    #[test]
    fn names() {
        assert_eq!(display_name("/usr/bin/nvim"), "Neovim");
        assert_eq!(display_name("omarchy-launch-editor"), "omarchy-launch-editor");
    }
}
