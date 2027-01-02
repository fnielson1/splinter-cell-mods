//! The characters of the game in progress, taken and put back for a resync.
//!
//! Every object is in one global array and has a name, a class and an owner, and
//! where a script variable sits is itself recorded in an object. Characters are
//! moved with the engine's own functions, so that it keeps track of where they are.

pub mod actors;
pub mod guards;
pub mod natives;
pub mod objects;
pub mod props;
pub mod second;

use crate::coop;
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Code that reads the global array of objects, and where in it the address is.
const OBJECTS: (&str, usize) = ("8b 0d ?? ?? ?? ?? 8b 0c b1 39 59 18 0f 85 ?? ?? ?? ?? 39 59 34 0f", 2);
/// The same for the global array of names.
const NAMES: (&str, usize) = ("85 c0 74 1d 8b 0d ?? ?? ?? ?? 8b 14 b9 83 c2 0c 52 e8", 6);
/// The engine's functions that put an actor somewhere and turn it.
const SET_LOCATION: &str = "53 56 8b 74 24 10 57 6a 00 56 8b 74 24 18 8b 1e 6a 00 83 ec 0c 8b fc 8b c1 8b 48 7c";
const SET_ROTATION: &str = "83 ec 34 53 56 57 8b c1 33 d2 52 52 52 52 89 54 24 1c";
/// Seeds the random numbers, which are at `GENERATOR` in the co-op session.
const SEED: &str = "8b 44 24 04 89 01 c7 81 c0 09 00 00 01 00 00 00 ba 70 02 00 00";
const GENERATOR: usize = 0xB8;
/// In the generator, how far it is through its numbers.
const DRAWN: usize = 0x9C0;
/// In the co-op session, four words that go into the check, among them the game's
/// time and frame numbers.
const CHECKED: usize = 0x54;
/// Code that adds to the game's running sum of how actors have turned, and where
/// in it the sum's address is. The sum goes into the check with every frame.
const TURNS: (&str, usize) = ("74 1a 8d 44 24 14 50 b9 ?? ?? ?? ?? e8 ?? ?? ?? ?? 5e 8d 4c 24 0c 5f e9", 8);

// Object
const OUTER: usize = 0x18;
const NAME: usize = 0x20;
const CLASS: usize = 0x24;
const SUPER: usize = 0x28;
/// The level an actor is in.
const LEVEL: usize = 0x7C;
/// Where in a function the array with its script may be.
const SCRIPT: std::ops::Range<usize> = 0x2C..0x80;
const PROPERTY_OFFSET: usize = 0x44;
const BOOL_MASK: usize = 0x54;
const NAME_TEXT: usize = 0x0C;

/// The words of a copy before its characters: how many in all, and the seed.
pub const HEADER: usize = 2;
/// The words for each character: name, three of place, turn, roll and health.
pub const EACH: usize = 6 + EXTRA;

/// Experiment, shelved: where a patrol has got to. On the current goal: its target, the
/// patrol, the place along the curve and the flags. On the controller: the
/// patrol point's place and number.
const GOAL: [usize; 6] = [0x3C, 0x40, 0x44, 0xB8, 0xC0, 0xC8];
const PATROL: [usize; 4] = [0x9EC, 0x9F0, 0x9F4, 0xA00];
const EXTRA: usize = 10;
/// The longest copy taken.
pub const MOST: usize = HEADER + 96 * EACH;

#[repr(C)]
struct Array {
    data: *const *const u8,
    len: u32,
}

/// Where the variables are.
#[derive(Clone, Copy)]
struct Layout {
    pawn_class: u32,
    player_class: u32,
    pawn: usize,
    location: usize,
    rotation: usize,
    health: usize,
    deleted: (usize, u32),
}

#[derive(Clone, Copy)]
struct Character {
    object: *mut u8,
    name: u32,
    player: bool,
}

type MoveFn = unsafe extern "thiscall" fn(*mut u8, *const [f32; 3], u32) -> u32;
type TurnFn = unsafe extern "thiscall" fn(*mut u8, *const [i32; 3]) -> u32;
type SeedFn = unsafe extern "thiscall" fn(*mut c_void, u32);

