// Terminal size in cells, from the first of stdout/stderr/stdin that is a terminal
// (so `zfetch | less` still sizes to the terminal), then $COLUMNS/$LINES, then 80x24.

use std::sync::OnceLock;

fn ioctl_size(fd: i32) -> Option<(usize, usize)> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: ws is a valid winsize buffer
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0;
    (ok && ws.ws_col > 0 && ws.ws_row > 0).then_some((ws.ws_col as usize, ws.ws_row as usize))
}

pub fn get_terminal_size() -> (usize, usize) {
    static SIZE: OnceLock<(usize, usize)> = OnceLock::new();
    *SIZE.get_or_init(|| {
        [libc::STDOUT_FILENO, libc::STDERR_FILENO, libc::STDIN_FILENO]
            .into_iter()
            .find_map(ioctl_size)
            .or_else(|| {
                let cols = std::env::var("COLUMNS").ok()?.parse().ok()?;
                let rows = std::env::var("LINES").ok()?.parse().ok()?;
                Some((cols, rows))
            })
            .unwrap_or((80, 24))
    })
}
