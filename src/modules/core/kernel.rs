use std::ffi::CStr;
use std::sync::OnceLock;

// (release, machine) from a single uname(2) call
fn uname() -> &'static (String, String) {
    static UNAME: OnceLock<(String, String)> = OnceLock::new();
    UNAME.get_or_init(|| {
        let mut u: libc::utsname = unsafe { std::mem::zeroed() };
        // SAFETY: u is a valid utsname buffer
        if unsafe { libc::uname(&mut u) } != 0 {
            return (String::new(), String::new());
        }
        // SAFETY: uname NUL-terminates every field
        let field = |f: &[libc::c_char]| unsafe { CStr::from_ptr(f.as_ptr()) }.to_string_lossy().into_owned();
        (field(&u.release), field(&u.machine))
    })
}

// Make a kernel release more readable: drop the architecture suffix (".x86_64"),
// distro build tags (".fc43", ".el9") and numeric-only build numbers ("-200"),
// while keeping named flavours ("-cachyos", "-arch1-1").
pub fn tidy_release(release: &str) -> &str {
    const ARCHES: &[&str] = &[
        "x86_64",
        "i686",
        "i386",
        "aarch64",
        "armv7l",
        "armv7hl",
        "armv6l",
        "ppc64le",
        "ppc64",
        "s390x",
        "riscv64",
        "loongarch64",
        "noarch",
    ];
    let mut s = release;
    if let Some((rest, arch)) = s.rsplit_once('.') {
        if ARCHES.contains(&arch) {
            s = rest;
        }
    }
    if let Some((rest, tag)) = s.rsplit_once('.') {
        let b = tag.as_bytes();
        if b.len() >= 3 && b[..2].iter().all(u8::is_ascii_alphabetic) && b[2..].iter().all(u8::is_ascii_digit) {
            s = rest;
        }
    }
    if let Some((rest, suffix)) = s.rsplit_once('-') {
        if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) && rest.contains('.') {
            s = rest;
        }
    }
    s
}

// Kernel release
pub fn kernel() -> Option<String> {
    let release = &uname().0;
    (!release.is_empty()).then(|| tidy_release(release).to_string())
}

// Machine architecture
pub fn platform() -> Option<String> {
    let machine = &uname().1;
    (!machine.is_empty()).then(|| machine.clone())
}

#[cfg(test)]
mod tests {
    use super::tidy_release;

    #[test]
    fn releases() {
        assert_eq!(tidy_release("6.14.6-200.fc42.x86_64"), "6.14.6");
        assert_eq!(tidy_release("5.14.0-427.el9.x86_64"), "5.14.0");
        assert_eq!(tidy_release("6.12.1-arch1-1"), "6.12.1-arch1");
        assert_eq!(tidy_release("6.15.2-2-cachyos"), "6.15.2-2-cachyos");
        assert_eq!(tidy_release("7.3.6-17-omarchy"), "7.3.6-17-omarchy");
        assert_eq!(tidy_release("6.1.0-18-amd64"), "6.1.0-18-amd64");
        assert_eq!(tidy_release("6.8.0"), "6.8.0");
    }
}
