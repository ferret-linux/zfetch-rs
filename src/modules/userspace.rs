mod colors;
mod desktop;
mod editor;
mod packages;
mod shell;
pub mod terminal;
mod user;

pub use colors::{ColorSwatchStyle, colors};
pub use desktop::{desktop_environment, ui, wm};
pub use editor::editor;
pub use packages::packages;
pub use shell::shell;
pub use terminal::terminal;
pub use user::user;
