// Terminal size in cells, from the first of stdout/stderr/stdin that is a terminal
// (so `zfetch | less` still sizes to the terminal), then $COLUMNS/$LINES, then 80x24.

use std::sync::OnceLock;

fn ioctl_size(fd: i32) -> Option<(usize, usize)> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: ws is a valid winsize buffer
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0;
    (ok && ws.ws_col > 0 && ws.ws_row > 0).then_some((ws.ws_col as usize, ws.ws_row as usize))
}

// Each of $COLUMNS/$LINES applies on its own (one may be set without the other)
fn env_size(var: &str) -> Option<usize> {
    std::env::var(var).ok()?.trim().parse().ok().filter(|&n| n > 0)
}

pub fn get_terminal_size() -> (usize, usize) {
    static SIZE: OnceLock<(usize, usize)> = OnceLock::new();
    *SIZE.get_or_init(|| {
        [libc::STDOUT_FILENO, libc::STDERR_FILENO, libc::STDIN_FILENO]
            .into_iter()
            .find_map(ioctl_size)
            .unwrap_or_else(|| (env_size("COLUMNS").unwrap_or(80), env_size("LINES").unwrap_or(24)))
    })
}
