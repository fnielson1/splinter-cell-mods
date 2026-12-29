//! The guards and static objects of the level: listing them, aiming at them,
//! moving a guard and removing either.
//!
//! A static object can be removed but not moved: its position changes, and the
//! game goes on drawing it where it was.
//!
//! In co-op both copies have to make the same change on the same frame, so these
//! change nothing there except while `level` is applying the saved changes.

use super::{natives, pointer, word, World, CLASS, LEVEL, NAME};
use splinter_api_sdk as sdk;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

/// Set while the saved changes are being applied, when co-op may be changed.
pub static APPLYING: AtomicBool = AtomicBool::new(false);

/// The engine's line check for anything solid, as `actors` has it.
const SOLID: u32 = 0x17 | 0x20;

/// One guard or static object.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub name: String,
    pub class: String,
    pub position: [f32; 3],
    pub radius: f32,
    pub height: f32,
    pub flags: u32,
}

/// The level in play.
struct Level {
    world: World,
    id: u32,
    player: *const u8,
    guards: Vec<*const u8>,
}

static WORLD: Mutex<Option<Option<World>>> = Mutex::new(None);

/// Runs `with` on the level in play. None outside a mission.
///
/// `WORLD` is not held while `with` runs: what it calls in the game runs script
/// events, which the camera's hook sees, and that asks for it too. Holding it
/// stopped the game when a guard was removed with the camera taken.
unsafe fn level<R>(with: impl FnOnce(&Level) -> R) -> Option<R> {
    let mut world = crate::lock(&WORLD)
        .get_or_insert_with(|| World::find().map_err(|m| crate::log(&format!("objects: {m}"))).ok())
        .take()?;
    let characters = world.list();
    let player = characters.iter().find(|c| c.player).map(|c| c.object as *const u8);
    let Some(player) = player else {
        *crate::lock(&WORLD) = Some(Some(world));
        return None;
    };
    let guards = characters.iter().filter(|c| !c.player).map(|c| c.object as *const u8).collect();
    let level = Level { id: word(player, LEVEL), world, player, guards };
    let result = with(&level);
    *crate::lock(&WORLD) = Some(Some(level.world));
    Some(result)
}

impl Level {
    unsafe fn name(&self, object: *const u8) -> String {
        String::from_utf8_lossy(self.world.text(word(object, NAME))).into_owned()
    }

    unsafe fn is_static(&self, object: *const u8) -> bool {
        self.world.number("StaticMeshActor").is_some_and(|class| World::is_a(object, class))
    }

    /// Every actor of this level that has not been destroyed.
    unsafe fn actors(&self) -> impl Iterator<Item = *const u8> + '_ {
        let actor = self.world.number("Actor");
        World::items(self.world.objects).iter().copied().filter(move |&o| {
            // only an actor has a level: reading where it would be in a smaller
            // object can end outside the game's memory
            !o.is_null()
                && actor.is_some_and(|class| World::is_a(o, class))
                && word(o, LEVEL) == self.id
                && !self.world.flag(o, "bDeleteMe")
        })
    }

    /// The guards and the static objects in view.
    unsafe fn listed(&self) -> impl Iterator<Item = *const u8> + '_ {
        self.actors()
            .filter(move |&o| self.guards.contains(&o) || (self.is_static(o) && !self.world.flag(o, "bHidden")))
    }

    unsafe fn described(&self, object: *const u8) -> Object {
        let guard = self.guards.contains(&object);
        let size = |name| self.world.get::<f32>(object, name).unwrap_or(0.0);
        Object {
            name: self.name(object),
            class: String::from_utf8_lossy(self.world.text(word(pointer(object, CLASS), NAME))).into_owned(),
            position: self.world.get(object, "Location").unwrap_or_default(),
            radius: size("CollisionRadius"),
            height: size("CollisionHeight"),
            flags: if guard { sdk::OBJECT_GUARD | sdk::OBJECT_MOVABLE } else { 0 },
        }
    }

    unsafe fn find(&self, name: &str) -> Option<*const u8> {
        self.listed().find(|&o| self.world.text(word(o, NAME)).eq_ignore_ascii_case(name.as_bytes()))
    }

    unsafe fn info(&self) -> Option<*const u8> {
        let class = self.world.number("LevelInfo")?;
        self.actors().find(|&o| World::is_a(o, class))
    }

    /// False when the object has no such flag.
    unsafe fn set_flag(&self, object: *const u8, name: &'static str, on: bool) -> bool {
        let Some((at, mask)) = self.world.field(object, name) else { return false };
        let flags = object.add(at).cast_mut().cast::<u32>();
        let now = flags.read_unaligned();
        flags.write_unaligned(if on { now | mask } else { now & !mask });
        true
    }

    /// Destroys what the guard and their controller own, and then the guard,
    /// whose controller goes with them. The hat is the guard's; the guns, flare
    /// and the body armour are the controller's.
    unsafe fn remove_guard(&self, guard: *const u8) -> bool {
        let pawn = self.world.number("Pawn");
        let controller = self.world.number("Controller");
        let character = |o: *const u8| [pawn, controller].into_iter().flatten().any(|class| World::is_a(o, class));
        let mut owners = vec![guard];
        let theirs = self.world.reference(guard, "Controller");
        if !theirs.is_null() {
            owners.push(theirs);
        }
        let kept = owners.len();
        let mut next = 0;
        // what is owned may own more
        while next < owners.len() {
            let owner = owners[next];
            next += 1;
            for o in self.actors() {
                if !character(o) && self.world.reference(o, "Owner") == owner && !owners.contains(&o) {
                    owners.push(o);
                }
            }
        }
        for &owned in owners[kept..].iter().rev() {
            natives::destroy(owned);
        }
        natives::destroy(guard)
    }
}