pub struct World {
    objects: *const Array,
    names: *const Array,
    set_location: MoveFn,
    set_rotation: TurnFn,
    seed: SeedFn,
    turns: *mut u32,
    layout: Option<Layout>,
}

// The pointers are only followed on the game's thread.
unsafe impl Send for World {}

/// A seed to send. Only the host's is used, so it need not match anything.
pub fn seed() -> u32 {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let time = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() };
    time.wrapping_mul(0x9E37_79B9).wrapping_add(COUNT.fetch_add(1, Relaxed))
}

/// What is copied of one character.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    /// Its name, hashed.
    name: u32,
    place: [f32; 3],
    /// Pitch, yaw and roll, of which 65536 make a turn.
    turn: [i32; 3],
    health: i32,
    more: [u32; EXTRA],
}

impl Record {
    fn words(&self) -> [u32; EACH] {
        let [x, y, z] = self.place.map(f32::to_bits);
        let [pitch, yaw, roll] = self.turn.map(|v| v as u16 as u32);
        let health = self.health.clamp(i16::MIN.into(), i16::MAX.into()) as u16 as u32;
        let mut words = [0; EACH];
        words[..6].copy_from_slice(&[self.name, x, y, z, pitch | yaw << 16, roll | health << 16]);
        words[6..].copy_from_slice(&self.more);
        words
    }

    fn read(words: &[u32]) -> Record {
        Record {
            name: words[0],
            place: [words[1], words[2], words[3]].map(f32::from_bits),
            turn: [words[4] as u16, (words[4] >> 16) as u16, words[5] as u16].map(i32::from),
            health: (words[5] >> 16) as u16 as i16 as i32,
            more: words[6..EACH].try_into().unwrap(),
        }
    }
}

/// A copy to send: how many words, the seed, and the characters.
pub fn copy_of(seed: u32, records: &[Record]) -> Vec<u32> {
    let mut words = vec![0, seed];
    words.extend(records.iter().take((MOST - HEADER) / EACH).flat_map(Record::words));
    words[0] = words.len() as u32;
    words
}

fn records(words: &[u32]) -> impl Iterator<Item = &[u32]> {
    words.get(HEADER..).unwrap_or_default().chunks_exact(EACH)
}

/// How many characters a copy holds.
pub fn characters(words: &[u32]) -> usize {
    records(words).count()
}

/// How many of the host's characters `own` has otherwise, or not at all.
pub fn differing(own: &[u32], host: &[u32]) -> usize {
    records(host).filter(|theirs| !records(own).any(|mine| mine == *theirs)).count()
}

unsafe fn word(at: *const u8, offset: usize) -> u32 {
    at.add(offset).cast::<u32>().read_unaligned()
}

unsafe fn pointer(at: *const u8, offset: usize) -> *const u8 {
    at.add(offset).cast::<*const u8>().read_unaligned()
}

/// The same number for the same name on both copies.
pub(crate) fn hash(name: &[u8]) -> u32 {
    name.iter().fold(0x811C_9DC5, |h, &b| (h ^ b.to_ascii_lowercase() as u32).wrapping_mul(0x0100_0193))
}

impl World {
    pub fn find() -> Result<World, String> {
        let array = |(pattern, at): (&str, usize)| -> Result<*const Array, String> {
            let code = signature::locate(pattern)? as *const u8;
            Ok(unsafe { pointer(code, at) }.cast())
        };
        let turns = signature::locate(TURNS.0)? as *const u8;
        Ok(World {
            turns: unsafe { pointer(turns, TURNS.1) }.cast_mut().cast(),
            objects: array(OBJECTS)?,
            names: array(NAMES)?,
            set_location: unsafe { std::mem::transmute::<*mut c_void, MoveFn>(signature::locate(SET_LOCATION)?) },
            set_rotation: unsafe { std::mem::transmute::<*mut c_void, TurnFn>(signature::locate(SET_ROTATION)?) },
            seed: unsafe { std::mem::transmute::<*mut c_void, SeedFn>(signature::locate(SEED)?) },
            layout: None,
        })
    }

