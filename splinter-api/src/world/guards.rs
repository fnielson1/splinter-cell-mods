//! The guards as `guard_sync` reads and corrects them.

use super::{hash, word, World, NAME};
use crate::guard_sync::Change;

/// The words of one guard as sent.
pub const WORDS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guard {
    /// Their name, hashed.
    pub name: u32,
    pub place: [f32; 3],
    pub velocity: [f32; 3],
    pub health: i32,
    /// The names of the script states of the guard and of their controller, which
    /// says what they are about, hashed.
    pub state: u32,
    pub brain: u32,
    /// What they have in hand.
    pub holds: u32,
    /// Whether their controller has them aim, from which the game raises the gun.
    pub gun_up: bool,
    pub firing: bool,
}

impl Guard {
    pub fn words(&self) -> [u32; WORDS] {
        let [x, y, z] = self.place.map(f32::to_bits);
        let [a, b, c] = self.velocity.map(f32::to_bits);
        [self.name, x, y, z, a, b, c, self.health as u32, self.state, self.holds, self.firing as u32 | (self.gun_up as u32) << 1, self.brain]
    }

    pub fn read(words: &[u32]) -> Guard {
        Guard {
            name: words[0],
            place: [words[1], words[2], words[3]].map(f32::from_bits),
            velocity: [words[4], words[5], words[6]].map(f32::from_bits),
            health: words[7] as i32,
            state: words[8],
            holds: words[9],
            firing: words[10] & 1 != 0,
            gun_up: words[10] & 2 != 0,
            brain: words[11],
        }
    }
}

impl World {
    unsafe fn hashed(&self, object: *const u8) -> u32 {
        if object.is_null() {
            return 0;
        }
        hash(self.text(word(object, NAME)))
    }

    /// One of the players, and where among the game's objects. Slow.
    pub unsafe fn a_player_at(&mut self) -> Option<(usize, usize)> {
        let player = self.a_player()?;
        let at = Self::items(self.objects).iter().position(|&o| o == player)?;
        Some((at, player as usize))
    }

    /// Whether the player found at `at` is still an actor of the game. Quick.
    pub unsafe fn still_there(&self, at: usize, player: usize) -> bool {
        Self::items(self.objects).get(at).is_some_and(|&o| o as usize == player && !self.flag(o, "bDeleteMe"))
    }

    /// The characters of `player`'s level that no player controls.
    unsafe fn guard_pawns(&self, player: *const u8) -> Vec<*const u8> {
        self.controlled(player)
            .into_iter()
            .filter(|&pawn| {
                let controller = self.reference(pawn, "Controller");
                !controller.is_null() && !self.is_player(controller)
            })
            .collect()
    }

    pub unsafe fn guards(&self, player: *const u8) -> Vec<Guard> {
        self.guard_pawns(player)
            .into_iter()
            .map(|pawn| {
                let controller = self.reference(pawn, "Controller");
                Guard {
                    name: self.hashed(pawn),
                    place: self.get(pawn, "Location").unwrap_or_default(),
                    velocity: self.get(pawn, "Velocity").unwrap_or_default(),
                    health: self.get(pawn, "Health").unwrap_or_default(),
                    state: hash(self.state_name(pawn).as_bytes()),
                    brain: hash(self.state_name(controller).as_bytes()),
                    holds: self.hashed(self.reference(pawn, "HandItem"))
                        ^ u32::from(self.get::<u8>(pawn, "m_currentHand").unwrap_or_default()),
                    gun_up: self.flag(controller, "bFocusWithGun"),
                    firing: self.flag(controller, "bFiring"),
                }
            })
            .collect()
    }

    pub unsafe fn change_guards(&self, player: *const u8, changes: &[Change]) {
        if changes.is_empty() {
            return;
        }
        for pawn in self.guard_pawns(player) {
            let name = self.hashed(pawn);
            let Some(change) = changes.iter().find(|c| c.name == name) else { continue };
            let pawn = pawn.cast_mut();
            if let (Some(by), Some(at)) = (change.by, self.variable(pawn, "Location")) {
                let now = pointer_to::<[f32; 3]>(pawn, at).read_unaligned();
                let there = std::array::from_fn(|i| now[i] + by[i]);
                (self.set_location)(pawn, &there, 1);
            }
            if let (Some(velocity), Some(at)) = (change.velocity, self.variable(pawn, "Velocity")) {
                let now = pointer_to::<[f32; 3]>(pawn, at).read_unaligned();
                pointer_to::<[f32; 3]>(pawn, at).write_unaligned(std::array::from_fn(|i| now[i] + velocity[i]));
            }
            if let (Some(health), Some(at)) = (change.health, self.variable(pawn, "Health")) {
                pointer_to::<i32>(pawn, at).write_unaligned(health);
            }
            if let Some(up) = change.gun_up {
                // the pawn's own `bGunUp` is worked out from this again and again
                let controller = self.reference(pawn, "Controller").cast_mut();
                self.set_flag(controller, "bFocusWithGun", up);
            }
        }
    }
}

unsafe fn pointer_to<T>(object: *mut u8, at: usize) -> *mut T {
    object.add(at).cast()
}
