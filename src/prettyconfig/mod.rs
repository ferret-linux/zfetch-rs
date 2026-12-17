// Prettyconfig - TUI configuration editor for zfetch
// Modular structure for maintainability

mod helpers;
mod input;
mod navigation;
mod preview;
mod render;
mod save;
mod tui;

pub use tui::run;
