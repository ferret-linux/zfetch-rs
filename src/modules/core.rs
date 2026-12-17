// Core system information: OS, kernel, architecture, uptime, init, install age.

mod init;
mod kernel;
mod os;
mod os_age;
mod uptime;

pub use init::init;
pub use kernel::{kernel, platform};
pub use os::{OsRelease, os, os_release};
pub use os_age::os_age;
pub use uptime::uptime;
