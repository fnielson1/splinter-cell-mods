//! Keeps the guards of a co-op game where the host has them.
//!
//! The copies simulate the guards each for itself and the game's check does not
//! look at where they are, so they can drift apart unnoticed. Here the host
//! sends every guard a few times a second, over a socket of our own beside the
//! game's, with the number of the frame it was read in. The other copy compares
//! that with what it had itself in the same frame and moves its guard by the
//! difference, so how long it took to arrive does not matter.
//!
//! This is the usual way of keeping state in step over a network:
//! - what arrives late or out of order is recognised by its frame number, and
//!   what is older than something already used is dropped;
//! - what has been corrected is also corrected in the readings kept, so that a
//!   message from before the correction does not ask for it again;
//! - a small error is taken out a part in each frame, a larger one faster, and
//!   only a very large one in one jump.
//!
//! Where a guard is and what health they have are corrected.
//! What they are doing (script state, what they hold, firing) is only told in the
//! log when it differs: setting those takes the game's own functions.

use crate::world::guards::{self, Guard};
use crate::{bind, coop_map, hooks, lock, log, net, ping, resync, world};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinSock::{WSAGetLastError, WSASetLastError, SOCKADDR_IN};

const MAGIC: [u8; 4] = *b"SCG3";
/// Frames from one sending to the next.
const EVERY: u32 = 3;
/// Readings kept to compare with, about 25 seconds of them.
const KEPT: usize = 256;
/// Guards in one datagram, which then stays under a usual network's limit.
const PER_PACKET: usize = 28;
/// A guard closer than this to the host's place is left there.
const NEAR: f32 = 3.0;
/// Once being moved, a guard is moved until this close.
const DONE: f32 = 0.5;
/// Farther than this a guard is put there at once, as walking them over would
/// take them through whatever is between.
const SNAP: f32 = 250.0;
/// The part of the error taken out in a frame, up to an error of `SMALL` and
/// from one of `LARGE`, and between the two in between.
const SLOW: f32 = 0.1;
const FAST: f32 = 0.3;
const SMALL: f32 = 30.0;
const LARGE: f32 = 150.0;
/// Frames from one report in the log to the next, about a minute.
const REPORT: u32 = 1800;
/// How far our port is from the one `coop_map` uses.
const BESIDE: u16 = 500;
const FRESH: Duration = Duration::from_secs(10);
/// A guard in one of these is held, carried or lying somewhere, and is not moved.
const HELD: [&str; 7] =
    ["s_Grabbed", "s_Carried", "s_Unconscious", "s_Dying", "s_Inert", "s_InitiallyDead", "s_InitiallyUnconscious"];

static ON: AtomicBool = AtomicBool::new(false);
static PEERS: Mutex<BTreeMap<(u16, SocketAddrV4), Instant>> = Mutex::new(BTreeMap::new());
static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn start() {
    ON.store(true, Relaxed);
    hooks::requested();
}

pub fn wanted() -> bool {
    ON.load(Relaxed)
}

/// The game sends from `socket` to `to`.
pub unsafe fn sent(socket: usize, to: &SOCKADDR_IN) {
    if !wanted() {
        return;
    }
    let ip = Ipv4Addr::from(to.sin_addr.S_un.S_addr.to_ne_bytes());
    if ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() {
        return;
    }
    let error = WSAGetLastError();
    let found = bind::real_port(socket);
    WSASetLastError(error);
    if let Some(own) = found {
        lock(&PEERS).insert((own, SocketAddrV4::new(ip, u16::from_be(to.sin_port))), Instant::now());
    }
}

fn beside(port: u16) -> u16 {
    coop_map::side(port).wrapping_add(BESIDE)
}

/// Sends as the game's own packets are sent, through a test's made-up lag too.
fn send(socket: &Arc<UdpSocket>, data: Vec<u8>, to: SocketAddrV4) {
    let socket = socket.clone();
    ping::later(move || net::send_unseen(&socket, &data, to));
}

/// The datagrams that carry the guards of frame `number`.
fn write(number: u32, guards: &[Guard]) -> Vec<Vec<u8>> {
    guards
        .chunks(PER_PACKET)
        .map(|part| {
            let mut data = MAGIC.to_vec();
            data.extend(number.to_le_bytes());
            data.extend(part.iter().flat_map(|g| g.words()).flat_map(u32::to_le_bytes));
            data
        })
        .collect()
}

