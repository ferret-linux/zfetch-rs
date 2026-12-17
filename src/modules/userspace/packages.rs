// Installed package counts for every package manager present on the system.
// Managers are counted in parallel by reading their databases directly (no subprocesses except
// nix closures and legacy rpm). Counts are cached against the database's mtime where that
// reliably changes on every install/removal, and nix closures per profile generation.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use memchr::memmem;

use crate::cache;
use crate::helpers::command_output;

type Counter = fn() -> Option<usize>;

// (nerd icon, plain label, marker path that must exist, counter)
fn managers() -> Vec<(&'static str, &'static str, PathBuf, Counter)> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    vec![
        ("󰮯", "pacman", PathBuf::from("/etc/pacman.conf"), pacman),
        ("󰕈", "dpkg", PathBuf::from("/var/lib/dpkg/status"), dpkg),
        ("", "rpm", PathBuf::from("/usr/lib/sysimage/rpm"), rpm),
        ("", "rpm", PathBuf::from("/var/lib/rpm"), rpm_legacy_path),
        ("", "xbps", PathBuf::from("/var/db/xbps"), xbps),
        ("", "portage", PathBuf::from("/var/db/pkg"), portage),
        ("", "apk", PathBuf::from("/lib/apk/db/installed"), apk),
        ("", "eopkg", PathBuf::from("/var/lib/eopkg/package"), eopkg),
        ("", "slackpkg", PathBuf::from("/var/lib/pkgtools/packages"), slackware),
        ("", "opkg", PathBuf::from("/usr/lib/opkg/info"), opkg),
        ("󱄅", "nix-system", PathBuf::from("/run/current-system/sw"), nix_system),
        ("󱄅", "nix-user", home.join(".nix-profile"), nix_user),
        ("", "flatpak", PathBuf::from("/"), flatpak),
        ("", "snap", PathBuf::from("/snap"), snap),
        ("", "brew", PathBuf::from("/"), brew),
        ("󱑢", "appimage", home.join("Applications"), appimages),
    ]
}

pub fn packages() -> Option<String> {
    let managers: Vec<_> = managers().into_iter().filter(|(_, _, marker, _)| marker.exists()).collect();

    let counts: Vec<Option<usize>> = std::thread::scope(|s| {
        let handles: Vec<_> =
            managers.iter().map(|(_, label, _, count)| s.spawn(move || crate::dostuff::timed(label, *count))).collect();
        handles.into_iter().map(|h| h.join().ok().flatten()).collect()
    });

    let parts: Vec<String> = managers
        .iter()
        .zip(counts)
        .filter_map(|((nerd, label, _, _), count)| {
            let count = count.filter(|&c| c > 0)?;
            let plain = format!("({label})");
            Some(format!("{} {count}", if crate::helpers::nerd_fonts() { nerd.to_string() } else { plain }))
        })
        .collect();

    (!parts.is_empty()).then(|| parts.join(" | "))
}

// A count that only changes when `db` (a package-per-entry directory, or a database file that is
// rewritten on every change) is modified: cached against its mtime and size. Not used where
// changes can bypass that (sqlite WAL, nested per-category directories).
fn cached_count(db: &Path, count: impl FnOnce(&Path) -> Option<usize>) -> Option<usize> {
    let key = format!("pkg:{}", db.display());
    cache::get_or_compute(&key, &cache::file_fingerprint(db), || count(db).map(|c| c.to_string()))?.parse().ok()
}

fn count_dirs(path: impl AsRef<Path>) -> Option<usize> {
    Some(fs::read_dir(path).ok()?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).count())
}

fn count_files_with_suffix(path: impl AsRef<Path>, suffix: &[u8]) -> Option<usize> {
    Some(fs::read_dir(path).ok()?.flatten().filter(|e| e.file_name().as_encoded_bytes().ends_with(suffix)).count())
}

// ---- system package managers ----

// pacman's local DB location, honouring DBPath / RootDir in pacman.conf
fn pacman_db_path(conf: &str) -> PathBuf {
    let mut db_path = None;
    let mut root_dir = None;
    for line in conf.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "DBPath" => db_path = Some(v.trim().to_string()),
                "RootDir" => root_dir = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }
    match (db_path, root_dir) {
        (Some(db), _) => Path::new(&db).join("local"),
        (None, Some(root)) => Path::new(&root).join("var/lib/pacman/local"),
        (None, None) => PathBuf::from("/var/lib/pacman/local"),
    }
}

fn pacman() -> Option<usize> {
    let conf = fs::read_to_string("/etc/pacman.conf").unwrap_or_default();
    cached_count(&pacman_db_path(&conf), |p| count_dirs(p))
}

