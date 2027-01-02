//! The values the two copies of a co-op game send with every frame.
//!
//! The game sends six with every frame and waits for both players' before it runs
//! that frame. One is its check that the copies still agree and one is used while
//! loading. The other four are named for checksums it never takes, so SplinterAPI
//! sends its own there: `shared` a setting, `resync` a copy of the game's state.

use crate::{coop, coop_map, guard_sync, hooks, log, resync, shared, snapshot, trace, whistle, world};
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Compares one of the frame's values between the players, true when they match.
const COMPARE: &str = "83 ec 28 53 56 8b f1 57 8d 4c 24 10 e8 ?? ?? ?? ?? 8b 44 24 10 85 c0 75 18";
/// Reads one of a player's values for the current frame.
const READ: &str = "8b 44 24 08 83 f8 05 77 ?? ff 24 85 ?? ?? ?? ?? 8b 89 58 01 00 00";
/// Gets the values for a frame ready to send.
const SEND: &str = "83 ec 08 8b 44 24 0c 8b 00 56 57 8b f9 50 8d 4c 24 0c 8d b7 0c 0b 00 00 51";
/// Sets one of the local player's values for the frame being sent.
const WRITE: &str = "8b 44 24 04 83 f8 05 56 8b f1 0f 87 ?? ?? ?? ?? ff 24 85 ?? ?? ?? ?? e8";

/// Makes a frame's checksum, drawing one of the shared random numbers for it.
const CHECKSUM: &str = "83 ec 18 56 8b f1 8a 86 92 0a 00 00 84 c0 0f 84 ?? ?? 00 00 8b 86 8c 0a 00 00";
/// Adds what it is given to the total the check compares, and puts it with the
/// values being sent. Used each frame for the sum of how actors have turned.
const ADD: &str = "83 ec 08 53 8b 5c 24 14 8b 03 56 57 8b f9 50 8d 44 24 10 8d b7 0c 0b 00 00 50 8b ce e8";
/// The game's check that the copies agree.
const CHECK: u32 = 5;
/// The local player's part of the object `COMPARE` and `SEND` are called on.
const PLAYER: usize = 0x48;
/// In that object, the running total the check compares. Each frame's checksum is
/// added to it as the frame is sent.
const TOTAL: usize = 0xB0C;
/// In the object a player's values belong to, the station that owns it.
const OWNER: usize = 0x0C;

type ChecksumFn = unsafe extern "thiscall" fn(*mut c_void) -> u32;
type CompareFn = unsafe extern "thiscall" fn(*mut c_void, u32) -> u8;
type ReadFn = unsafe extern "thiscall" fn(*const c_void, *mut u32, u32) -> *mut u32;
type SendFn = unsafe extern "thiscall" fn(*mut c_void, *mut c_void);
type WriteFn = unsafe extern "thiscall" fn(*mut c_void, u32, *const u32);
type AddFn = unsafe extern "thiscall" fn(*mut c_void, u32, *const u32);

static CHECKSUMMED: AtomicUsize = AtomicUsize::new(0);
static COMPARED: AtomicUsize = AtomicUsize::new(0);
static READ_VALUE: AtomicUsize = AtomicUsize::new(0);
static SENT: AtomicUsize = AtomicUsize::new(0);
static WRITE_VALUE: AtomicUsize = AtomicUsize::new(0);
static ADDED: AtomicUsize = AtomicUsize::new(0);
/// Where the game keeps the sum of turns. 0 while it cannot be left out.
static TURNS: AtomicUsize = AtomicUsize::new(0);
/// The frame from which turns are left out of the check.
static NO_TURNS_FROM: AtomicU32 = AtomicU32::new(u32::MAX);

/// The players' stations and values, while they are being collected.
static COLLECTED: Mutex<Option<Vec<(u32, u32)>>> = Mutex::new(None);
/// The values last sent in slots 1 to 4, with the session and frame.
static LAST_SENT: Mutex<(usize, u32, [Option<u32>; 4])> = Mutex::new((0, 0, [None; 4]));

/// Installs the hooks, once. Both users need all of them.
pub fn hook() -> Result<(), String> {
    static HOOKED: OnceLock<Result<(), String>> = OnceLock::new();
    HOOKED.get_or_init(|| unsafe { install() }).clone()
}

