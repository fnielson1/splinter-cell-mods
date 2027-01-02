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
/// Pawns, movers, the level and other things, stopping at the first, as the
/// engine's line check does for its vision trace type. That type is what makes
/// it ask each thing whether it blocks sight, so that a smoke cloud does.
const TRACE_FLAGS: u32 = 0x80000 | SOLID_FLAGS;
/// The same without the vision type, which goes through smoke, and through a
/// few things that are not smoke, such as a pipe in Battery.
const SOLID_FLAGS: u32 = 0x17 | 0x20;

/// The engine's reckoning of the light at a point, from the lights it is given
/// and the zone's own, with a line check from each light for its shadow. Only
/// located to know it is where it is expected.
const LUMINOSITY: &str =
    "81 ec 94 04 00 00 8b 84 24 a0 04 00 00 89 4c 24 14 0f b6 48 02 89 4c 24 04 0f b6 48";
/// Where that is in the level's table of functions.
const POINT_LIGHT: usize = 0xD4;
type LightFn = unsafe extern "thiscall" fn(
    level: *const u8,
    point: *const [f32; 3],
    lights: *mut Lights,
    ambient: *const u32,
    actor: *const u8,
) -> f32;

/// An array as the engine keeps them.
#[repr(C)]
struct Lights {
    data: *const *const u8,
    len: u32,
    room: u32,
}

/// A light, and how far from it what it lights can be.
#[derive(Clone, Copy)]
struct Light {
    object: *const u8,
    place: [f32; 3],
    reach: f32,
}

/// The effect of a light that shines a shape ahead, which reaches further to the
/// sides than its radius.
const SPOT: u8 = 3;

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
    /// The light on it, for a player or guard.
    light: Option<f32>,
    /// The zone's own light around it.
    ambient: u32,
    /// What darkness hides from it.
    dark: Option<Dark>,
}

/// What a guard without night or thermal vision misses, as the game's own sight
/// has it: what is less light than `below`, unless it is within `close` and
/// within `AHEAD` of the way the guard faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dark {
    pub below: f32,
    pub close: f32,
}

/// Degrees, seen from above.
const AHEAD: f32 = 25.0;

impl Dark {
    /// The game's limits at a mission difficulty.
    fn of(difficulty: u8) -> Dark {
        let (below, close) = match difficulty {
            1 => (32.0, 125.0),
            3 => (sdk::LIGHT_BARELY, 200.0),
            _ => (sdk::LIGHT_BARELY, 150.0),
        };
        Dark { below, close }
    }