// Every installed package (including held and pending-removal ones) has "Status: <want> ok installed"
fn dpkg_count(status: &[u8]) -> usize {
    memmem::find_iter(status, b" ok installed\n").count()
}

fn dpkg() -> Option<usize> {
    cached_count(Path::new("/var/lib/dpkg/status"), |p| Some(dpkg_count(&fs::read(p).ok()?)))
}

// Count rows of rpmdb.sqlite's Packages table via the system libsqlite3 (always present on rpm
// systems), loaded at runtime so zfetch doesn't link against it.
fn count_rpm_sqlite(db_path: &Path) -> Option<usize> {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_void};

    const SQLITE_OK: c_int = 0;
    const SQLITE_ROW: c_int = 100;
    const SQLITE_OPEN_READONLY: c_int = 0x1;

    type OpenV2 = unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
    type PrepareV2 =
        unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int;
    type Step = unsafe extern "C" fn(*mut c_void) -> c_int;
    type ColumnInt64 = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
    type Finalize = unsafe extern "C" fn(*mut c_void) -> c_int;
    type Close = unsafe extern "C" fn(*mut c_void) -> c_int;

    struct Lib(*mut c_void);
    impl Drop for Lib {
        fn drop(&mut self) {
            unsafe { libc::dlclose(self.0) };
        }
    }

    let lib = unsafe { libc::dlopen(c"libsqlite3.so.0".as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    if lib.is_null() {
        return None;
    }
    let lib = Lib(lib);
    let sym = |name: &std::ffi::CStr| {
        let p = unsafe { libc::dlsym(lib.0, name.as_ptr()) };
        (!p.is_null()).then_some(p)
    };

    // SAFETY: the symbols come from libsqlite3 and have these C signatures
    let (open, prepare, step, column, finalize, close) = unsafe {
        (
            std::mem::transmute::<*mut c_void, OpenV2>(sym(c"sqlite3_open_v2")?),
            std::mem::transmute::<*mut c_void, PrepareV2>(sym(c"sqlite3_prepare_v2")?),
            std::mem::transmute::<*mut c_void, Step>(sym(c"sqlite3_step")?),
            std::mem::transmute::<*mut c_void, ColumnInt64>(sym(c"sqlite3_column_int64")?),
            std::mem::transmute::<*mut c_void, Finalize>(sym(c"sqlite3_finalize")?),
            std::mem::transmute::<*mut c_void, Close>(sym(c"sqlite3_close")?),
        )
    };

    let path = CString::new(db_path.as_os_str().as_encoded_bytes()).ok()?;
    let mut db = std::ptr::null_mut();
    unsafe {
        if open(path.as_ptr(), &mut db, SQLITE_OPEN_READONLY, std::ptr::null()) != SQLITE_OK {
            close(db);
            return None;
        }
        // Sigmd5 has one row per real package (gpg-pubkey pseudo-packages have no payload digest)
        let sql = c"SELECT count(*) FROM Sigmd5";
        let mut stmt = std::ptr::null_mut();
        if prepare(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) != SQLITE_OK {
            close(db);
            return None;
        }
        let count = (step(stmt) == SQLITE_ROW).then(|| column(stmt, 0).max(0) as usize);
        finalize(stmt);
        close(db);
        count
    }
}

fn rpm() -> Option<usize> {
    count_rpm_sqlite(Path::new("/usr/lib/sysimage/rpm/rpmdb.sqlite"))
}

fn rpm_legacy_path() -> Option<usize> {
    // Only when the modern location doesn't exist (otherwise it's the same DB twice)
    if Path::new("/usr/lib/sysimage/rpm").exists() {
        return None;
    }
    count_rpm_sqlite(Path::new("/var/lib/rpm/rpmdb.sqlite")).or_else(|| {
        // Old Berkeley DB format: only rpm itself can read it
        let out = command_output("rpm", &["-qa"], Duration::from_secs(3))?;
        Some(memchr::memchr_iter(b'\n', &out).count())
    })
}

fn xbps() -> Option<usize> {
    let pkgdb = fs::read_dir("/var/db/xbps").ok()?.flatten().find(|e| {
        e.file_name().to_string_lossy().starts_with("pkgdb-") && e.file_name().to_string_lossy().ends_with(".plist")
    })?;
    cached_count(&pkgdb.path(), |p| Some(memmem::find_iter(&fs::read(p).ok()?, b"<string>installed</string>").count()))
}

// /var/db/pkg/<category>/<package>-<version>/
fn portage() -> Option<usize> {
    Some(
        fs::read_dir("/var/db/pkg")
            .ok()?
            .flatten()
            .filter(|c| c.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|c| count_dirs(c.path()))
            .sum(),
    )
}

fn apk() -> Option<usize> {
    cached_count(Path::new("/lib/apk/db/installed"), |p| {
        Some(fs::read(p).ok()?.split(|&b| b == b'\n').filter(|l| l.starts_with(b"P:")).count())
    })
}

fn eopkg() -> Option<usize> {
    cached_count(Path::new("/var/lib/eopkg/package"), |p| count_dirs(p))
}

fn slackware() -> Option<usize> {
    cached_count(Path::new("/var/lib/pkgtools/packages"), |p| Some(fs::read_dir(p).ok()?.count()))
}

fn opkg() -> Option<usize> {
    cached_count(Path::new("/usr/lib/opkg/info"), |p| count_files_with_suffix(p, b".control"))
}

// ---- nix ----

fn canonical(path: &Path) -> Option<String> {
    Some(fs::canonicalize(path).ok()?.to_string_lossy().into_owned())
}

// Number of store paths in a closure; cached per profile generation (its store path)
fn nix_closure(profile: &Path, key: &str) -> Option<usize> {
    let target = canonical(profile)?;
    let value = cache::get_or_compute(key, &target, || {
        let out = command_output("nix-store", &["--query", "--requisites", &target], Duration::from_secs(5))?;
        Some(memchr::memchr_iter(b'\n', &out).count().to_string())
    })?;
    value.parse().ok()
}

fn nix_system() -> Option<usize> {
    nix_closure(Path::new("/run/current-system/sw"), "nix:system")
}

fn nix_user() -> Option<usize> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let profile = home.join(".nix-profile");
    // `nix profile` manifests list the installed elements directly
    if let Ok(manifest) = fs::read(profile.join("manifest.json")) {
        return Some(memmem::find_iter(&manifest, b"\"storePaths\"").count());
    }
    nix_closure(&profile, "nix:user")
}

