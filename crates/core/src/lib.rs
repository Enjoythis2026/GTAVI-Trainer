//! Shared models, validated Windows operations and local persistence.

pub mod ipc;
pub mod model;
pub mod storage;
pub mod vehicles;
pub mod weapons;
pub mod win;

pub use windows_sys::Win32;
pub type Result<T> = std::result::Result<T, String>;
pub const MENU_CLASS: &str = "GTAVI.Trainer.Menu";
pub const CONTROLLER_CLASS: &str = "GTAVI.Trainer.Controller";
pub const ASSIST_PROPERTY: &str = "GTAVI.Trainer.AssistState";
pub const IMAGE_NAME: &str = "victory-image-b99f876b74d4a77f.dll";
pub const IMAGE_TIMESTAMP: u32 = 0x6af783d4;
pub const IMAGE_SIZE: usize = 0x0b06d000;
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
