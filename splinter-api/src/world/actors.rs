//! Who and what is in the level: the players, guards, cameras and turrets, where
//! they are, where they look and what they can see.
//!
//! Everything is read from script variables, looked up by name. Whether something
//! is in the way is asked of the level, with the function the game's own scripts
//! use for that.

use super::{hash, pointer, word, Layout, World, BOOL_MASK, CLASS, LEVEL, NAME, PROPERTY_OFFSET, SUPER};
use splinter_api_sdk::{self as sdk, signature};
use std::sync::Mutex;

/// The engine's `FastTrace`, only located to know that the level's line check is
/// where it is expected.
const FAST_TRACE: &str = "83 ec 34 53 55 56 33 f6 8b d1 8b 4c 24 50 83 f9 01 57";
/// The level an actor is in, for line checks.
const XLEVEL: usize = 0x7C;
/// Where the line check is in the level's table of functions.
const LINE_CHECK: usize = 0xDC;
/// Pawns, movers, the level and other things, stopping at the first.
const TRACE_FLAGS: u32 = 0x17 | 0x20;

/// In the game's window, the controller it names.
const NAMED: usize = 0x30;
/// The hit actor's place in the check's result, in words.
const HIT_ACTOR: usize = 1;
type LineCheckFn = unsafe extern "thiscall" fn(
    level: *const u8,
    hit: *mut [u32; 13],
    source: *const u8,
    end: *const [f32; 3],
    start: *const [f32; 3],
    flags: u32,
    extent: f32,
    extent_y: f32,
    extent_z: f32,
    zero: u32,
    zero_too: u32,
) -> u32;

/// One actor, as mods are told of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actor {
    pub name: String,
    pub class: String,
    pub id: u32,
    pub kind: u32,
    pub flags: u32,
    pub health: i32,
    pub position: [f32; 3],
    /// Pitch, yaw and roll in degrees.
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

/// An actor and where it is in memory.
#[derive(Clone)]
struct Found {
    actor: Actor,
    object: *const u8,
    targeted: *const u8,
}

/// Degrees from the game's turns, of which 65536 make one, from -180 to 180.
fn degrees(turns: [i32; 3]) -> [f32; 3] {
    turns.map(|t| t as u16 as i16 as f32 * (360.0 / 65536.0))
}

/// `offset` as ahead, right and up of something looking that way.
fn turned([ahead, right, up]: [f32; 3], [pitch, yaw, _]: [f32; 3]) -> [f32; 3] {
    let (sp, cp) = pitch.to_radians().sin_cos();
    let (sy, cy) = yaw.to_radians().sin_cos();
    let level = ahead * cp - up * sp;
    [level * cy - right * sy, level * sy + right * cy, ahead * sp + up * cp]
}

/// From -180 to 180.
fn wrapped(angle: f32) -> f32 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// How `viewer` sees the point, apart from what may be in the way: the distance,
/// the degrees off where it looks, and the `IN_RANGE` and `IN_VIEW` flags.
pub fn geometry(viewer: &Actor, point: [f32; 3]) -> sdk::Sight {
    let [x, y, z] = std::array::from_fn(|i| point[i] - viewer.eye[i]);
    let level = x.hypot(y);
    let distance = level.hypot(z);
    let pitch = z.atan2(level).to_degrees();
    let yaw = y.atan2(x).to_degrees();
    let [look_pitch, look_yaw, _] = viewer.look;
    let direction = |pitch: f32, yaw: f32| {
        let (pitch, yaw) = (pitch.to_radians(), yaw.to_radians());
        [pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin()]
    };
    let (a, b) = (direction(pitch, yaw), direction(look_pitch, look_yaw));
    let angle = (0..3).map(|i| a[i] * b[i]).sum::<f32>().clamp(-1.0, 1.0).acos().to_degrees();
    let in_view = if viewer.view_angle <= 0.0 {
        false
    } else if viewer.view_angle_vertical > 0.0 {
        wrapped(yaw - look_yaw).abs() <= viewer.view_angle / 2.0
            && wrapped(pitch - look_pitch).abs() <= viewer.view_angle_vertical / 2.0
    } else {
        angle <= viewer.view_angle / 2.0
    };
    let in_range = viewer.view_distance <= 0.0 || distance <= viewer.view_distance;
    let flags = if in_range { sdk::SIGHT_IN_RANGE } else { 0 } | if in_view { sdk::SIGHT_IN_VIEW } else { 0 };
    sdk::Sight { distance, angle, flags }
}