// ---- user-level package sources ----

fn flatpak() -> Option<usize> {
    let mut apps = std::collections::HashSet::new();
    let mut dirs = vec![PathBuf::from("/var/lib/flatpak/app")];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/flatpak/app"));
    }
    for dir in dirs {
        if let Ok(entries) = fs::read_dir(dir) {
            apps.extend(entries.flatten().map(|e| e.file_name()));
        }
    }
    Some(apps.len())
}

fn snap() -> Option<usize> {
    Some(
        fs::read_dir("/snap")
            .ok()?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != "bin")
            .count(),
    )
}

fn brew() -> Option<usize> {
    let cellar = std::env::var_os("HOMEBREW_CELLAR").map(PathBuf::from).into_iter().chain([
        PathBuf::from("/home/linuxbrew/.linuxbrew/Cellar"),
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".linuxbrew/Cellar"),
    ]);
    cellar.into_iter().find_map(count_dirs)
}

// .AppImage files in ~/Applications (two levels deep)
fn appimages() -> Option<usize> {
    fn walk(dir: &Path, depth: u8) -> usize {
        let Ok(entries) = fs::read_dir(dir) else { return 0 };
        entries
            .flatten()
            .map(|e| match e.file_type() {
                Ok(t) if t.is_dir() && depth > 0 => walk(&e.path(), depth - 1),
                Ok(_) if e.file_name().as_encoded_bytes().to_ascii_lowercase().ends_with(b".appimage") => 1,
                _ => 0,
            })
            .sum()
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(walk(&home.join("Applications"), 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_count_invalidates_when_db_changes() {
        let dir = std::env::temp_dir().join(format!("zfetch-pkgtest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("a-1.0")).unwrap();
        fs::create_dir_all(dir.join("b-2.0")).unwrap();
        assert_eq!(cached_count(&dir, |p| count_dirs(p)), Some(2));
        // Served from the cache: the counter isn't consulted while the DB is unchanged
        assert_eq!(cached_count(&dir, |_| Some(99)), Some(2));
        fs::create_dir_all(dir.join("c-3.0")).unwrap();
        assert_eq!(cached_count(&dir, |p| count_dirs(p)), Some(3));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dpkg_status_counting() {
        let status = b"Package: a\nStatus: install ok installed\n\nPackage: b\nStatus: hold ok installed\n\nPackage: c\nStatus: deinstall ok config-files\n\nPackage: d\nStatus: install ok half-installed\n";
        assert_eq!(dpkg_count(status), 2);
    }

    #[test]
    fn pacman_conf() {
        assert_eq!(pacman_db_path("[options]\n#DBPath = /x\n"), PathBuf::from("/var/lib/pacman/local"));
        assert_eq!(pacman_db_path("DBPath = /custom/db/\n"), PathBuf::from("/custom/db/local"));
        assert_eq!(pacman_db_path("RootDir = /mnt\n"), PathBuf::from("/mnt/var/lib/pacman/local"));
    }
}
