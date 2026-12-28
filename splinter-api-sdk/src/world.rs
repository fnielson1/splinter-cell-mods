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
    /// Whether the viewer sees it: awake, near enough, within its view, nothing
    /// in the way and, from 1.9, not too dark for it. How long a guard takes to
    /// notice is left out; `WorldActor::target` says whom it has noticed.
    pub fn seen(&self) -> bool {
        const ALL: u32 = SIGHT_AWAKE | SIGHT_IN_RANGE | SIGHT_IN_VIEW | SIGHT_CLEAR;
        self.flags & (ALL | SIGHT_DARK) == ALL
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

unsafe extern "system" fn add_span(context: *mut c_void, span: *const AreaSpan) {
    (*context.cast::<Vec<AreaSpan>>()).push(*span);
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

    /// Moves the player or guard with the id `actor` so that the middle of them
    /// is at `place`, which is what `actors` gives as their position. It does
    /// not check that there is room or a floor there: a wall can trap them and a
    /// drop can kill them, so give a place someone has stood. They keep their
    /// facing. False when no player or guard has that id or the game would not
    /// move them, and before 1.12. Call it on the game's thread.
    ///
    /// In co-op both copies must make the same move at the same point of the
    /// simulation, as from `add_shared_flag`'s `apply`, or the session ends.
    pub fn teleport(self, actor: u32, place: [f32; 3]) -> bool {
        self.has(12) && unsafe { ((*self.table()).teleport)(actor, &place) }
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

    /// Where the actor with the id `viewer` sees at one height, with walls,
    /// smoke and whoever else is in the way, as stretches along bearings from
    /// its eye. Empty when it is down or switched off; None when it is not
    /// there, and before 1.9. Call it on the game's thread. It asks the level
    /// about many places, so ask when you need it rather than every frame.
    pub fn view_area(self, viewer: u32, query: AreaQuery) -> Option<Vec<AreaSpan>> {
        if !self.has(9) {
            return None;
        }
        let mut spans = Vec::new();
        let context = (&mut spans as *mut Vec<AreaSpan>).cast();
        unsafe { ((*self.table()).view_area)(viewer, &query, add_span, context) }.then_some(spans)
    }

    /// The light at a point, from 0 up, on the scale of `LIGHT_BARELY` and the
    /// others: the game's own reckoning, with shadows. None outside a mission,
    /// and before 1.9. Call it on the game's thread.
    pub fn light_at(self, point: [f32; 3]) -> Option<f32> {
        if !self.has(9) {
            return None;
        }
        let mut light = 0.0;
        unsafe { ((*self.table()).light_at)(&point, &mut light) }.then_some(light)
    }

    /// The light on the player or guard with that id. A player's is the game's
    /// own, which its stealth meter shows; a guard's is worked out where they
    /// stand, as the game stops keeping it for those far away. None before 1.9.
    /// Call it on the game's thread.
    pub fn actor_light(self, actor: u32) -> Option<f32> {
        if !self.has(9) {
            return None;
        }
        let mut light = 0.0;
        unsafe { ((*self.table()).actor_light)(actor, &mut light) }.then_some(light)
    }
}
