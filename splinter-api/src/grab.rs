//! Keeps the game from crashing on a grab of a character with no model.
//!
//! The game sets aside the model of a character that is not yet active, and
//! still offers to grab one. Its grab then reads the missing model and the game
//! closes. Such a grab is not offered.

use crate::{hooks, log, world::World};
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// Start of the function that adds an interaction to those offered to a player.
const OFFER: &str = "53 55 8b 6c 24 0c 56 8b f1 8b 46 2c 57 33 ff 85 c0 7e 31 8d 5e 28 8b 03";

/// How near a player is for a character to keep its model, in the game's units:
/// about 2 m.
const NEAR: f32 = 200.0;

type OfferFn = unsafe extern "thiscall" fn(*mut c_void, *const u8) -> u32;
static OFFERED: AtomicUsize = AtomicUsize::new(0);
/// The last interaction withheld. It is offered again every frame.
static WITHHELD: AtomicUsize = AtomicUsize::new(0);
static WORLD: Mutex<Option<World>> = Mutex::new(None);

pub fn install() {
    match unsafe { hook() } {
        Ok(()) => log("grabbing a character with no model is prevented"),
        Err(message) => log(&format!("cannot prevent grabbing a character with no model: {message}")),
    }
}

unsafe fn hook() -> Result<(), String> {
    *crate::lock(&WORLD) = Some(World::find()?);
    let offer = signature::locate(OFFER)?;
    let ok = hooks::create_at(offer, on_offer as *const (), &OFFERED) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

/// Whether a player is near enough the character `pawn` for it to have its model.
pub unsafe fn player_near(pawn: *const u8) -> bool {
    crate::lock(&WORLD).as_ref().is_some_and(|w| w.player_near(pawn, NEAR))
}

unsafe extern "thiscall" fn on_offer(manager: *mut c_void, interaction: *const u8) -> u32 {
    let bare = !interaction.is_null() && crate::lock(&WORLD).as_ref().is_some_and(|w| w.grabs_no_model(interaction));
    if bare {
        if WITHHELD.swap(interaction as usize, Relaxed) != interaction as usize {
            log("a grab was not offered: the character has no model");
        }
        return 0;
    }
    let game: OfferFn = std::mem::transmute(OFFERED.load(Relaxed));
    game(manager, interaction)
}