/// The points of an actor looked at: its eyes, then its middle.
fn points(target: &Actor) -> [[f32; 3]; 2] {
    [target.eye, target.position]
}

/// What `World` keeps to read actors.
pub struct Reader {
    world: World,
    checked: bool,
    /// What was found in a frame, so that asking about one pair after another
    /// reads the level once.
    seen: Option<(u32, Vec<Found>)>,
}

// The pointers are only followed on the game's thread.
unsafe impl Send for Reader {}

static READER: Mutex<Option<Result<Reader, String>>> = Mutex::new(None);

/// Runs `with` on the reader, or gives None when the game is not one it knows.
/// Only on the game's thread.
fn reading<R>(with: impl FnOnce(&mut Reader) -> R) -> Option<R> {
    let mut reader = crate::lock(&READER);
    let reader = reader.get_or_insert_with(|| {
        let found = World::find().map(|world| {
            Reader { world, checked: signature::locate(FAST_TRACE).is_ok(), seen: None }
        });
        if let Err(message) = &found {
            crate::log(&format!("the level cannot be read: {message}"));
        }
        found
    });
    reader.as_mut().ok().map(with)
}

/// Every player, guard, camera and turret of the level. Empty outside a mission.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn actors() -> Vec<Actor> {
    reading(|r| r.now().iter().map(|f| f.actor.clone()).collect()).unwrap_or_default()
}

/// How the actor `viewer` sees the actor `target`. None when either is not there.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn sight(viewer: u32, target: u32) -> Option<sdk::Sight> {
    reading(|r| {
        let found = r.now();
        let find = |id| found.iter().find(|f| f.actor.id == id);
        let (viewer, target) = (find(viewer)?, find(target)?);
        Some(r.seen(viewer, target))
    })?
}

/// What each actor sees of the players and guards, by their ids.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn everything() -> Vec<(Actor, Vec<u32>)> {
    reading(|r| {
        let found = r.now();
        let watched = |f: &&Found| matches!(f.actor.kind, sdk::ACTOR_PLAYER | sdk::ACTOR_GUARD);
        let all = sdk::SIGHT_AWAKE | sdk::SIGHT_IN_RANGE | sdk::SIGHT_IN_VIEW | sdk::SIGHT_CLEAR;
        found
            .iter()
            .map(|viewer| {
                let sees = found.iter().filter(watched).filter(|target| {
                    target.object != viewer.object && r.seen(viewer, target).flags & all == all
                });
                (viewer.actor.clone(), sees.map(|target| target.actor.id).collect())
            })
            .collect()
    })
    .unwrap_or_default()
}

impl Reader {
    /// The actors as of this frame.
    unsafe fn now(&mut self) -> Vec<Found> {
        let frame = crate::draw::frames();
        match &self.seen {
            Some((when, found)) if *when == frame => found.clone(),
            _ => {
                let found = self.found();
                self.seen = Some((frame, found.clone()));
                found
            }
        }
    }

    unsafe fn seen(&self, viewer: &Found, target: &Found) -> sdk::Sight {
        let mut best = None;
        for point in points(&target.actor) {
            let mut sight = geometry(&viewer.actor, point);
            if !self.checked {
                sight.flags |= sdk::SIGHT_UNCHECKED;
            } else if self.clear(viewer.object, viewer.actor.eye, point, target.object) {
                sight.flags |= sdk::SIGHT_CLEAR;
            }
            let score = (sight.flags & (sdk::SIGHT_IN_RANGE | sdk::SIGHT_IN_VIEW | sdk::SIGHT_CLEAR)).count_ones();
            if best.is_none_or(|(most, _)| score > most) {
                best = Some((score, sight));
            }
        }
        let mut sight = best.map_or_else(Default::default, |(_, sight)| sight);
        if viewer.actor.flags & (sdk::ACTOR_DOWN | sdk::ACTOR_OFF) == 0 {
            sight.flags |= sdk::SIGHT_AWAKE;
        }
        sight
    }

    /// Whether nothing but the target is between the two points.
    unsafe fn clear(&self, source: *const u8, start: [f32; 3], end: [f32; 3], target: *const u8) -> bool {
        let level = pointer(source, XLEVEL);
        if level.is_null() {
            return false;
        }
        let check: LineCheckFn = std::mem::transmute(pointer(pointer(level, 0), LINE_CHECK));
        let mut hit = [0u32; 13];
        hit[9] = 1.0f32.to_bits();
        hit[10] = u32::MAX;
        check(level, &mut hit, source, &end, &start, TRACE_FLAGS, 0.0, 0.0, 0.0, 0, 0);
        let actor = hit[HIT_ACTOR] as *const u8;
        actor.is_null() || actor == target || actor == source
    }

