use std::sync::OnceLock;

// Fields of /etc/os-release that zfetch uses
#[derive(Debug, Default, Clone)]
pub struct OsRelease {
    pub pretty_name: Option<String>,
    pub name: Option<String>,
    pub id: Option<String>,
    // Parent distros, most specific first (e.g. "ubuntu debian")
    pub id_like: Vec<String>,
}

impl OsRelease {
    pub fn parse(content: &str) -> Self {
        let mut r = Self::default();
        for line in content.lines() {
            let Some((key, raw)) = line.trim().split_once('=') else { continue };
            let value = unquote(raw.trim());
            if value.is_empty() {
                continue;
            }
            match key {
                "PRETTY_NAME" => r.pretty_name = Some(value),
                "NAME" => r.name = Some(value),
                "ID" => r.id = Some(value.to_ascii_lowercase()),
                "ID_LIKE" => r.id_like = value.split_whitespace().map(str::to_ascii_lowercase).collect(),
                _ => {}
            }
        }
        r
    }
}

// os-release values are shell-style: optionally quoted, with backslash escapes in double quotes
fn unquote(v: &str) -> String {
    if let Some(inner) = v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return inner.to_string();
    }
    let Some(inner) = v.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return v.to_string();
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

// Parsed /etc/os-release (falling back to /usr/lib/os-release), read once
pub fn os_release() -> &'static OsRelease {
    static OS: OnceLock<OsRelease> = OnceLock::new();
    OS.get_or_init(|| {
        std::fs::read_to_string("/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
            .map(|c| OsRelease::parse(&c))
            .unwrap_or_default()
    })
}

// The OS display name
pub fn os() -> String {
    let r = os_release();
    r.pretty_name.clone().or_else(|| r.name.clone()).unwrap_or_else(|| "Linux".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_os_release() {
        let r = OsRelease::parse(
            "NAME=\"Fedora Linux\"\nID=fedora\nPRETTY_NAME=\"Fedora Linux 42 (Workstation \\\"Edition\\\")\"\n# c\nID_LIKE='rhel centos'\n",
        );
        assert_eq!(r.id.as_deref(), Some("fedora"));
        assert_eq!(r.id_like, ["rhel", "centos"]);
        assert_eq!(r.pretty_name.as_deref(), Some("Fedora Linux 42 (Workstation \"Edition\")"));
        assert_eq!(r.name.as_deref(), Some("Fedora Linux"));
    }
}
