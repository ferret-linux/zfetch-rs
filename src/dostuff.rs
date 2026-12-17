// Gathers all enabled modules into the three sections.
//
// Anything that may block (subprocesses on cache misses, /proc scans, statvfs on slow mounts,
// DRM ioctls, package databases) runs on its own scoped thread; cheap modules (a syscall or a
// tiny file) run inline while those threads work. Modules that detect nothing are hidden.

use std::thread;

use crate::configloader::Config;
use crate::modules::{core, font, hardware, userspace};
use crate::visuals::renderer::Section;

type Rows = Vec<(String, String)>;

fn row(rows: &mut Rows, key: &str, value: Option<String>) {
    if let Some(v) = value.filter(|v| !v.is_empty()) {
        rows.push((key.to_string(), v));
    }
}

pub fn load_sections(config: &Config) -> (Section, Section, Section) {
    let (c, h, u) = (&config.core, &config.hardware, &config.userspace);

    thread::scope(|s| {
        // Slow or possibly blocking work first, so it overlaps with everything else
        let spawn = |on: bool, f: fn() -> Option<String>| on.then(|| s.spawn(f));
        let font = spawn(u.terminal_font, font::terminal_font_display);
        let packages = spawn(u.packages, userspace::packages);
        let shell = spawn(u.shell, || Some(userspace::shell()));
        let storage = spawn(h.storage, hardware::storage);
        let wm = spawn(u.wm, userspace::wm);
        let ui = spawn(u.ui, userspace::ui);
        let gpu = h.gpu.then(|| s.spawn(hardware::gpu));
        let screen = h.screen.then(|| s.spawn(hardware::screen));

        let join = |handle: Option<thread::ScopedJoinHandle<'_, Option<String>>>| handle.and_then(|t| t.join().ok().flatten());
        let inline = |on: bool, f: fn() -> Option<String>| if on { f() } else { None };

        let mut core_rows = Rows::new();
        row(&mut core_rows, "OS", c.os.then(core::os));
        row(&mut core_rows, "Kernel", inline(c.kernel, core::kernel));
        row(&mut core_rows, "Platform", inline(c.platform, core::platform));
        row(&mut core_rows, "Uptime", inline(c.uptime, core::uptime));
        row(&mut core_rows, "Init", inline(c.init, core::init));
        row(&mut core_rows, "OS Age", inline(c.os_age, core::os_age));

        let mut hw_rows = Rows::new();
        row(&mut hw_rows, "CPU", inline(h.cpu, hardware::cpu));
        if let Some(info) = gpu.and_then(|t| t.join().ok()) {
            hw_rows.extend(hardware::format_gpu_display(&info, h.gpu_display));
        }
        row(&mut hw_rows, "Memory", inline(h.memory, hardware::memory));
        row(&mut hw_rows, "Storage", join(storage));
        row(&mut hw_rows, "Battery", inline(h.battery, hardware::battery));
        if let Some(displays) = screen.and_then(|t| t.join().ok()) {
            hw_rows.extend(displays);
        }

        let mut us_rows = Rows::new();
        row(&mut us_rows, "User", inline(u.user, userspace::user));
        row(&mut us_rows, "Packages", join(packages));
        row(&mut us_rows, "Terminal", u.terminal.then(|| userspace::terminal().to_string()));
        row(&mut us_rows, "Shell", join(shell));
        row(&mut us_rows, "WM", join(wm));
        row(&mut us_rows, "UI", join(ui));
        row(&mut us_rows, "Editor", inline(u.editor, userspace::editor));
        row(&mut us_rows, "Terminal Font", join(font));
        row(&mut us_rows, "Colors", u.colors.then(|| userspace::colors(u.colors_style)));

        (
            Section::new("Core", core_rows),
            Section::new("Hardware", hw_rows),
            Section::new("Userspace", us_rows),
        )
    })
}