/// Whether the level may be changed now.
fn may_change() -> bool {
    crate::coop::coop_running() == 0 || APPLYING.load(Relaxed)
}

/// Whether the engine's object has this name. False outside a mission.
///
/// # Safety
/// `object` must be an object of the engine, on the game's thread.
pub unsafe fn is_named(object: *const u8, name: &[u8]) -> bool {
    let mut kept = crate::lock(&WORLD);
    let slot = kept.get_or_insert_with(|| World::find().ok());
    slot.as_ref().is_some_and(|world| world.text(word(object, NAME)) == name)
}

/// Where the parameter `name` of the script function is among its parameters.
///
/// # Safety
/// `function` must be a function of the engine, on the game's thread.
pub unsafe fn parameter(function: *const u8, name: &[u8]) -> Option<usize> {
    let kept = crate::lock(&WORLD);
    let world = kept.as_ref()?.as_ref()?;
    World::items(world.objects)
        .iter()
        .copied()
        .find(|&p| !p.is_null() && pointer(p, super::OUTER) == function && world.text(word(p, NAME)) == name)
        .map(|p| word(p, super::PROPERTY_OFFSET) as usize)
}

/// How many degrees the local player sees from side to side.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn field_of_view() -> Option<f32> {
    level(|l| l.world.controller(l.player).and_then(|c| l.world.get::<f32>(c, "FovAngle")))?
}

/// Stops or starts the mission, as the pause menu does. False outside one.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn pause(on: bool) -> bool {
    level(|l| {
        // the level's own record, which says who paused it
        let Some(info) = l.info() else {
            crate::log("view: cannot pause: the level's record was not found");
            return false;
        };
        let Some((at, _)) = l.world.field(info, "Pauser") else {
            crate::log("view: cannot pause: no Pauser in this version of the game");
            return false;
        };
        let by = if on {
            // anything but nothing pauses; the player's own record is what the
            // game puts there
            let controller = l.world.controller(l.player);
            let record = controller.map(|c| l.world.reference(c, "PlayerReplicationInfo")).filter(|r| !r.is_null());
            let by = record.or(controller.map(|c| c.cast_const())).unwrap_or(l.player);
            by as usize
        } else {
            0
        };
        info.add(at).cast_mut().cast::<usize>().write_unaligned(by);
        !on || by != 0
    })
    .unwrap_or(false)
}

/// The local mission's first player, to tell one mission from the next.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn player() -> Option<usize> {
    level(|l| l.player as usize)
}

/// How many seconds the level has run, which a saved game keeps.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn level_time() -> Option<f32> {
    level(|l| {
        let info = l.info()?;
        l.world.get::<f32>(info, "TimeSeconds")
    })?
}

/// Every guard and static object of the level. Empty outside a mission.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn objects() -> Vec<Object> {
    level(|l| l.listed().map(|o| l.described(o)).collect()).unwrap_or_default()
}

/// The nearest thing that `hits` says a line of some length from the start
/// runs into, up to `length`. The engine gives the first thing it comes across,
/// which need not be the nearest, so ever shorter lines are asked about.
fn nearest<T: Copy>(length: f32, hits: impl Fn(f32) -> Option<T>) -> Option<T> {
    /// How much closer together than this two things are not told apart.
    const CLOSE: f32 = 4.0;
    let mut found = hits(length)?;
    let (mut clear, mut hit) = (0.0, length);
    while hit - clear > CLOSE {
        let middle = (clear + hit) / 2.0;
        match hits(middle) {
            Some(nearer) => (hit, found) = (middle, nearer),
            None => clear = middle,
        }
    }
    Some(found)
}

/// The guard or static object a line from `from` to `to` hits first.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn aim(from: [f32; 3], to: [f32; 3]) -> Option<Object> {
    let player = level(|l| l.player)?;
    let length = (0..3).map(|i| (to[i] - from[i]).powi(2)).sum::<f32>().sqrt();
    if !(length > 0.0 && length.is_finite()) {
        return None;
    }
    let hit = nearest(length, |d| {
        let end = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * d / length);
        super::actors::first_hit(player, from, end, SOLID)
    })?;
    level(|l| l.listed().find(|&o| o == hit).map(|o| l.described(o)))?
}

/// Moves a guard so that the middle of them is at `place`.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn move_object(name: &str, place: [f32; 3]) -> bool {
    if !may_change() || !place.iter().all(|c| c.is_finite()) {
        return false;
    }
    level(|l| {
        let Some(object) = l.find(name).filter(|o| l.guards.contains(o)) else { return false };
        (l.world.set_location)(object.cast_mut(), &place, 1) != 0
    })
    .unwrap_or(false)
}

/// Removes a guard or static object.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn remove_object(name: &str) -> bool {
    if !may_change() {
        return false;
    }
    level(|l| {
        let Some(object) = l.find(name) else { return false };
        if l.guards.contains(&object) {
            return l.remove_guard(object);
        }
        // hidden rather than destroyed: a game saved after destroying one crashes
        natives::no_collision(object);
        l.set_flag(object, "bHidden", true)
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod nearest_tests {
    use super::nearest;

    #[test]
    fn the_nearest_is_found_whichever_is_given_first() {
        // a wall far off is given before a truck in front of it
        let line = |length: f32| [(3000.0, "wall"), (600.0, "truck")].into_iter().find(|&(at, _)| length >= at).map(|(_, n)| n);
        assert_eq!(nearest(20_000.0, line), Some("truck"));
        assert_eq!(nearest(500.0, line), None);
    }
}
