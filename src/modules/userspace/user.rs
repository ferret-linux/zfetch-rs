use std::ffi::CStr;

// The current user's full name (GECOS) or login name, resolved through NSS so that
// LDAP/systemd-homed users work too, not just /etc/passwd.
pub fn user() -> Option<String> {
    let uid = unsafe { libc::getuid() };
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    let mut buf = vec![0 as libc::c_char; 4096];

    loop {
        // SAFETY: buffers are valid for the given sizes; result is checked before use
        let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut result) };
        if rc == libc::ERANGE && buf.len() < 1 << 20 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        break;
    }

    if result.is_null() {
        return std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).ok().filter(|u| !u.is_empty());
    }

    // SAFETY: getpwuid_r succeeded, so the string pointers are valid NUL-terminated strings in buf
    let cstr =
        |p: *const libc::c_char| (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
    let full_name =
        cstr(pwd.pw_gecos).and_then(|g| g.split(',').next().map(|s| s.trim().to_string())).filter(|n| !n.is_empty());
    full_name.or_else(|| cstr(pwd.pw_name))
}