fn read(data: &[u8]) -> Option<(u32, Vec<Guard>)> {
    let rest = data.strip_prefix(&MAGIC)?;
    if rest.len() < 4 || (rest.len() - 4) % (guards::WORDS * 4) != 0 {
        return None;
    }
    let words: Vec<u32> = rest.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
    Some((words[0], words[1..].chunks_exact(guards::WORDS).map(Guard::read).collect()))
}

/// What to change of one guard, all to be added to what they have now.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub name: u32,
    pub by: Option<[f32; 3]>,
    pub velocity: Option<[f32; 3]>,
    pub health: Option<i32>,
    pub gun_up: Option<bool>,
}

/// How far one guard still is from the host's.
#[derive(Clone, Copy, Default)]
struct Error {
    place: [f32; 3],
    velocity: [f32; 3],
    health: Option<i32>,
    gun_up: Option<bool>,
    moving: bool,
}

/// What was done since the last report.
#[derive(Default, Debug, PartialEq)]
struct Done {
    /// Times a guard started to be moved, and of those, was put there at once.
    moved: u32,
    snapped: u32,
    largest: f32,
}

fn length(of: [f32; 3]) -> f32 {
    of.iter().map(|d| d * d).sum::<f32>().sqrt()
}

/// The part of an error of `distance` taken out in one frame.
fn part(distance: f32) -> f32 {
    SLOW + (FAST - SLOW) * ((distance - SMALL) / (LARGE - SMALL)).clamp(0.0, 1.0)
}

/// This copy's own readings, and what is left to correct.
#[derive(Default)]
struct History {
    own: VecDeque<(u32, Vec<Guard>)>,
    errors: BTreeMap<u32, Error>,
    /// The newest frame of the host's that has been used.
    newest: u32,
    /// What each was last told to differ in, to tell of it once.
    told: BTreeMap<u32, [bool; 3]>,
    done: Done,
}

impl History {
    fn add(&mut self, number: u32, guards: Vec<Guard>) {
        // the game starts a mission over, counting again
        if self.own.back().is_some_and(|o| number <= o.0) {
            *self = History::default();
        }
        if self.own.len() == KEPT {
            self.own.pop_front();
        }
        self.own.push_back((number, guards));
    }

    /// Compares the host's guards of frame `number` with this copy's. Returns
    /// what to log.
    fn heard(&mut self, number: u32, host: &[Guard]) -> Vec<String> {
        let mut notes = Vec::new();
        if number < self.newest {
            return notes;
        }
        let Some((_, own)) = self.own.iter().find(|o| o.0 == number) else { return notes };
        self.newest = number;
        for theirs in host {
            let Some(mine) = own.iter().find(|g| g.name == theirs.name) else { continue };
            let behaviour = [(mine.state, mine.brain) != (theirs.state, theirs.brain), mine.holds != theirs.holds, mine.firing != theirs.firing];
            if behaviour != *self.told.entry(theirs.name).or_default() {
                self.told.insert(theirs.name, behaviour);
                let what = ["script state", "what is in hand", "firing"];
                let differ: Vec<&str> = what.into_iter().zip(behaviour).filter_map(|(w, d)| d.then_some(w)).collect();
                let differ = if differ.is_empty() { "nothing any more".into() } else { differ.join(", ") };
                notes.push(format!("guard {:08x} at frame {number} differs in {differ}", theirs.name));
            }
            if (mine.health > 0) != (theirs.health > 0) {
                if !self.errors.contains_key(&theirs.name) {
                    notes.push(format!("guard {:08x} at frame {number} has health {} here and {} on the host", theirs.name, mine.health, theirs.health));
                }
                // one alive on one copy only takes the game's own functions to kill
                self.errors.insert(theirs.name, Error::default());
                continue;
            }
            let held = HELD.iter().any(|name| [mine.state, theirs.state].contains(&world::hash(name.as_bytes())));
            let place: [f32; 3] = std::array::from_fn(|i| theirs.place[i] - mine.place[i]);
            let place = if held || !length(place).is_finite() { [0.0; 3] } else { place };
            let health = (mine.health != theirs.health && theirs.health > 0).then_some(theirs.health);
            let moving = self.errors.get(&theirs.name).is_some_and(|e| e.moving);
            let velocity = std::array::from_fn(|i| theirs.velocity[i] - mine.velocity[i]);
            // said again in every frame while it is up: this copy's own guard may
            // not be minded to aim, and would lower it at once
            let gun_up = (!held && (theirs.gun_up || mine.gun_up)).then_some(theirs.gun_up);
            // the newest word replaces what was left of the one before
            self.errors.insert(theirs.name, Error { place, velocity, health, gun_up, moving });
        }
        notes
    }

