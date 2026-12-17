// Gathers all enabled modules into the three sections.
//
// Anything that may block (subprocesses on cache misses, /proc scans, statvfs on slow mounts, D-Bus,
// DRM ioctls, package databases) runs on its own scoped thread; cheap modules (a syscall or a
// tiny file) run inline while those threads work. Modules that detect nothing are hidden.

use std::thread;

use crate::configloader::Config;
use crate::modules::{core, font, hardware, userspace};
use crate::visuals::renderer::Section;

type Rows = Vec<(String, String)>;

// `ZFETCH_TIMINGS=1` prints, for each module, how long it took and when it finished (relative to
// the first timed step) to stderr, to find the slow detections and the critical path
pub fn timed<T>(name: &str, f: impl FnOnce() -> T) -> T {
    use std::sync::OnceLock;
    use std::time::Instant;
    static ORIGIN: OnceLock<Option<Instant>> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(|| {
        std::env::var_os("ZFETCH_TIMINGS").is_some_and(|v| !v.is_empty() && v != "0").then(Instant::now)
    });
    let Some(origin) = origin else { return f() };
    let start = Instant::now();
    let out = f();
    let end = Instant::now();
    eprintln!("{:>9.1?} {:>9.1?}  {name}", end - start, end - origin);
    out
}

fn row(rows: &mut Rows, key: &str, value: Option<String>) {
    if let Some(v) = value.filter(|v| !v.is_empty()) {
        rows.push((key.to_string(), v));
    }
}

pub fn load_sections(config: &Config) -> (Section, Section, Section) {
    let (c, h, u) = (&config.core, &config.hardware, &config.userspace);

    thread::scope(|s| {
        // Possibly slow or blocking work first, longest first, so it overlaps with everything else
        let spawn =
            |on: bool, name: &'static str, f: fn() -> Option<String>| on.then(|| s.spawn(move || timed(name, f)));
        let battery = spawn(h.battery, "battery", hardware::battery);
        let packages = spawn(u.packages, "packages", userspace::packages);
        let screen = h.screen.then(|| s.spawn(|| timed("screen", hardware::screen)));
        let storage = spawn(h.storage, "storage", hardware::storage);
        let ui = spawn(u.ui, "ui", userspace::ui);
        let wm = spawn(u.wm, "wm", userspace::wm);
        let shell = spawn(u.shell, "shell", || Some(userspace::shell()));
        let font = spawn(u.terminal_font, "terminal font", font::terminal_font_display);
        let gpu = h.gpu.then(|| s.spawn(|| timed("gpu", hardware::gpu)));

        // Cheap modules run here meanwhile, all of them before the first join
        let inline = |on: bool, name: &str, f: fn() -> Option<String>| if on { timed(name, f) } else { None };
        let os = inline(c.os, "os", || Some(core::os()));
        let kernel = inline(c.kernel, "kernel", core::kernel);
        let platform = inline(c.platform, "platform", core::platform);
        let uptime = inline(c.uptime, "uptime", core::uptime);
        let init = inline(c.init, "init", core::init);
        let os_age = inline(c.os_age, "os_age", core::os_age);
        let cpu = inline(h.cpu, "cpu", hardware::cpu);
        let memory = inline(h.memory, "memory", hardware::memory);
        let user = inline(u.user, "user", userspace::user);
        let terminal = inline(u.terminal, "terminal", || Some(userspace::terminal().to_string()));
        let editor = inline(u.editor, "editor", userspace::editor);
        let colors = u.colors.then(|| userspace::colors(u.colors_style));

        let join =
            |handle: Option<thread::ScopedJoinHandle<'_, Option<String>>>| handle.and_then(|t| t.join().ok().flatten());

        let mut core_rows = Rows::new();
        row(&mut core_rows, "OS", os);
        row(&mut core_rows, "Kernel", kernel);
        row(&mut core_rows, "Platform", platform);
        row(&mut core_rows, "Uptime", uptime);
        row(&mut core_rows, "Init", init);
        row(&mut core_rows, "OS Age", os_age);

        let mut hw_rows = Rows::new();
        row(&mut hw_rows, "CPU", cpu);
        if let Some(info) = gpu.and_then(|t| t.join().ok()) {
            hw_rows.extend(hardware::format_gpu_display(&info, h.gpu_display));
        }
        row(&mut hw_rows, "Memory", memory);
        row(&mut hw_rows, "Storage", join(storage));
        row(&mut hw_rows, "Battery", join(battery));
        if let Some(displays) = screen.and_then(|t| t.join().ok()) {
            hw_rows.extend(displays);
        }

        let mut us_rows = Rows::new();
        row(&mut us_rows, "User", user);
        row(&mut us_rows, "Packages", join(packages));
        row(&mut us_rows, "Terminal", terminal);
        row(&mut us_rows, "Shell", join(shell));
        row(&mut us_rows, "WM", join(wm));
        row(&mut us_rows, "UI", join(ui));
        row(&mut us_rows, "Editor", editor);
        row(&mut us_rows, "Terminal Font", join(font));
        row(&mut us_rows, "Colors", colors);

        (Section::new("Core", core_rows), Section::new("Hardware", hw_rows), Section::new("Userspace", us_rows))
    })
}