    unsafe fn found(&mut self) -> Vec<Found> {
        let world = &mut self.world;
        if world.layout.is_none() {
            world.layout = world.layout();
        }
        let Some(layout) = world.layout else { return Vec::new() };
        let objects = World::items(world.objects);
        let live = |o: *const u8| !o.is_null() && word(o, layout.deleted.0) & layout.deleted.1 == 0;
        let [controller_class, sensor_class, camera_class, turret_class] =
            ["Controller", "ESensor", "EBaseCam", "EBaseTurret"].map(|name| world.number(name));
        let (Some(controller_class), Some(sensor_class)) = (controller_class, sensor_class) else { return Vec::new() };

        // each pawn's controller
        let mut controllers: Vec<(*const u8, *const u8, bool)> = Vec::new();
        for &object in objects {
            if !object.is_null() && World::is_a(object, controller_class) && live(object) {
                let pawn = pointer(object, layout.pawn);
                if !pawn.is_null() {
                    controllers.push((pawn, object, World::is_a(object, layout.player_class)));
                }
            }
        }
        let Some(level) = controllers.iter().find(|c| c.2).map(|c| word(c.0, LEVEL)) else { return Vec::new() };

        // A lone player is this copy's. In co-op both players' controllers have the
        // window, which names one of them: not this copy's, as moving each player
        // showed, but its partner's.
        let players: Vec<*const u8> = controllers.iter().filter(|c| c.2).map(|c| c.1).collect();
        let local = players.iter().copied().find(|&controller| {
            let window = world.reference(controller, "Player");
            players.len() == 1 || (!window.is_null() && pointer(window, NAMED) != controller)
        });

        let mut found = Vec::new();
        for &object in objects {
            if object.is_null() || word(object, LEVEL) != level {
                continue;
            }
            let entry = if World::is_a(object, layout.pawn_class) {
                if !live(object) {
                    continue;
                }
                let controller = controllers.iter().find(|c| c.0 == object);
                let mut pawn = world.pawn(&layout, object, controller.map(|c| c.1), controller.is_some_and(|c| c.2));
                if controller.is_some_and(|c| Some(c.1) == local) {
                    pawn.actor.flags |= sdk::ACTOR_LOCAL;
                }
                pawn
            } else if World::is_a(object, sensor_class) && live(object) {
                let is = |class: Option<u32>| class.is_some_and(|class| World::is_a(object, class));
                let kind = if is(turret_class) {
                    sdk::ACTOR_TURRET
                } else if is(camera_class) {
                    sdk::ACTOR_CAMERA
                } else {
                    sdk::ACTOR_SENSOR
                };
                world.sensor(&layout, object, kind)
            } else {
                continue;
            };
            found.push(entry);
        }
        let ids: Vec<(*const u8, u32)> = found.iter().map(|f| (f.object, f.actor.id)).collect();
        for f in &mut found {
            f.actor.target = ids.iter().find(|i| i.0 == f.targeted).map_or(0, |i| i.1);
        }
        found.sort_by(|a, b| (a.actor.kind, &a.actor.name).cmp(&(b.actor.kind, &b.actor.name)));
        found
    }
}

/// Where a variable is, and which bit of it a true/false one is.
type Variable = Option<(usize, u32)>;