    unsafe fn items(array: *const Array) -> &'static [*const u8] {
        let array = &*array;
        if array.data.is_null() {
            return &[];
        }
        std::slice::from_raw_parts(array.data, array.len as usize)
    }

    /// The text of the name numbered `number`.
    unsafe fn text(&self, number: u32) -> &[u8] {
        let Some(&name) = Self::items(self.names).get(number as usize).filter(|n| !n.is_null()) else { return &[] };
        let start = name.add(NAME_TEXT);
        let len = (0..64).find(|&i| *start.add(i) == 0).unwrap_or(64);
        std::slice::from_raw_parts(start, len)
    }

    unsafe fn layout(&self) -> Option<Layout> {
        let number = |text: &str| {
            Self::items(self.names).iter().enumerate().find_map(|(i, &name)| {
                let matches = !name.is_null()
                    && text.bytes().chain(Some(0)).enumerate().all(|(j, want)| *name.add(NAME_TEXT + j) == want);
                matches.then_some(i as u32)
            })
        };
        let property = |owner: &str, name: &str, kind: &str| {
            let (owner, name, kind) = (number(owner)?, number(name)?, number(kind)?);
            Self::items(self.objects).iter().copied().find(|&object| {
                if object.is_null() || word(object, NAME) != name {
                    return false;
                }
                let (outer, class) = (pointer(object, OUTER), pointer(object, CLASS));
                !outer.is_null() && word(outer, NAME) == owner && !class.is_null() && word(class, NAME) == kind
            })
        };
        let offset = |owner, name, kind| property(owner, name, kind).map(|p| word(p, PROPERTY_OFFSET) as usize);
        let deleted = property("Actor", "bDeleteMe", "BoolProperty")?;
        Some(Layout {
            pawn_class: number("Pawn")?,
            player_class: number("PlayerController")?,
            pawn: offset("Controller", "Pawn", "ObjectProperty")?,
            location: offset("Actor", "Location", "StructProperty")?,
            rotation: offset("Actor", "Rotation", "StructProperty")?,
            health: offset("Pawn", "Health", "IntProperty")?,
            deleted: (word(deleted, PROPERTY_OFFSET) as usize, word(deleted, BOOL_MASK)),
        })
    }

    unsafe fn is_a(object: *const u8, class_name: u32) -> bool {
        let mut class = pointer(object, CLASS);
        while !class.is_null() {
            if word(class, NAME) == class_name {
                return true;
            }
            class = pointer(class, SUPER);
        }
        false
    }

    /// The characters of the level the players are in, in name order.
    unsafe fn list(&mut self) -> Vec<Character> {
        if self.layout.is_none() {
            self.layout = self.layout();
        }
        let Some(layout) = self.layout else { return Vec::new() };
        let objects = Self::items(self.objects);
        let live = |object: *const u8| !object.is_null() && word(object, layout.deleted.0) & layout.deleted.1 == 0;
        let players: Vec<*const u8> = objects
            .iter()
            .filter(|&&o| !o.is_null() && Self::is_a(o, layout.player_class) && live(o))
            .map(|&controller| pointer(controller, layout.pawn))
            .filter(|p| !p.is_null())
            .collect();
        let Some(level) = players.first().map(|&p| word(p, LEVEL)) else { return Vec::new() };
        let mut found: Vec<Character> = objects
            .iter()
            .filter(|&&o| !o.is_null() && Self::is_a(o, layout.pawn_class) && live(o) && word(o, LEVEL) == level)
            .map(|&object| Character {
                object: object.cast_mut(),
                name: hash(self.text(word(object, NAME))),
                player: players.contains(&object),
            })
            .collect();
        found.sort_by_key(|c| c.name);
        found
    }

    /// The bytes of the script of `owner`'s function `name`, if they are
    /// `length` long.
    pub unsafe fn script(&self, owner: &str, name: &str, length: usize) -> Option<*mut u8> {
        let function = Self::items(self.objects).iter().copied().find(|&object| {
            !object.is_null() && self.text(word(object, NAME)) == name.as_bytes() && {
                let outer = pointer(object, OUTER);
                !outer.is_null() && self.text(word(outer, NAME)) == owner.as_bytes()
            }
        })?;
        // an array of the bytes: where they are, how many, and room for how many
        SCRIPT.step_by(4).find_map(|at| {
            let (data, len, room) = (pointer(function, at), word(function, at + 4), word(function, at + 8));
            let found = len as usize == length && room >= len && room < 2 * len && data as usize > 0xFFFF;
            found.then_some(data.cast_mut())
        })
    }

    /// The offset of the variable `name` in `object`.
    unsafe fn variable(&self, object: *const u8, name: &'static str) -> Option<usize> {
        static KNOWN: std::sync::Mutex<Vec<((usize, &str), Option<usize>)>> = std::sync::Mutex::new(Vec::new());
        let key = (pointer(object, CLASS) as usize, name);
        if let Some(known) = crate::lock(&KNOWN).iter().find(|k| k.0 == key) {
            return known.1;
        }
        let mut found = None;
        let mut class = pointer(object, CLASS);
        while !class.is_null() && found.is_none() {
            found = Self::items(self.objects).iter().copied().find(|&p| {
                !p.is_null()
                    && pointer(p, OUTER) == class
                    && self.text(word(p, NAME)) == name.as_bytes()
                    && self.text(word(pointer(p, CLASS), NAME)).ends_with(b"Property")
            });
            class = pointer(class, SUPER);
        }
        let found = found.map(|p| word(p, PROPERTY_OFFSET) as usize);
        crate::lock(&KNOWN).push((key, found));
        found
    }

    /// Whether `interaction` is with a character that has no model, which the
    /// game's grab reads without looking.
    pub unsafe fn grabs_no_model(&self, interaction: *const u8) -> bool {
        let mut class = pointer(interaction, CLASS);
        while !class.is_null() && self.text(word(class, NAME)) != b"ENpcZoneInteraction" {
            class = pointer(class, SUPER);
        }
        if class.is_null() {
            return false;
        }
        let Some(at) = self.variable(interaction, "npc") else { return false };
        let npc = pointer(interaction, at);
        !npc.is_null() && self.variable(npc, "Mesh").is_some_and(|mesh| pointer(npc, mesh).is_null())
    }

    /// Whether a player is within `range` of the character `pawn`. Only the
    /// level's controllers are looked at, as the game asks this every frame.
    pub unsafe fn player_near(&self, pawn: *const u8, range: f32) -> bool {
        let next = |object: *const u8, name| match object.is_null() {
            true => std::ptr::null(),
            false => self.variable(object, name).map_or(std::ptr::null(), |at| pointer(object, at)),
        };
        let place = |object: *const u8| {
            let at = self.variable(object, "Location")?;
            Some(object.add(at).cast::<[f32; 3]>().read_unaligned())
        };
        let Some(own) = place(pawn) else { return false };
        let mut controller = next(next(pawn, "Level"), "ControllerList");
        // a level has far fewer; a list that loops is not followed for ever
        for _ in 0..512 {
            if controller.is_null() {
                break;
            }
            if self.is_player(controller) {
                let theirs = next(controller, "Pawn");
                let near = !theirs.is_null()
                    && theirs != pawn
                    && place(theirs).is_some_and(|theirs| (0..3).map(|i| (theirs[i] - own[i]).powi(2)).sum::<f32>() <= range * range);
                if near {
                    return true;
                }
            }
            controller = next(controller, "nextController");
        }
        false
    }

    unsafe fn is_player(&self, object: *const u8) -> bool {
        let mut class = pointer(object, CLASS);
        while !class.is_null() && self.text(word(class, NAME)) != b"PlayerController" {
            class = pointer(class, SUPER);
        }
        !class.is_null()
    }

    unsafe fn controller(&self, pawn: *const u8) -> Option<*mut u8> {
        static NUMBER: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
        let class = (*NUMBER.get_or_init(|| {
            (0..Self::items(self.names).len() as u32).find(|&i| self.text(i) == b"Controller")
        }))?;
        let layout = self.layout?;
        Self::items(self.objects)
            .iter()
            .copied()
            .find(|&o| !o.is_null() && Self::is_a(o, class) && pointer(o, layout.pawn) == pawn)
            .map(|o| o.cast_mut())
    }

    /// The guard's controller and current goal, if it has them.
    unsafe fn goal(&self, pawn: *const u8) -> Option<(*mut u8, *mut u8)> {
        let controller = self.controller(pawn)?;
        let list = pointer(controller, self.variable(controller, "GoalList")?);
        if list.is_null() {
            return None;
        }
        let goal = pointer(list, self.variable(list, "pHead")?).cast_mut();
        (!goal.is_null()).then_some((controller, goal))
    }

    unsafe fn patrol(&self, pawn: *const u8) -> [u32; EXTRA] {
        let mut more = [0; EXTRA];
        if let Some((controller, goal)) = self.goal(pawn) {
            for (i, &at) in GOAL.iter().enumerate() {
                more[i] = word(goal, at);
            }
            for (i, &at) in PATROL.iter().enumerate() {
                more[GOAL.len() + i] = word(controller, at);
            }
        }
        more
    }

    unsafe fn take_patrol(&self, pawn: *const u8, more: &[u32; EXTRA]) {
        // a guard without a goal here or there is left alone
        if let Some((controller, goal)) = self.goal(pawn) {
            if more.iter().any(|&w| w != 0) {
                for (i, &at) in GOAL.iter().enumerate() {
                    goal.add(at).cast::<u32>().write_unaligned(more[i]);
                }
                for (i, &at) in PATROL.iter().enumerate() {
                    controller.add(at).cast::<u32>().write_unaligned(more[GOAL.len() + i]);
                }
            }
        }
    }

    /// Where the game keeps that sum.
    pub fn turns_at(&self) -> usize {
        self.turns as usize
    }

    /// The running sum of how actors have turned.
    pub unsafe fn turns(&self) -> u32 {
        self.turns.read_unaligned()
    }

    /// How many shared random numbers have been drawn since they were seeded,
    /// counting again every 624.
    pub unsafe fn draws(&self) -> u32 {
        let session = coop::session();
        if session.is_null() {
            return 0;
        }
        word(session.cast(), GENERATOR + DRAWN)
    }

    pub unsafe fn session_words(&self, session: *const u8) -> [u32; 4] {
        // all but the third are single bytes, with whatever was there around them
        std::array::from_fn(|i| word(session, CHECKED + i * 4) & if i == 2 { u32::MAX } else { 0xFF })
    }

    /// One of the players. Slow.
    pub unsafe fn a_player(&mut self) -> Option<*const u8> {
        self.list().iter().find(|c| c.player).map(|c| c.object.cast_const())
    }

    /// The characters that `player`'s level has a controller for.
    unsafe fn controlled(&self, player: *const u8) -> Vec<*const u8> {
        let next = |object: *const u8, name| match object.is_null() {
            true => std::ptr::null(),
            false => self.variable(object, name).map_or(std::ptr::null(), |at| pointer(object, at)),
        };
        let mut controller = next(next(player, "Level"), "ControllerList");
        let mut found = Vec::new();
        // a list that loops is not followed for ever
        for _ in 0..512 {
            if controller.is_null() {
                break;
            }
            let pawn = next(controller, "Pawn");
            if !pawn.is_null() {
                found.push(pawn);
            }
            controller = next(controller, "nextController");
        }
        found
    }

    /// The same, each with a short form of its name, in an order that both copies
    /// of a co-op game share.
    pub unsafe fn by_short_name(&self, player: *const u8) -> Vec<(u16, *const u8)> {
        let mut found: Vec<(u16, *const u8)> = self
            .controlled(player)
            .into_iter()
            .map(|pawn| (hash(self.text(word(pawn, NAME))) as u16, pawn))
            .collect();
        found.sort_by_key(|c| c.0);
        found
    }

    /// Which way the character faces, of which 65536 make a turn.
    pub unsafe fn yaw(&self, pawn: *const u8) -> Option<u16> {
        self.variable(pawn, "Rotation").map(|at| word(pawn, at + 4) as u16)
    }

    /// Turns the character `by` that much.
    pub unsafe fn turn(&self, pawn: *const u8, by: i16) {
        if let Some(at) = self.variable(pawn, "Rotation") {
            let mut turn = pawn.add(at).cast::<[i32; 3]>().read_unaligned();
            turn[1] = turn[1].wrapping_add(by.into());
            (self.set_rotation)(pawn.cast_mut(), &turn);
        }
    }

    /// Adds a line to `text` for each character that `player`'s level has a
    /// controller for.
    pub unsafe fn describe(&self, player: *const u8, text: &mut String) {
        for pawn in self.controlled(player) {
            let read = |name| self.variable(pawn, name).map(|at| [0, 4, 8].map(|i| word(pawn, at + i)));
            if let (Some(place), Some(turn)) = (read("Location"), read("Rotation")) {
                let name = String::from_utf8_lossy(self.text(word(pawn, NAME)));
                let health = self.variable(pawn, "Health").map_or(0, |at| word(pawn, at) as i32);
                let [x, y, z] = place.map(f32::from_bits);
                let [pitch, yaw, roll] = turn.map(|v| v as i32);
                let _ = std::fmt::Write::write_fmt(text, format_args!(" {name} at {x} {y} {z} turn {pitch} {yaw} {roll} health {health}\n"));
            }
        }
    }

    /// Seeds the random numbers the two copies share.
    pub unsafe fn reseed(&self, value: u32) {
        let session = coop::session();
        if !session.is_null() {
            (self.seed)(session.cast::<u8>().add(GENERATOR).cast(), value);
        }
    }

    /// A copy of the characters, to send.
    pub unsafe fn capture(&mut self, seed: u32) -> Vec<u32> {
        let characters = self.list();
        let Some(layout) = self.layout else { return copy_of(seed, &[]) };
        let records: Vec<Record> = characters
            .iter()
            .map(|c| Record {
                name: c.name,
                place: c.object.add(layout.location).cast::<[f32; 3]>().read_unaligned(),
                turn: c.object.add(layout.rotation).cast::<[i32; 3]>().read_unaligned(),
                health: c.object.add(layout.health).cast::<i32>().read_unaligned(),
                more: self.patrol(c.object),
            })
            .collect();
        copy_of(seed, &records)
    }

    /// Puts every character where `words` has it, reseeds and starts the sum of
    /// turns again. Both copies must do
    /// this in the same frame, and do the same things, whether or not their
    /// character already is there. Returns what was done.
    pub unsafe fn apply(&mut self, words: &[u32]) -> String {
        let characters = self.list();
        let Some(layout) = self.layout else { return "nothing".into() };
        let session = coop::session();
        if !session.is_null() {
            (self.seed)(session.cast::<u8>().add(GENERATOR).cast(), words[1]);
        }
        // copies that have differed have summed different turns
        self.turns.write_unaligned(0);
        let (mut done, mut missing) = (0, 0);
        for record in records(words).map(Record::read) {
            let Some(c) = characters.iter().find(|c| c.name == record.name) else {
                missing += 1;
                continue;
            };
            (self.set_location)(c.object, &record.place, 1);
            (self.set_rotation)(c.object, &record.turn);
            c.object.add(layout.health).cast::<i32>().write_unaligned(record.health);
            if !c.player {
                self.take_patrol(c.object, &record.more);
            }
            done += 1;
        }
        // Blinks and eye movements are timed at random for each character. Copies
        // that have drawn differently have timed them differently, and would go
        // on drawing in different frames, so both time them again.
        for c in &characters {
            for name in ["NextBlinkTime", "NextEyeTime"] {
                if let Some(offset) = self.variable(c.object, name) {
                    c.object.add(offset).cast::<f32>().write_unaligned(0.0);
                }
            }
        }
        // and both copies start the guards afresh from there
        for c in characters.iter().filter(|c| !c.player) {
            let Some(controller) = self.controller(c.object) else { continue };
            for name in ["Velocity", "Acceleration", "OldAcceleration"] {
                if let Some(offset) = self.variable(c.object, name) {
                    c.object.add(offset).cast::<[f32; 3]>().write_unaligned([0.0; 3]);
                }
            }
            let facing = c.object.add(layout.rotation).cast::<[i32; 3]>().read_unaligned();
            controller.add(layout.rotation).cast::<[i32; 3]>().write_unaligned(facing);
            if let Some(offset) = self.variable(c.object, "DesiredRotation") {
                c.object.add(offset).cast::<[i32; 3]>().write_unaligned(facing);
            }
            for (name, len) in [
                ("StrictFocus", 3),
                ("PrevStrictFocus", 3),
                ("m_vTurningAnticipationFocusPoint", 3),
                ("FocusTimer", 1),
                ("FocusFrameCount", 1),
                ("m_fTorsoRotation", 1),
                ("EnvironmentCheckTimer", 1),
            ] {
                if let Some(offset) = self.variable(controller, name) {
                    for i in 0..len {
                        controller.add(offset + i * 4).cast::<u32>().write_unaligned(0);
                    }
                }
            }
            if let Some(holder) = self.variable(controller, "m_pTransitionController") {
                let planner = pointer(controller, holder).cast_mut();
                if !planner.is_null() {
                    if let Some(old) = self.variable(planner, "m_vOldDestination") {
                        planner.add(old).cast::<[f32; 3]>().write_unaligned([0.0; 3]);
                    }
                }
            }
        }
        format!("{done} characters, {missing} not here")
    }

    /// Moves a guard a little on this copy only, to test with.
    pub unsafe fn move_a_guard(&mut self) -> String {
        let characters = self.list();
        let Some(layout) = self.layout else { return "no characters".into() };
        let Some(guard) = characters.iter().find(|c| !c.player) else { return "no guard".into() };
        let mut place = guard.object.add(layout.location).cast::<[f32; 3]>().read_unaligned();
        place[0] += 100.0;
        (self.set_location)(guard.object, &place, 1);
        format!("moved guard {:08x} to {place:?}", guard.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_hash_alike_whatever_their_case() {
        assert_eq!(hash(b"EPanamianSoldier22"), hash(b"epanamiansoldier22"));
        assert_ne!(hash(b"EPanamianSoldier22"), hash(b"EPanamianSoldier23"));
    }

    fn record(name: u32, x: f32) -> Record {
        Record { name, place: [x, -2.5, 3.0], turn: [65535, 16384, 0], health: -5, more: [0; EXTRA] }
    }

    #[test]
    fn a_copy_is_read_as_it_was_written() {
        let taken = [record(1, 10.0), record(2, -0.0)];
        let words = copy_of(7, &taken);
        assert_eq!((words[0] as usize, words[1], characters(&words)), (words.len(), 7, 2));
        assert_eq!(records(&words).map(Record::read).collect::<Vec<_>>(), taken);
        assert_eq!(copy_of(7, &[]), [2, 7]);
        assert_eq!(characters(&copy_of(7, &[])), 0);
    }

    #[test]
    fn characters_that_differ_or_are_missing_are_counted() {
        let host = copy_of(1, &[record(1, 0.0), record(2, 0.0), record(3, 0.0)]);
        let own = copy_of(2, &[record(1, 0.0), record(2, 100.0), record(4, 0.0)]);
        assert_eq!(differing(&own, &host), 2);
        assert_eq!(differing(&host, &host), 0);
        assert_eq!(differing(&copy_of(1, &[]), &host), 3);
    }
}
