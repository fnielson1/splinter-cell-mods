//! The players, guards, cameras and turrets of a mission, for mods.

use crate::abi::{self, *};
use crate::SplinterApi;
use std::ffi::c_void;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Player,
    Guard,
    Camera,
    Turret,
    #[default]
    Sensor,
}

/// A player, guard, camera or turret. See `abi::Actor` for units and meanings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldActor {
    pub name: String,
    pub class: String,
    pub id: u32,
    pub kind: Kind,
    /// The `ACTOR_` flags.
    pub flags: u32,
    pub health: i32,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub eye: [f32; 3],
    pub look: [f32; 3],
    pub view_angle: f32,
    pub view_angle_vertical: f32,
    pub view_distance: f32,
    pub target: u32,
    pub radius: f32,
    pub height: f32,
}

impl WorldActor {
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

impl Sight {
    /// Whether the viewer sees it by the game's geometry: awake, near enough,
    /// within its view and nothing in the way. A guard may still miss what is in
    /// the dark; `WorldActor::target` says whom it has noticed.
    pub fn seen(&self) -> bool {
        const ALL: u32 = SIGHT_AWAKE | SIGHT_IN_RANGE | SIGHT_IN_VIEW | SIGHT_CLEAR;
        self.flags & ALL == ALL
    }
}

unsafe extern "system" fn add_actor(context: *mut c_void, actor: *const abi::Actor) {
    let (a, out) = (&*actor, &mut *context.cast::<Vec<WorldActor>>());
    let text = |t: Text| {
        if t.ptr.is_null() {
            String::new()
        } else {
            String::from_utf16_lossy(std::slice::from_raw_parts(t.ptr, t.len))
        }
    };
    out.push(WorldActor {
        name: text(a.name),
        class: text(a.class),
        id: a.id,
        kind: match a.kind {
            ACTOR_PLAYER => Kind::Player,
            ACTOR_GUARD => Kind::Guard,
            ACTOR_CAMERA => Kind::Camera,
            ACTOR_TURRET => Kind::Turret,
            _ => Kind::Sensor,
        },
        flags: a.flags,
        health: a.health,
        position: a.position,
        rotation: a.rotation,
        eye: a.eye,
        look: a.look,
        view_angle: a.view_angle,
        view_angle_vertical: a.view_angle_vertical,
        view_distance: a.view_distance,
        target: a.target,
        radius: a.radius,
        height: a.height,
    });
}

impl SplinterApi {
    /// Who and what is in the level now: empty outside a mission, None before
    /// 1.8. Call it on the game's thread, as from `on_frame`. It reads afresh
    /// each time, so keep what you need rather than calling it again.
    pub fn actors(self) -> Option<Vec<WorldActor>> {
        if !self.has(8) {
            return None;
        }
        let mut actors = Vec::new();
        unsafe { ((*self.table()).read_world)(add_actor, (&mut actors as *mut Vec<WorldActor>).cast()) };
        Some(actors)
    }

    /// How the actor with the id `viewer` sees the one with the id `target`.
    /// None when either is not there, and before 1.8. Call it on the game's
    /// thread.
    pub fn sight(self, viewer: u32, target: u32) -> Option<Sight> {
        if !self.has(8) {
            return None;
        }
        let mut sight = Sight::default();
        unsafe { ((*self.table()).sight)(viewer, target, &mut sight) }.then_some(sight)
    }
}