impl World {
    unsafe fn number(&self, text: &str) -> Option<u32> {
        static KNOWN: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());
        if let Some(known) = crate::lock(&KNOWN).iter().find(|k| k.0 == text) {
            return Some(known.1);
        }
        let number = (0..Self::items(self.names).len() as u32).find(|&i| self.text(i) == text.as_bytes())?;
        crate::lock(&KNOWN).push((text.into(), number));
        Some(number)
    }

    unsafe fn named(&self, object: *const u8) -> String {
        String::from_utf8_lossy(self.text(word(object, NAME))).into_owned()
    }

    unsafe fn field(&self, object: *const u8, name: &'static str) -> Variable {
        type Key = (usize, u32, &'static str);
        static KNOWN: Mutex<Vec<(Key, Variable)>> = Mutex::new(Vec::new());
        let class = pointer(object, CLASS);
        // the class's name too: a later map may put another class in its place
        let key = (class as usize, word(class, NAME), name);
        if let Some(known) = crate::lock(&KNOWN).iter().find(|k| k.0 == key) {
            return known.1;
        }
        let mut found = None;
        let mut class = class;
        while !class.is_null() && found.is_none() {
            found = Self::items(self.objects).iter().copied().find(|&p| {
                !p.is_null()
                    && pointer(p, super::OUTER) == class
                    && self.text(word(p, NAME)) == name.as_bytes()
                    && self.text(word(pointer(p, CLASS), NAME)).ends_with(b"Property")
            });
            class = pointer(class, SUPER);
        }
        let found = found.map(|p| {
            let boolean = self.text(word(pointer(p, CLASS), NAME)) == b"BoolProperty";
            (word(p, PROPERTY_OFFSET) as usize, if boolean { word(p, BOOL_MASK) } else { 0 })
        });
        crate::lock(&KNOWN).push((key, found));
        found
    }

    unsafe fn get<T: Copy>(&self, object: *const u8, name: &'static str) -> Option<T> {
        let (at, _) = self.field(object, name)?;
        Some(object.add(at).cast::<T>().read_unaligned())
    }

    unsafe fn flag(&self, object: *const u8, name: &'static str) -> bool {
        self.field(object, name).is_some_and(|(at, mask)| word(object, at) & mask != 0)
    }

    unsafe fn reference(&self, object: *const u8, name: &'static str) -> *const u8 {
        self.get::<usize>(object, name).unwrap_or(0) as *const u8
    }

    /// What all actors have.
    unsafe fn actor(&self, layout: &Layout, object: *const u8, kind: u32) -> Actor {
        let name = self.named(object);
        let position: [f32; 3] = object.add(layout.location).cast::<[f32; 3]>().read_unaligned();
        let rotation = degrees(object.add(layout.rotation).cast::<[i32; 3]>().read_unaligned());
        Actor {
            id: hash(name.as_bytes()),
            class: self.named(pointer(object, CLASS)),
            name,
            kind,
            position,
            rotation,
            eye: position,
            look: rotation,
            radius: self.get(object, "CollisionRadius").unwrap_or(0.0),
            height: self.get(object, "CollisionHeight").unwrap_or(0.0),
            ..Actor::default()
        }
    }

    unsafe fn pawn(&self, layout: &Layout, pawn: *const u8, controller: Option<*const u8>, player: bool) -> Found {
        let mut actor = self.actor(layout, pawn, if player { sdk::ACTOR_PLAYER } else { sdk::ACTOR_GUARD });
        actor.health = self.get(pawn, "Health").unwrap_or(0);
        actor.eye[2] += self.get::<f32>(pawn, "EyeHeight").unwrap_or(0.0);
        let mut flags = 0;
        for (name, flag) in [
            ("bIsCrouched", sdk::ACTOR_CROUCHED),
            ("bInvisible", sdk::ACTOR_INVISIBLE),
            ("bIsStunned", sdk::ACTOR_DOWN),
            ("bIsInert", sdk::ACTOR_DOWN),
        ] {
            if self.flag(pawn, name) {
                flags |= flag;
            }
        }
        if actor.health <= 0 {
            flags |= sdk::ACTOR_DOWN | sdk::ACTOR_DEAD;
        }
        let mut targeted = std::ptr::null();
        if player {
            // a player sees what the camera behind them shows, and the player's
            // controller is where that camera is
            if let Some(controller) = controller {
                actor.eye = controller.add(layout.location).cast::<[f32; 3]>().read_unaligned();
                actor.look = degrees(controller.add(layout.rotation).cast::<[i32; 3]>().read_unaligned());
                actor.view_angle = self.get(controller, "FovAngle").unwrap_or(0.0);

            }
        } else {
            // soldiers keep where their eyes are and point
            let eye: [f32; 3] = self.get(pawn, "m_EyeLocation").unwrap_or_default();
            if eye != [0.0; 3] {
                actor.eye = eye;
            }
            let ahead: [f32; 3] = self.get(pawn, "m_EyeDirection").unwrap_or_default();
            if ahead != [0.0; 3] {
                let [x, y, z] = ahead;
                actor.look = [z.atan2(x.hypot(y)).to_degrees(), y.atan2(x).to_degrees(), 0.0];
            }
            actor.view_angle = self.get(pawn, "m_VisibilityConeAngle").unwrap_or(0.0);
            actor.view_angle_vertical = self.get(pawn, "m_VisibilityAngleVertical").unwrap_or(0.0);
            actor.view_distance = self.get(pawn, "m_VisibilityMaxDistance").unwrap_or(0.0);
            if let Some(controller) = controller {
                if self.flag(controller, "bSleeping") {
                    flags |= sdk::ACTOR_DOWN;
                }
                // a guard is given its enemy from the start, so that alone says
                // nothing; its squad's script says whether they are after them
                let squad = self.reference(controller, "Pattern");
                if !squad.is_null() {
                    if self.flag(squad, "bInAttack") {
                        flags |= sdk::ACTOR_ALERTED;
                        targeted = self.reference(controller, "Enemy");
                    }
                    if self.flag(squad, "bInSearch") {
                        flags |= sdk::ACTOR_SEARCHING;
                    }
                }
            }
        }
        actor.flags = flags;
        Found { actor, object: pawn, targeted }
    }

    unsafe fn sensor(&self, layout: &Layout, sensor: *const u8, kind: u32) -> Found {
        let mut actor = self.actor(layout, sensor, kind);
        let offset: [f32; 3] = self.get(sensor, "VisionOffset").unwrap_or_default();
        if let Some(current) = self.get::<[i32; 3]>(sensor, "CurrentRotation") {
            actor.look = degrees(current);
        }
        // the lens is that far from the middle, as the head is turned
        for (i, offset) in turned(offset, actor.look).into_iter().enumerate() {
            actor.eye[i] += offset;
        }
        actor.view_angle = self.get(sensor, "VisibilityConeAngle").unwrap_or(0.0);
        actor.view_distance = self.get(sensor, "VisibilityMaxDistance").unwrap_or(0.0);
        let targeted = self.reference(sensor, "Target");
        let mut flags = 0;
        if self.flag(sensor, "bOff") {
            flags |= sdk::ACTOR_OFF;
        }
        if !targeted.is_null() {
            flags |= sdk::ACTOR_ALERTED;
        }
        actor.flags = flags;
        Found { actor, object: sensor, targeted }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewer() -> Actor {
        Actor { eye: [0.0, 0.0, 100.0], view_angle: 90.0, view_distance: 1000.0, ..Actor::default() }
    }

    fn flags(viewer: &Actor, point: [f32; 3]) -> u32 {
        geometry(viewer, point).flags
    }

    #[test]
    fn turns_become_degrees_either_way_round() {
        assert_eq!(degrees([16384, 49152, 65536 + 16384]), [90.0, -90.0, 90.0]);
    }

    #[test]
    fn a_lens_turns_with_its_head() {
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.001);
        assert!(near(turned([10.0, 0.0, 2.0], [0.0, 180.0, 0.0]), [-10.0, 0.0, 2.0]));
        assert!(near(turned([10.0, 3.0, 0.0], [0.0, 90.0, 0.0]), [-3.0, 10.0, 0.0]));
        assert!(near(turned([10.0, 0.0, 0.0], [-90.0, 0.0, 0.0]), [0.0, 0.0, -10.0]));
    }

    #[test]
    fn what_is_ahead_and_near_is_in_view_and_range() {
        let both = sdk::SIGHT_IN_RANGE | sdk::SIGHT_IN_VIEW;
        let sight = geometry(&viewer(), [500.0, 0.0, 100.0]);
        assert_eq!((sight.distance, sight.angle, sight.flags), (500.0, 0.0, both));
        assert_eq!(flags(&viewer(), [500.0, 490.0, 100.0]), both, "within half the angle");
        assert_eq!(flags(&viewer(), [500.0, 510.0, 100.0]), sdk::SIGHT_IN_RANGE, "beyond it");
        assert_eq!(flags(&viewer(), [-500.0, 0.0, 100.0]), sdk::SIGHT_IN_RANGE, "behind");
        assert_eq!(flags(&viewer(), [2000.0, 0.0, 100.0]), sdk::SIGHT_IN_VIEW, "too far");
    }

    #[test]
    fn looking_backwards_wraps_around() {
        let behind = Actor { look: [0.0, 179.0, 0.0], view_angle_vertical: 40.0, ..viewer() };
        assert_ne!(flags(&behind, [-500.0, -20.0, 100.0]) & sdk::SIGHT_IN_VIEW, 0);
        assert_eq!(flags(&behind, [-500.0, 0.0, 400.0]) & sdk::SIGHT_IN_VIEW, 0, "too high");
    }
}
