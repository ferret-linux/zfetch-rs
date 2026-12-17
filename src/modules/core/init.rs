use std::path::Path;

use crate::helpers::read_first_line;

// The init system (PID 1)
pub fn init() -> Option<String> {
    let comm = read_first_line("/proc/1/comm")?;
    let comm = comm.trim();
    match comm {
        // Several inits run as plain "init": tell them apart by their files
        "init" => Some(
            if Path::new("/run/openrc").exists() || Path::new("/etc/openrc").exists() {
                "OpenRC"
            } else if Path::new("/run/runit").exists() || Path::new("/etc/runit").exists() {
                "runit"
            } else if Path::new("/run/s6").exists() || Path::new("/etc/s6").exists() {
                "s6"
            } else {
                "SysVinit"
            }
            .into(),
        ),
        "runit" | "runit-init" => Some("runit".into()),
        "s6-svscan" => Some("s6".into()),
        "" => None,
        other => Some(other.to_string()),
    }
}
