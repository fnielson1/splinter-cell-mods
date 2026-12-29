//! What mods share with SplinterAPI: the interface between them, and the ini and
//! log files each one keeps next to itself, and finding code in the game.

mod abi;
mod api;
mod files;
mod menu;
pub mod signature;
mod world;

pub use abi::*;
pub use api::{load, Capture, Input, Panel, SplinterApi};
pub use files::{wide, Files};
pub use menu::{Control as MenuControl, Find, Menu, Outcome, Until};
pub use world::{Kind, LevelObject, WorldActor};

/// Whether this is the Versus game, which is a different program with Direct3D 8.
pub fn is_versus() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().to_lowercase().contains("scct_versus"))
}