    /// Whether the viewer is close enough to make `point` out in any light.
    fn close_to(&self, viewer: &Actor, point: [f32; 3]) -> bool {
        let [x, y, z] = std::array::from_fn(|i| point[i] - viewer.eye[i]);
        x.hypot(y).hypot(z) < self.close && wrapped(y.atan2(x).to_degrees() - viewer.rotation[1]).abs() <= AHEAD
    }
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

/// The most places one view area asks about along a bearing, and bearings.
const MOST_STEPS: usize = 400;
const MOST_BEARINGS: usize = 720;

/// Where `viewer` sees at the query's height: of places `step` apart along each
/// bearing, those in range and view for which `clear` says nothing is in the
/// way, joined up.
pub fn area(viewer: &Actor, query: sdk::AreaQuery, mut clear: impl FnMut([f32; 3]) -> bool) -> Vec<sdk::AreaSpan> {
    let or = |value: f32, default: f32| if value > 0.0 { value } else { default };
    let limit = match (query.range > 0.0, viewer.view_distance > 0.0) {
        (true, true) => query.range.min(viewer.view_distance),
        (true, false) => query.range,
        (false, true) => viewer.view_distance,
        (false, false) => 3000.0,
    };
    let degrees = or(query.degrees, 3.0).max(360.0 / MOST_BEARINGS as f32);
    let step = or(query.step, 50.0).max(limit / MOST_STEPS as f32);
    let bearings = (360.0 / degrees).round() as usize;
    let apart = 360.0 / bearings as f32;
    let look_yaw = viewer.look[1];
    // the middle bearing is where it looks
    let first = -((bearings / 2) as isize);
    let all = sdk::SIGHT_IN_RANGE | sdk::SIGHT_IN_VIEW;
    let mut spans = Vec::new();
    for bearing in first..first + bearings as isize {
        let yaw = wrapped(look_yaw + bearing as f32 * apart);
        let (sin, cos) = yaw.to_radians().sin_cos();
        let mut open: Option<sdk::AreaSpan> = None;
        for place in 1..=(limit / step) as usize {
            let out = place as f32 * step;
            let point = [viewer.eye[0] + out * cos, viewer.eye[1] + out * sin, query.height];
            if geometry(viewer, point).flags & all == all && clear(point) {
                // each place stands for the ground halfway to its neighbours
                let to = (out + step / 2.0).min(limit);
                open.get_or_insert(sdk::AreaSpan { yaw, from: out - step / 2.0, to }).to = to;
            } else {
                spans.extend(open.take());
            }
        }
        spans.extend(open);
    }
    spans
}

/// The points of an actor looked at: its eyes, then its middle.
fn points(target: &Actor) -> [[f32; 3]; 2] {
    [target.eye, target.position]
}

/// The flag for the way to a point: clear, hidden by smoke alone, or neither.
/// `in_way` gives what a line check with the flags stops at, and `smoke` says
/// whether that is a smoke cloud.
fn way<T: Copy>(mut in_way: impl FnMut(u32) -> Option<T>, smoke: impl FnOnce(T) -> bool) -> u32 {
    match in_way(TRACE_FLAGS) {
        None => sdk::SIGHT_CLEAR,
        Some(first) if smoke(first) && in_way(SOLID_FLAGS).is_none() => sdk::SIGHT_SMOKE,
        Some(_) => 0,
    }
}

/// How much of a point is seen, to pick the better of two: what smoke hides
/// counts for more than what a wall does, and for less than what is clear.
fn score(flags: u32) -> u32 {
    let most = sdk::SIGHT_IN_RANGE | sdk::SIGHT_IN_VIEW | sdk::SIGHT_CLEAR;
    2 * (flags & most).count_ones() + u32::from(flags & sdk::SIGHT_SMOKE != 0)
}

/// What `World` keeps to read actors.
pub struct Reader {
    world: World,
    checked: bool,
    /// Whether the light can be asked for.
    lit: bool,
    /// What was found in a frame, so that asking about one pair after another
    /// reads the level once.
    seen: Option<(u32, Vec<Found>)>,
    /// The level's lights as of a frame, found likewise.
    shining: Option<(u32, Vec<Light>)>,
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
            let checked = signature::locate(FAST_TRACE).is_ok();
            let lit = signature::locate(LUMINOSITY).is_ok();
            Reader { world, checked, lit, seen: None, shining: None }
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

/// Moves the player or guard `id` so that the middle of them is at `place`.
/// False when no player or guard has that id, the place is not numbers or the
/// game would not move them.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn teleport(id: u32, place: [f32; 3]) -> bool {
    if !place.iter().all(|c| c.is_finite()) {
        return false;
    }
    reading(|r| {
        let moving = |f: &Found| f.actor.id == id && matches!(f.actor.kind, sdk::ACTOR_PLAYER | sdk::ACTOR_GUARD);
        let Some(object) = r.now().iter().find(|f| moving(f)).map(|f| f.object) else { return false };
        let moved = (r.world.set_location)(object.cast_mut(), &place, 1) != 0;
        // what was read this frame has the old place
        r.seen = None;
        moved
    })
    .unwrap_or(false)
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

/// Where the actor `viewer` sees, at the query's height. None when it is not
/// there, or what is in the way cannot be asked of this version of the game.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn view_area(viewer: u32, query: sdk::AreaQuery) -> Option<Vec<sdk::AreaSpan>> {
    reading(|r| {
        let found = r.now();
        let viewer = found.iter().find(|f| f.actor.id == viewer)?;
        if !r.checked {
            return None;
        }
        if viewer.actor.flags & (sdk::ACTOR_DOWN | sdk::ACTOR_OFF) != 0 {
            return Some(Vec::new());
        }
        let eye = viewer.actor.eye;
        // the light a place must have, and who sees it regardless
        let need = match query.light {
            light if light > 0.0 => Some((light, None)),
            light if light < 0.0 => None,
            _ => viewer.dark.map(|dark| (dark.below, Some(dark))),
        };
        if need.is_some() && !r.lit {
            return None;
        }
        let lights = if need.is_some() { r.lights_now(&found) } else { Vec::new() };
        Some(area(&viewer.actor, query, |point| {
            r.in_way(viewer.object, eye, point, std::ptr::null(), TRACE_FLAGS).is_none()
                && need.is_none_or(|(below, dark)| {
                    dark.is_some_and(|dark| dark.close_to(&viewer.actor, point))
                        || r.light(&found, &lights, point).is_some_and(|light| light >= below)
                })
        }))
    })?
}

/// The light at a point. None outside a mission, or when it cannot be asked of
/// this version of the game.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn light_at(point: [f32; 3]) -> Option<f32> {
    reading(|r| {
        let found = r.now();
        if !r.lit {
            return None;
        }
        let lights = r.lights_now(&found);
        r.light(&found, &lights, point)
    })?
}

