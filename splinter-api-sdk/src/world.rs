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

/// A guard or static object. See `abi::Object`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelObject {
    /// The map's name for it, the same each time and for both co-op players.
    pub name: String,
    pub class: String,
    pub position: [f32; 3],
    pub radius: f32,
    pub height: f32,
    /// The `OBJECT_` flags.
    pub flags: u32,
}

impl LevelObject {
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

unsafe extern "system" fn add_object(context: *mut c_void, object: *const Object) {
    let (o, out) = (&*object, &mut *context.cast::<Vec<LevelObject>>());
    let text = |t: Text| {
        if t.ptr.is_null() {
            String::new()
        } else {
            String::from_utf16_lossy(std::slice::from_raw_parts(t.ptr, t.len))
        }
    };
    out.push(LevelObject {
        name: text(o.name),
        class: text(o.class),
        position: o.position,
        radius: o.radius,
        height: o.height,
        flags: o.flags,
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

    /// The guards and static objects of the level: empty outside a mission,
    /// None before 1.13. Call it on the game's thread. It reads afresh each time.
    pub fn objects(self) -> Option<Vec<LevelObject>> {
        if !self.has(13) {
            return None;
        }
        let mut objects = Vec::new();
        unsafe { ((*self.table()).read_objects)(add_object, (&mut objects as *mut Vec<LevelObject>).cast()) };
        Some(objects)
    }

    /// The guard or static object a line from `from` to `to` hits first. None
    /// when it hits none, and before 1.13. Call it on the game's thread.
    pub fn aim(self, from: [f32; 3], to: [f32; 3]) -> Option<LevelObject> {
        if !self.has(13) {
            return None;
        }
        let mut objects: Vec<LevelObject> = Vec::new();
        let context = (&mut objects as *mut Vec<LevelObject>).cast();
        unsafe { ((*self.table()).aim)(&from, &to, add_object, context) };
        objects.pop()
    }

    /// Moves the guard of that name so that the middle of them is at `place`, as
    /// `teleport` does. Static objects cannot be moved. In co-op it works only
    /// while saved level changes are applied. False otherwise, and before 1.13.
    /// Call it on the game's thread.
    pub fn move_object(self, name: &str, place: [f32; 3]) -> bool {
        let name: Vec<u16> = name.encode_utf16().collect();
        self.has(13) && unsafe { ((*self.table()).move_object)(name.as_ptr(), name.len(), &place) }
    }

    /// Removes the guard or static object of that name, and what a guard owns,
    /// such as their gun. It stays gone until the mission starts again. In co-op
    /// as for `move_object`. False before 1.13. Call it on the game's thread.
    pub fn remove_object(self, name: &str) -> bool {
        let name: Vec<u16> = name.encode_utf16().collect();
        self.has(13) && unsafe { ((*self.table()).remove_object)(name.as_ptr(), name.len()) }
    }

    /// Calls `ready` once in each mission when its level can be changed, and
    /// again after a saved game is loaded, on the game's thread; `move_object` and `remove_object` work in co-op only from
    /// inside it. Alone it is shortly after the mission starts. In co-op it is
    /// the same frame on both copies, and `apply` is 0 unless `want` gave both
    /// the same value, which each must give from the moment its map is opened,
    /// and which is 0 when there is nothing to change. While one player has
    /// changes and the other none, `add_shared_flag` settings stay off.
    /// Changes may be made again in a game loaded from a save, so make them ones
    /// that can be. False before 1.13.
    pub fn on_level(self, want: LevelWantFn, ready: LevelFn) -> bool {
        self.has(13) && unsafe { ((*self.table()).on_level)(want, ready) }
    }

    /// Where the camera is now. None until the game has drawn a frame since this
    /// was first asked, in co-op and before 1.13. On the game's thread.
    pub fn camera(self) -> Option<View> {
        let mut view = View::default();
        (self.has(13) && unsafe { ((*self.table()).camera)(&mut view) }).then_some(view)
    }

    /// Puts the camera there until `release_camera`, or another map is opened.
    /// False in co-op and before 1.13.
    pub fn set_camera(self, view: View) -> bool {
        self.has(13) && unsafe { ((*self.table()).set_camera)(&view) }
    }

    /// Gives the camera back to the game.
    pub fn release_camera(self) {
        if self.has(13) {
            unsafe { ((*self.table()).set_camera)(std::ptr::null()) };
        }
    }

    /// Pauses the mission or lets it run. False in co-op, outside a mission and
    /// before 1.13. On the game's thread.
    pub fn pause(self, on: bool) -> bool {
        self.has(13) && unsafe { ((*self.table()).pause)(on as u8) }
    }

    /// Takes the mouse from the game, or gives it back: while taken, the game
    /// sees no movement and `mouse_moved` gives it. It needs the game to read
    /// the mouse as raw input, as the Widescreen Fix has it do. A menu that is up
    /// has the mouse meanwhile.
    pub fn capture_mouse(self, on: bool) -> bool {
        self.has(13) && unsafe { ((*self.table()).capture_mouse)(on as u8) }
    }

    /// How far the captured mouse has moved since the last call.
    pub fn mouse_moved(self) -> (i32, i32) {
        let (mut x, mut y) = (0, 0);
        if self.has(13) {
            unsafe { ((*self.table()).mouse_moved)(&mut x, &mut y) };
        }
        (x, y)
    }

    /// Draws these rectangles, as left, top, right and bottom in pixels of the
    /// back buffer (see `Menu`'s state for its size), until the next call.
    pub fn marks(self, rects: &[[i32; 4]]) {
        if self.has(13) {
            unsafe { ((*self.table()).marks)(rects.as_ptr(), rects.len()) };
        }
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