    /// What to change in this frame.
    fn step(&mut self) -> Vec<Change> {
        let mut changes = Vec::new();
        for (&name, error) in &mut self.errors {
            let distance = length(error.place);
            let health = error.health.take();
            let gun_up = error.gun_up;
            let (mut by, mut velocity) = (None, None);
            if distance > SNAP {
                by = Some(error.place);
                velocity = Some(error.velocity);
                self.done.snapped += 1;
                self.done.moved += 1;
            } else if distance > NEAR || (error.moving && distance > DONE) {
                if !error.moving {
                    self.done.moved += 1;
                }
                // not less than `DONE`, or the end is never reached
                let share = part(distance).max(DONE / distance).min(1.0);
                by = Some(error.place.map(|d| d * share));
            }
            if by.is_some() {
                self.done.largest = self.done.largest.max(distance);
            }
            error.moving = by.is_some() && distance <= SNAP;
            if let Some(by) = by {
                error.place = std::array::from_fn(|i| error.place[i] - by[i]);
            }
            if by.is_none() && health.is_none() && gun_up.is_none() {
                continue;
            }
            // the readings kept are as if it had been so all along
            for guard in self.own.iter_mut().flat_map(|o| o.1.iter_mut()).filter(|g| g.name == name) {
                if let Some(by) = by {
                    guard.place = std::array::from_fn(|i| guard.place[i] + by[i]);
                }
                if let Some(velocity) = velocity {
                    guard.velocity = std::array::from_fn(|i| guard.velocity[i] + velocity[i]);
                }
                if let Some(health) = health {
                    guard.health = health;
                }
            }
            changes.push(Change { name, by, velocity, health, gun_up });
        }
        changes
    }
}

struct State {
    session: usize,
    history: History,
    /// Whether this copy is the host's, once known.
    host: Option<bool>,
    world: Option<world::World>,
    /// One of the players, and where among the game's objects.
    player: Option<(usize, usize)>,
    socket: Option<(u16, Arc<UdpSocket>)>,
    last: u32,
    /// Since the last report: frames, the time taken all together and at worst.
    spent: (u32, Duration, Duration),
}

impl State {
    /// A socket beside the game's, and where the partner's is.
    fn channel(&mut self) -> Option<(&Arc<UdpSocket>, SocketAddrV4)> {
        let (own, peer) = {
            let mut peers = lock(&PEERS);
            peers.retain(|_, seen| seen.elapsed() < FRESH);
            peers.iter().max_by_key(|p| *p.1).map(|p| *p.0)?
        };
        if self.socket.as_ref().is_none_or(|s| s.0 != beside(own)) {
            let made = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, beside(own))).and_then(|s| s.set_nonblocking(true).map(|()| s));
            match made {
                Ok(socket) => self.socket = Some((beside(own), Arc::new(socket))),
                Err(error) => {
                    log(&format!("co-op: cannot keep guards in place, port {}: {error}", beside(own)));
                    ON.store(false, Relaxed);
                    return None;
                }
            }
        }
        Some((&self.socket.as_ref()?.1, SocketAddrV4::new(*peer.ip(), beside(peer.port()))))
    }
}