/// The light on a player or guard.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn actor_light(actor: u32) -> Option<f32> {
    reading(|r| r.now().iter().find(|f| f.actor.id == actor)?.light)?
}

/// The actor a line check from `source` stops at first between the two points.
///
/// # Safety
/// Only on the game's thread, with `source` an actor of the level.
pub(super) unsafe fn first_hit(source: *const u8, from: [f32; 3], to: [f32; 3], flags: u32) -> Option<*const u8> {
    reading(|r| if r.checked { r.in_way(source, from, to, std::ptr::null(), flags) } else { None })?
        .filter(|hit| !hit.is_null())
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
                    target.object != viewer.object
                        && r.seen(viewer, target).flags & (all | sdk::SIGHT_DARK) == all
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
                let mut found = self.found();
                self.lit_guards(&mut found);
                self.seen = Some((frame, found.clone()));
                found
            }
        }
    }

    /// The game keeps the light on a player, but not on a guard who is far from
    /// them, so a guard's is worked out where they stand.
    unsafe fn lit_guards(&mut self, found: &mut [Found]) {
        if !self.lit {
            return;
        }
        let lights = self.lights_now(found);
        for i in 0..found.len() {
            if found[i].actor.kind == sdk::ACTOR_GUARD {
                found[i].light = self.light(found, &lights, found[i].actor.position).or(found[i].light);
            }
        }
    }

    unsafe fn seen(&self, viewer: &Found, target: &Found) -> sdk::Sight {
        let mut best = None;
        for point in points(&target.actor) {
            let mut sight = geometry(&viewer.actor, point);
            if !self.checked {
                sight.flags |= sdk::SIGHT_UNCHECKED;
            } else {
                sight.flags |= self.way(viewer.object, viewer.actor.eye, point, target.object);
            }
            let score = score(sight.flags);
            if best.is_none_or(|(most, _)| score > most) {
                best = Some((score, sight));
            }
        }
        let mut sight = best.map_or_else(Default::default, |(_, sight)| sight);
        if viewer.actor.flags & (sdk::ACTOR_DOWN | sdk::ACTOR_OFF) == 0 {
            sight.flags |= sdk::SIGHT_AWAKE;
        }
        if let (Some(dark), Some(light)) = (viewer.dark, target.light) {
            if light < dark.below && !dark.close_to(&viewer.actor, target.actor.position) {
                sight.flags |= sdk::SIGHT_DARK;
            }
        }
        sight
    }

    /// The light at a point, with the zone's own light taken from whoever is
    /// nearest to it.
    unsafe fn light(&self, found: &[Found], lights: &[Light], point: [f32; 3]) -> Option<f32> {
        let away = |p: [f32; 3]| (0..3).map(|i| (p[i] - point[i]).powi(2)).sum::<f32>();
        let nearest = found
            .iter()
            .filter(|f| f.light.is_some())
            .min_by(|a, b| away(a.actor.position).total_cmp(&away(b.actor.position)))?;
        let level = pointer(nearest.object, XLEVEL);
        if level.is_null() {
            return None;
        }
        let near: Vec<*const u8> =
            lights.iter().filter(|l| away(l.place) <= l.reach * l.reach).map(|l| l.object).collect();
        // the engine takes a light out of the array only when it is not one, and
        // these all are
        let mut array = Lights { data: near.as_ptr(), len: near.len() as u32, room: near.len() as u32 };
        let ask: LightFn = std::mem::transmute(pointer(pointer(level, 0), POINT_LIGHT));
        Some(ask(level, &point, &mut array, &nearest.ambient, std::ptr::null()))
    }

    /// The lights as of this frame.
    unsafe fn lights_now(&mut self, found: &[Found]) -> Vec<Light> {
        let frame = crate::draw::frames();
        match &self.shining {
            Some((when, lights)) if *when == frame => lights.clone(),
            _ => {
                let lights = self.lights(found);
                self.shining = Some((frame, lights.clone()));
                lights
            }
        }
    }

    /// Every light of the level the actors are in.
    unsafe fn lights(&self, found: &[Found]) -> Vec<Light> {
        let Some(level) = found.iter().find(|f| f.light.is_some()).map(|f| word(f.object, LEVEL)) else {
            return Vec::new();
        };
        let Some(class) = self.world.number("Light") else { return Vec::new() };
        World::items(self.world.objects)
            .iter()
            .copied()
            .filter(|&o| !o.is_null() && World::is_a(o, class) && word(o, LEVEL) == level)
            .filter(|&o| {
                self.world.flag(o, "bIsLight") && self.world.flag(o, "bIsEchelonLight") && !self.world.flag(o, "bDeleteMe")
            })
            .filter_map(|object| {
                let radius: f32 = self.world.get(object, "DiffuseRadius")?;
                let spot = self.world.get::<u8>(object, "LightEffect")? == SPOT;
                let place = self.world.get(object, "Location")?;
                Some(Light { object, place, reach: if spot { radius * 2.0 } else { radius } })
            })
            .collect()
    }

    /// What a line check with these flags stops at between the two points,
    /// apart from the two actors themselves.
    unsafe fn in_way(
        &self,
        source: *const u8,
        start: [f32; 3],
        end: [f32; 3],
        target: *const u8,
        flags: u32,
    ) -> Option<*const u8> {
        let level = pointer(source, XLEVEL);
        if level.is_null() {
            // nothing can be asked, so nothing counts as clear
            return Some(std::ptr::null());
        }
        let check: LineCheckFn = std::mem::transmute(pointer(pointer(level, 0), LINE_CHECK));
        let mut hit = [0u32; 13];
        hit[9] = 1.0f32.to_bits();
        hit[10] = u32::MAX;
        check(level, &mut hit, source, &end, &start, flags, 0.0, 0.0, 0.0, 0, 0);
        let actor = hit[HIT_ACTOR] as *const u8;
        (!actor.is_null() && actor != target && actor != source).then_some(actor)
    }

    unsafe fn way(&self, source: *const u8, start: [f32; 3], end: [f32; 3], target: *const u8) -> u32 {
        way(|flags| self.in_way(source, start, end, target, flags), |first| self.is_smoke(first))
    }

    /// Whether it is the volume a smoke grenade sizes with its cloud.
    unsafe fn is_smoke(&self, actor: *const u8) -> bool {
        if actor.is_null() {
            return false;
        }
        let owner = self.world.reference(actor, "Owner");
        !owner.is_null() && self.world.number("ESmokeGrenade").is_some_and(|class| World::is_a(owner, class))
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
            if object.is_null() {
                continue;
            }
            // only an actor has a level: reading where it would be in a smaller
            // object can end outside the game's memory
            let pawn = World::is_a(object, layout.pawn_class);
            let sensor = !pawn && World::is_a(object, sensor_class);
            if !(pawn || sensor) || !live(object) || word(object, LEVEL) != level {
                continue;
            }
            let entry = if pawn {
                let controller = controllers.iter().find(|c| c.0 == object);
                let mut pawn = world.pawn(&layout, object, controller.map(|c| c.1), controller.is_some_and(|c| c.2));
                if controller.is_some_and(|c| Some(c.1) == local) {
                    pawn.actor.flags |= sdk::ACTOR_LOCAL;
                }
                pawn
            } else {
                let is = |class: Option<u32>| class.is_some_and(|class| World::is_a(object, class));
                let kind = if is(turret_class) {
                    sdk::ACTOR_TURRET
                } else if is(camera_class) {
                    sdk::ACTOR_CAMERA
                } else {
                    sdk::ACTOR_SENSOR
                };
                world.sensor(&layout, object, kind)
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
    pub(super) unsafe fn number(&self, text: &str) -> Option<u32> {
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

    pub(super) unsafe fn field(&self, object: *const u8, name: &'static str) -> Variable {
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

    pub(super) unsafe fn get<T: Copy>(&self, object: *const u8, name: &'static str) -> Option<T> {
        let (at, _) = self.field(object, name)?;
        Some(object.add(at).cast::<T>().read_unaligned())
    }

    pub(super) unsafe fn flag(&self, object: *const u8, name: &'static str) -> bool {
        self.field(object, name).is_some_and(|(at, mask)| word(object, at) & mask != 0)
    }

    pub(super) unsafe fn set_flag(&self, object: *mut u8, name: &'static str, on: bool) {
        if let Some((at, mask)) = self.field(object, name) {
            let now = word(object, at);
            let then = if on { now | mask } else { now & !mask };
            object.add(at).cast::<u32>().write_unaligned(then);
        }
    }

    pub(super) unsafe fn reference(&self, object: *const u8, name: &'static str) -> *const u8 {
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
        let level = self.reference(pawn, "Level");
        let difficulty = if level.is_null() { None } else { self.get::<u8>(level, "m_eMissionDifficulty") };
        let goggles = self.flag(pawn, "bUseNightVision") || self.flag(pawn, "bUseThermalVision");
        Found {
            actor,
            object: pawn,
            targeted,
            light: self.get(pawn, "LuminosityFactor"),
            ambient: self.get(pawn, "RelevantAmbientColor").unwrap_or(0),
            dark: (!player && !goggles).then(|| Dark::of(difficulty.unwrap_or(2))),
        }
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
        Found { actor, object: sensor, targeted, light: None, ambient: 0, dark: None }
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

    fn query() -> sdk::AreaQuery {
        sdk::AreaQuery { height: 100.0, degrees: 10.0, step: 100.0, ..sdk::AreaQuery::default() }
    }

    #[test]
    fn an_open_area_is_one_stretch_for_each_bearing_in_view() {
        let spans = area(&viewer(), query(), |_| true);
        assert_eq!(spans.len(), 9, "-40 to 40 degrees: {spans:?}");
        assert!(spans.iter().all(|s| s.from == 50.0 && s.to == 1000.0));
        assert_eq!((spans[0].yaw, spans[8].yaw), (-40.0, 40.0));
    }

    #[test]
    fn what_is_in_the_way_splits_or_ends_a_stretch() {
        // something low from 400 to 600 out, and a wall at 800
        let spans = area(&viewer(), query(), |p| {
            let out = p[0].hypot(p[1]);
            !(350.0..650.0).contains(&out) && out < 750.0
        });
        let ahead: Vec<(f32, f32)> = spans.iter().filter(|s| s.yaw == 0.0).map(|s| (s.from, s.to)).collect();
        assert_eq!(ahead, [(50.0, 350.0), (650.0, 750.0)]);
    }

    #[test]
    fn the_floor_close_under_a_lens_is_out_of_view() {
        let lens = Actor { look: [-45.0, 0.0, 0.0], view_angle: 40.0, view_distance: 0.0, ..viewer() };
        let spans = area(&lens, sdk::AreaQuery { height: 0.0, range: 1000.0, step: 10.0, ..query() }, |_| true);
        let ahead = spans.iter().find(|s| s.yaw == 0.0).unwrap();
        // 100 above the floor, looking from 25 to 65 degrees down
        assert!((ahead.from - 46.6).abs() < 10.0 && (ahead.to - 214.5).abs() < 10.0, "{ahead:?}");
    }

    #[test]
    fn darkness_hides_all_but_what_is_close_in_front() {
        let dark = Dark::of(2);
        assert!(dark.close_to(&viewer(), [100.0, 40.0, 100.0]));
        assert!(!dark.close_to(&viewer(), [100.0, 60.0, 100.0]), "off to the side");
        assert!(!dark.close_to(&viewer(), [160.0, 0.0, 100.0]), "too far");
        assert_eq!(Dark::of(1), Dark { below: 32.0, close: 125.0 });
        assert_eq!(Dark::of(3), Dark { below: 10.0, close: 200.0 });
    }

    #[test]
    fn smoke_is_said_only_when_it_alone_is_in_the_way() {
        let smoke = |hit| hit == "smoke";
        let vision = |hit| move |flags| (flags == TRACE_FLAGS).then_some(hit);
        assert_eq!(way(|_| None::<&str>, smoke), sdk::SIGHT_CLEAR);
        assert_eq!(way(vision("smoke"), smoke), sdk::SIGHT_SMOKE);
        assert_eq!(way(vision("pipe"), smoke), 0, "stops sight but is not smoke");
        assert_eq!(way(|flags| Some(if flags == TRACE_FLAGS { "smoke" } else { "wall" }), smoke), 0);
    }

    #[test]
    fn a_clear_point_wins_over_one_in_smoke_and_that_over_one_behind_a_wall() {
        let seen = sdk::SIGHT_IN_RANGE | sdk::SIGHT_IN_VIEW;
        assert!(score(seen | sdk::SIGHT_CLEAR) > score(seen | sdk::SIGHT_SMOKE));
        assert!(score(seen | sdk::SIGHT_SMOKE) > score(seen));
    }

    #[test]
    fn looking_backwards_wraps_around() {
        let behind = Actor { look: [0.0, 179.0, 0.0], view_angle_vertical: 40.0, ..viewer() };
        assert_ne!(flags(&behind, [-500.0, -20.0, 100.0]) & sdk::SIGHT_IN_VIEW, 0);
        assert_eq!(flags(&behind, [-500.0, 0.0, 400.0]) & sdk::SIGHT_IN_VIEW, 0, "too high");
    }
}