unsafe fn install() -> Result<(), String> {
    coop::find_session()?;
    let compare = signature::locate(COMPARE)?;
    let read = signature::locate(READ)?;
    let send = signature::locate(SEND)?;
    WRITE_VALUE.store(signature::locate(WRITE)? as usize, Relaxed);
    let ok = hooks::create_at(read, on_read as *const (), &READ_VALUE)
        && hooks::create_at(send, on_send as *const (), &SENT)
        && hooks::create_at(compare, on_compare as *const (), &COMPARED)
        && hooks::enable();
    // without it the copies still play, and differ sooner
    match signature::locate(CHECKSUM) {
        Ok(checksum) if hooks::create_at(checksum, on_checksum as *const (), &CHECKSUMMED) && hooks::enable() => {}
        _ => log("co-op: the check's random number is left as it is"),
    }
    let turns = world::World::find().map(|world| world.turns_at());
    match turns.and_then(|at| signature::locate(ADD).map(|add| (at, add))) {
        Ok((at, add)) if hooks::create_at(add, on_add as *const (), &ADDED) && hooks::enable() => TURNS.store(at, Relaxed),
        _ => log("co-op: how actors turn stays in the check"),
    }
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

/// Whether this copy can leave turns out of the check.
pub fn can_ignore_turns() -> bool {
    TURNS.load(Relaxed) != 0
}

/// Leaves how actors have turned out of the check from frame `from`, or never.
/// Both copies must do it from the same frame.
pub fn ignore_turns(from: Option<u32>) {
    NO_TURNS_FROM.store(from.unwrap_or(u32::MAX), Relaxed);
}

/// A copy may turn a player a whole circle more or less than the other does, or
/// by a hair, which looks the same and adds up differently.
unsafe extern "thiscall" fn on_add(session: *mut c_void, first: u32, value: *const u32) {
    let game: AddFn = std::mem::transmute(ADDED.load(Relaxed));
    let left_out = value as usize == TURNS.load(Relaxed)
        && coop::in_coop()
        && coop::frames().0 >= NO_TURNS_FROM.load(Relaxed);
    let nothing = 0;
    game(session, first, if left_out { &nothing } else { value })
}

/// How often a copy has drawn a shared random number depends on what its player
/// sees, such as sparks and flickering lights. Seeding them from the frame number
/// just before the check draws one keeps that out of the check. Both copies must
/// do it, or neither.
unsafe extern "thiscall" fn on_checksum(session: *mut c_void) -> u32 {
    let game: ChecksumFn = std::mem::transmute(CHECKSUMMED.load(Relaxed));
    if !coop::in_coop() {
        return game(session);
    }
    let number = coop::frames().1;
    trace::drawing();
    let chosen = coop_map::active();
    if chosen || resync::seeds_check(number) {
        seed(number.wrapping_mul(0x9E37_79B9) ^ 0x5A5A_5A5A);
    }
    let checksum = game(session);
    if chosen {
        // so that the frames that follow start alike too
        seed(number.wrapping_mul(0x9E37_79B9));
    }
    checksum
}

unsafe fn seed(value: u32) {
    with_world(|world| world.reseed(value));
}

fn with_world(with: impl FnOnce(&world::World)) {
    // used on the game's thread only
    thread_local!(static WORLD: Option<world::World> = world::World::find().ok());
    WORLD.with(|world| {
        if let Some(world) = world {
            with(world);
        }
    });
}

/// Every player's station and value in `slot` for the frame about to run. A
/// station may be named more than once.
pub unsafe fn values(session: *mut c_void, slot: u32) -> Vec<(u32, u32)> {
    let game: CompareFn = std::mem::transmute(COMPARED.load(Relaxed));
    // comparing them reads every player's value, which `on_read` collects
    *crate::lock(&COLLECTED) = Some(Vec::new());
    game(session, slot);
    crate::lock(&COLLECTED).take().unwrap_or_default()
}

/// This copy's player's station.
pub unsafe fn station(session: *mut c_void) -> u32 {
    let owned = *session.cast::<u8>().add(PLAYER).cast::<*const u8>();
    *owned.add(OWNER).cast::<u32>()
}

/// The running total the check compares.
pub unsafe fn total(session: *mut c_void) -> *mut u32 {
    session.cast::<u8>().add(TOTAL).cast()
}

unsafe extern "thiscall" fn on_read(player: *const c_void, out: *mut u32, slot: u32) -> *mut u32 {
    let game: ReadFn = std::mem::transmute(READ_VALUE.load(Relaxed));
    let result = game(player, out, slot);
    if slot != CHECK {
        if let Some(players) = crate::lock(&COLLECTED).as_mut() {
            let owned = *(player as *const *const u8);
            let station = *(owned.add(OWNER) as *const u32);
            players.push((station, *out));
        }
    }
    result
}

unsafe extern "thiscall" fn on_send(session: *mut c_void, argument: *mut c_void) {
    let game: SendFn = std::mem::transmute(SENT.load(Relaxed));
    let running = coop::in_coop();
    let frame = if running { coop::frames().1 } else { 0 };
    if running {
        // before the game adds this frame's checksum to the total
        resync::sending(session, frame);
    }
    game(session, argument);
    if !running {
        return;
    }
    trace::sent(session, frame);
    snapshot::sent(session, frame);
    let mut last = crate::lock(&LAST_SENT);
    // a frame sent again keeps its values: the other copy may have them already
    if (last.0, last.1) != (session as usize, frame) {
        let [a, b, c] = resync::values(frame).map_or([None; 3], |v| v.map(Some));
        *last = (session as usize, frame, [shared::value(), a, b, c]);
    }
    let write: WriteFn = std::mem::transmute(WRITE_VALUE.load(Relaxed));
    for (slot, value) in (1..).zip(&last.2) {
        if let Some(value) = value {
            write(session.cast::<u8>().add(PLAYER).cast(), slot, value);
        }
    }
}

/// The game compares its check once for each frame it is about to run.
unsafe extern "thiscall" fn on_compare(session: *mut c_void, slot: u32) -> u8 {
    let game: CompareFn = std::mem::transmute(COMPARED.load(Relaxed));
    let mut same = game(session, slot);
    if slot == CHECK && coop::in_coop() {
        let frame = coop::frames().0;
        whistle::running(frame);
        if coop_map::active() {
            with_world(|world| unsafe { world::second::one_list(world) });
        }
        if same == 0 {
            trace::failed(frame);
        }
        same = resync::compared(session, frame, same != 0) as u8;
        if same != 0 {
            shared::compared(session, frame);
            guard_sync::running(session, frame);
        }
    }
    same
}