/// The game is about to run frame `number`.
pub unsafe fn running(session: *mut c_void, number: u32) {
    // moving a guard in one copy only is safe once turns are out of the check
    if !wanted() || !resync::keeps_facing(number) {
        return;
    }
    let mut guard = lock(&STATE);
    let state = guard.get_or_insert_with(|| State {
        session: 0,
        history: History::default(),
        host: None,
        world: world::World::find().ok(),
        player: None,
        socket: None,
        last: 0,
        spent: Default::default(),
    });
    if state.session != session as usize || number < state.last {
        state.session = session as usize;
        state.history = History::default();
        state.host = None;
        state.player = None;
    }
    let first = number != state.last;
    state.last = number;
    if !first {
        return;
    }
    if state.host.is_none() {
        state.host = resync::is_host(session);
        if let Some(host) = state.host {
            let what = if host { "sends where the guards are" } else { "keeps the guards where the host has them" };
            log(&format!("co-op: from frame {number} this copy {what}"));
        }
    }
    let Some(host) = state.host else { return };
    let started = Instant::now();
    work(state, host, number);
    let took = started.elapsed();
    state.spent = (state.spent.0 + 1, state.spent.1 + took, state.spent.2.max(took));
    if number % REPORT == 0 {
        let (frames, all, worst) = std::mem::take(&mut state.spent);
        let done = std::mem::take(&mut state.history.done);
        let mean = all.as_secs_f64() * 1000.0 / f64::from(frames.max(1));
        let moved = match host {
            true => String::new(),
            false => format!(", moved guards {} times ({} at once), at most {:.0} units", done.moved, done.snapped, done.largest),
        };
        log(&format!("co-op: guard sync took {mean:.2} ms a frame, at most {:.1}{moved}", worst.as_secs_f64() * 1000.0));
    }
}

