// Hardware information: CPU, GPU, memory, storage, battery, displays.

mod battery;
mod cpu;
mod gpu;
mod memory;
mod screen;
mod storage;

pub use battery::battery;
pub use cpu::cpu;
pub use gpu::{format_gpu_display, gpu};
pub use memory::memory;
pub use screen::screen;
pub use storage::storage;