unsafe fn work(state: &mut State, host: bool, number: u32) {
    if number % EVERY == 0 {
        let Some(world) = state.world.as_mut() else { return };
        // looking through every object is slow enough to be felt, so it is done
        // only while the player found earlier is not there
        if !state.player.is_some_and(|(at, player)| world.still_there(at, player)) {
            state.player = world.a_player_at();
        }
        let Some((_, player)) = state.player else { return };
        let found = world.guards(player as *const u8);
        if host {
            if let Some((socket, peer)) = state.channel() {
                for data in write(number, &found) {
                    send(socket, data, peer);
                }
            }
        } else {
            state.history.add(number, found);
        }
    }
    let Some((socket, peer)) = state.channel() else { return };
    if host {
        return;
    }
    // so that a router lets the host's answer in
    if number % (EVERY * 32) == 0 {
        send(socket, MAGIC.to_vec(), peer);
    }
    let mut data = [0; 2048];
    for _ in 0..64 {
        let Some((socket, peer)) = state.channel() else { return };
        let Some((len, from)) = net::receive_unseen(socket, &mut data) else { break };
        let Some((theirs, guards)) = (from == *peer.ip()).then(|| read(&data[..len])).flatten() else { continue };
        for note in state.history.heard(theirs, &guards) {
            log(&format!("co-op: {note}"));
        }
    }
    let changes = state.history.step();
    if let (Some(world), Some((at, player))) = (state.world.as_ref(), state.player) {
        if world.still_there(at, player) {
            world.change_guards(player as *const u8, &changes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard(name: u32, x: f32) -> Guard {
        Guard { name, place: [x, 2.0, 3.0], velocity: [1.0, 0.0, 0.0], health: 75, state: 1, brain: 1, holds: 0, gun_up: false, firing: false }
    }

    #[test]
    fn what_is_sent_is_read_back_in_parts() {
        let guards: Vec<Guard> = (0..PER_PACKET as u32 + 1).map(|i| guard(i, i as f32)).collect();
        let sent = write(9, &guards);
        assert_eq!(sent.len(), 2);
        assert!(sent.iter().all(|data| data.len() < 1400));
        let got: Vec<Guard> = sent.iter().flat_map(|data| read(data).unwrap().1).collect();
        assert_eq!(got, guards);
        assert_eq!(read(b"SCG1\0\0\0\0"), None);
        assert_eq!(read(&sent[0][..sent[0].len() - 1]), None);
    }

    /// Runs the corrections until none are left, and says how far guard 1 was
    /// moved along x and the largest single move.
    fn settle(history: &mut History) -> (f32, f32) {
        let (mut all, mut largest) = (0.0, 0.0f32);
        for _ in 0..200 {
            for change in history.step() {
                let by = change.by.map_or(0.0, |by| by[0]);
                all += by;
                largest = largest.max(by.abs());
            }
        }
        assert!(history.step().is_empty());
        (all, largest)
    }

    #[test]
    fn a_gun_the_host_has_up_is_held_up() {
        let up = Guard { gun_up: true, ..guard(1, 0.0) };
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        history.add(6, vec![guard(1, 0.0)]);
        history.add(9, vec![up]);
        history.heard(3, std::slice::from_ref(&up));
        assert_eq!(history.step()[0].gun_up, Some(true));
        assert_eq!(history.step()[0].gun_up, Some(true));
        // the host lowers it again
        history.heard(9, &[guard(1, 0.0)]);
        assert_eq!(history.step()[0].gun_up, Some(false));
        history.add(12, vec![guard(1, 0.0)]);
        history.heard(12, &[guard(1, 0.0)]);
        assert!(history.step().is_empty());
    }

    #[test]
    fn a_small_error_is_taken_out_a_little_at_a_time() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 100.0)]);
        history.heard(3, &[guard(1, 120.0)]);
        let (all, largest) = settle(&mut history);
        assert!((all - 20.0).abs() <= DONE, "{all}");
        assert!(largest <= 2.5, "{largest}");
        assert_eq!((history.done.moved, history.done.snapped), (1, 0));
    }

    #[test]
    fn a_very_large_error_is_taken_out_at_once() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        history.heard(3, &[guard(1, 900.0)]);
        assert_eq!(settle(&mut history), (900.0, 900.0));
        assert_eq!(history.done.snapped, 1);
    }

    #[test]
    fn a_message_from_before_a_correction_does_not_ask_for_it_again() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        history.add(6, vec![guard(1, 0.0)]);
        history.heard(3, &[guard(1, 50.0)]);
        let first: f32 = (0..4).flat_map(|_| history.step()).map(|c| c.by.unwrap()[0]).sum();
        // the host's next, read before any of that reached this copy
        history.heard(6, &[guard(1, 50.0)]);
        let rest = settle(&mut history).0;
        assert!((first + rest - 50.0).abs() <= DONE, "{first} then {rest}");
    }

    #[test]
    fn an_older_message_than_one_used_is_dropped() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        history.add(6, vec![guard(1, 0.0)]);
        history.heard(6, &[guard(1, 0.0)]);
        history.heard(3, &[guard(1, 100.0)]);
        assert!(history.step().is_empty());
    }

    #[test]
    fn next_to_nothing_is_left_alone() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        history.heard(3, &[guard(1, NEAR - 0.5)]);
        assert!(history.step().is_empty());
    }

    #[test]
    fn a_guard_who_is_held_is_not_moved() {
        let mut history = History::default();
        let held = Guard { state: world::hash(b"s_Carried"), ..guard(1, 0.0) };
        history.add(3, vec![held]);
        history.heard(3, &[Guard { place: [100.0, 2.0, 3.0], ..held }]);
        assert!(history.step().is_empty());
    }

    #[test]
    fn behaviour_is_told_of_once_and_not_changed() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        let theirs = Guard { state: 2, firing: true, ..guard(1, 0.0) };
        assert_eq!(history.heard(3, &[theirs]), ["guard 00000001 at frame 3 differs in script state, firing"]);
        assert!(history.step().is_empty());
        assert!(history.heard(3, &[theirs]).is_empty());
    }

    #[test]
    fn health_is_set_once_and_only_while_both_are_alive() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0), guard(2, 0.0)]);
        let notes = history.heard(3, &[Guard { health: 20, ..guard(1, 0.0) }, Guard { health: 0, ..guard(2, 0.0) }]);
        assert_eq!(notes, ["guard 00000002 at frame 3 has health 75 here and 0 on the host"]);
        assert_eq!(history.step(), [Change { name: 1, by: None, velocity: None, health: Some(20), gun_up: None }]);
        assert!(history.step().is_empty());
    }

    #[test]
    fn a_frame_this_copy_has_not_read_is_left() {
        let mut history = History::default();
        history.add(3, vec![guard(1, 0.0)]);
        history.heard(6, &[guard(1, 100.0)]);
        assert!(history.step().is_empty());
        history.add(1, vec![]);
        assert_eq!(history.own.len(), 1, "a mission started over");
    }
}
