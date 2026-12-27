//! Keeps a co-op session going when the copies stop agreeing.
//!
//! The game compares a running total with every frame and ends the session when it
//! differs. When both players can, this instead has each copy send what it has
//! (`world`) in the frame values the game does not use. Both take the host's at
//! the same frame, reseed the random numbers they share and start the total again.
//!
//! Every decision follows from the frame number and the values of that frame, so
//! the two copies always make it alike.

use crate::{draw, frame, log, lock, world};
use splinter_api_sdk::wide;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

/// The frame values used here.
const SLOTS: [u32; 3] = [2, 3, 4];
/// Sent in the first of them to say this copy can resync.
const MARK: u32 = 0x5C5B_0001;
/// Frames from the failed check to the copy being taken.
const CAPTURE: u32 = 4;
/// Frames from the failed check to the first frame that carries the copy. The
/// game sends a frame some frames ahead of running it, fewer than this leaves.
const START: u32 = 24;
/// Frames from taking the host's copy to the frame whose checksum starts the
/// total again.
const REBASE: u32 = 16;
/// No more than this many resyncs in any `WINDOW` frames, about a minute.
const LIMIT: usize = 3;
const WINDOW: u32 = 1800;

/// What a player sent with a frame, with their station.
pub type Sent = (u32, [u32; 3]);

#[derive(Debug, PartialEq)]
pub enum Event {
    /// A check failed and a resync starts.
    Started,
    /// Take a copy of the game now and hand it to `captured`.
    Capture,
    /// Take on the host's copy now, in which this many characters differ.
    Apply(Vec<u32>, usize),
    /// The first check after a resync, passed or not.
    Checked(bool),
    /// The copies keep disagreeing, so the game gets its way.
    GaveUp,
}

struct Running {
    failed: u32,
    /// This copy's state, to send.
    out: Vec<u32>,
    /// The host's, as it arrives.
    inbox: Vec<u32>,
    applied: Option<u32>,
}

#[derive(Default)]
pub struct Resync {
    running: Option<Running>,
    /// The frames the recent resyncs started at.
    recent: Vec<u32>,
    last: u32,
}

impl Resync {
    /// The check of frame `number` gave `same`. Returns what the game is to be
    /// told, and what to do.
    pub fn compared(&mut self, number: u32, same: bool, players: &[Sent]) -> (bool, Vec<Event>) {
        // the game starts a mission over, counting again
        if number <= self.last {
            *self = Resync::default();
        }
        self.last = number;
        let mut events = Vec::new();
        let host = players.iter().min_by_key(|p| p.0).copied();
        if let Some(running) = &mut self.running {
            match running.applied {
                // frames sent before the total started again still differ
                Some(applied) if number >= applied + REBASE => {
                    self.running = None;
                    events.push(Event::Checked(same));
                }
                Some(_) => return (true, events),
                None => {
                    if number == running.failed + CAPTURE {
                        events.push(Event::Capture);
                    }
                    if number >= running.failed + START {
                        let Some((_, words)) = host else { return (same, events) };
                        running.inbox.extend(words);
                        let len = running.inbox[0] as usize;
                        if !(world::HEADER..=world::MOST).contains(&len) {
                            self.running = None;
                            events.push(Event::GaveUp);
                            return (same, events);
                        }
                        if running.inbox.len() >= len {
                            running.inbox.truncate(len);
                            running.applied = Some(number);
                            let differ = world::differing(&running.out, &running.inbox);
                            events.push(Event::Apply(std::mem::take(&mut running.inbox), differ));
                        }
                    }
                    return (true, events);
                }
            }
        }
        if same {
            return (true, events);
        }
        let others = host.is_some_and(|(station, _)| players.iter().any(|p| p.0 != station));
        if !others || players.iter().any(|p| p.1[0] != MARK) {
            return (false, events);
        }
        self.recent.retain(|&at| number - at < WINDOW);
        if self.recent.len() >= LIMIT {
            events.push(Event::GaveUp);
            return (false, events);
        }
        self.recent.push(number);
        self.running = Some(Running { failed: number, out: Vec::new(), inbox: Vec::new(), applied: None });
        events.push(Event::Started);
        (true, events)
    }

    pub fn captured(&mut self, words: Vec<u32>) {
        if let Some(running) = &mut self.running {
            running.out = words;
        }
    }

    /// What to send with frame `number`.
    pub fn values(&self, number: u32) -> [u32; 3] {
        let chunk = self.running.as_ref().filter(|r| r.applied.is_none()).and_then(|running| {
            let at = number.checked_sub(running.failed + START)? as usize * 3;
            (at < running.out.len()).then(|| std::array::from_fn(|i| running.out.get(at + i).copied().unwrap_or(0)))
        });
        chunk.unwrap_or([MARK, 0, 0])
    }

    /// Whether the total starts again with the checksum of frame `number`.
    pub fn rebases(&self, number: u32) -> bool {
        self.running.as_ref().and_then(|r| r.applied).is_some_and(|applied| number == applied + REBASE)
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }
}

struct State {
    resync: Resync,
    session: usize,
    world: Option<world::World>,
    panel: u32,
    /// The last frame the total was started again for.
    rebased: u32,
    /// Once both players are known to have this, the frame from which the
    /// random numbers are seeded anew for every check.
    reseed_from: Option<u32>,
    reseeded: u32,
}

/// None while resyncing is off.
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// A difference asked for by `desync`, to test with.
static PERTURB: AtomicU8 = AtomicU8::new(0);
const NOTHING: u8 = 0;
const TOTAL: u8 = 1;
const GUARD: u8 = 2;
const KEEP: u8 = 3;
/// How far ahead of running a frame the game sends it.
static LEAD: AtomicU32 = AtomicU32::new(0);

pub fn start() {
    match frame::hook().and_then(|()| world::World::find()) {
        Ok(world) => {
            let panel = draw::panel_create();
            *lock(&STATE) = Some(State { resync: Resync::default(), session: 0, world: Some(world), panel, rebased: 0, reseed_from: None, reseeded: 0 });
            log("co-op: resyncs instead of disconnecting when both players can");
        }
        Err(message) => log(&format!("co-op: cannot resync: {message}")),
    }
}

/// Makes this copy differ from the other, to test with: the total only, a
/// guard's place, or the total from every frame on.
pub fn desync(what: &str) -> Result<(), String> {
    let kind = match what {
        "total" => TOTAL,
        "guard" => GUARD,
        "keep" => KEEP,
        "stop" => NOTHING,
        _ => return Err("desync takes total, guard, keep or stop".into()),
    };
    if !crate::coop::in_coop() {
        return Err("not in a co-op game".into());
    }
    PERTURB.store(kind, Relaxed);
    Ok(())
}

fn notice(panel: u32, shown: bool) {
    let text = wide(if shown { "Resynchronising with the host..." } else { "" });
    let len = text.len() - 1; // without the terminator
    unsafe { draw::panel_set(panel, text.as_ptr(), len) };
}

/// The game is about to run frame `number` and its check gave `same`.
pub unsafe fn compared(session: *mut c_void, number: u32, same: bool) -> bool {
    let mut guard = lock(&STATE);
    let Some(state) = guard.as_mut() else { return same };
    if state.session != session as usize {
        state.session = session as usize;
        state.resync = Resync::default();
        state.reseed_from = None;
        state.reseeded = 0;
        notice(state.panel, false);
        PERTURB.store(NOTHING, Relaxed);
    }
    let Some(world) = state.world.as_mut() else { return same };
    let perturb = PERTURB.load(Relaxed);
    if perturb == TOTAL {
        *frame::total(session) = (*frame::total(session)).wrapping_add(1);
        log(&format!("co-op: test, total changed at frame {number}"));
        PERTURB.store(NOTHING, Relaxed);
    } else if perturb == GUARD {
        log(&format!("co-op: test, at frame {number}: {}", world.move_a_guard()));
        PERTURB.store(NOTHING, Relaxed);
    }
    // only read when it can matter
    let ask = state.reseed_from.is_none() && number % 64 == 0;
    let players = if !same || state.resync.running() || ask {
        let slots = SLOTS.map(|slot| frame::values(session, slot));
        slots[0]
            .iter()
            .map(|&(station, first)| {
                let of = |slot: &[(u32, u32)]| slot.iter().find(|p| p.0 == station).map_or(0, |p| p.1);
                (station, [first, of(&slots[1]), of(&slots[2])])
            })
            .collect()
    } else {
        Vec::new()
    };
    // both copies see the same values for a frame, so both start at the same one
    if ask && players.iter().all(|p| p.1[0] == MARK) && players.iter().any(|p| p.0 != players[0].0) {
        state.reseed_from = Some(number + 64);
        log(&format!("co-op: from frame {} every check has its own random numbers", number + 64));
    }
    let (verdict, events) = state.resync.compared(number, same, &players);
    for event in events {
        match event {
            Event::Started => {
                let lead = LEAD.load(Relaxed);
                log(&format!("co-op: the copies differ at frame {number}, resyncing (frames sent {lead} ahead)"));
                notice(state.panel, true);
            }
            Event::Capture => {
                let words = world.capture(world::seed());
                log(&format!("co-op: took {} characters at frame {number}", world::characters(&words)));
                state.resync.captured(words);
            }
            Event::Apply(words, differ) => {
                let applied = world.apply(&words);
                log(&format!("co-op: at frame {number} took the host's {applied}, {differ} had differed"));
            }
            Event::Checked(passed) => {
                let result = if passed { "resynced" } else { "still different after resyncing" };
                log(&format!("co-op: {result} at frame {number}"));
                notice(state.panel, false);
            }
            Event::GaveUp => {
                log(&format!("co-op: gave up resyncing at frame {number}"));
                notice(state.panel, false);
            }
        }
    }
    verdict
}

/// The game is about to add the checksum of frame `number` to the total.
pub unsafe fn sending(session: *mut c_void, number: u32) {
    LEAD.store(number.saturating_sub(crate::coop::frames().0), Relaxed);
    let mut guard = lock(&STATE);
    let Some(state) = guard.as_mut() else { return };
    if state.session == session as usize && state.rebased != number && state.resync.rebases(number) {
        state.rebased = number;
        *frame::total(session) = 0;
        log(&format!("co-op: the total starts again with frame {number}"));
    }
    // How often each copy has drawn a random number depends on things that do
    // not matter, such as blinking. Seeding from the frame number just before
    // the game draws one for its check keeps that out of the check, and out of
    // every later frame.
    if state.session == session as usize && state.reseeded != number && state.reseed_from.is_some_and(|from| number >= from) {
        state.reseeded = number;
        if let Some(world) = &state.world {
            world.reseed(session, number.wrapping_mul(0x9E37_79B9));
        }
    }
    if PERTURB.load(Relaxed) == KEEP {
        *frame::total(session) = (*frame::total(session)).wrapping_add(1);
    }
}

/// What to send with frame `number`, or None while resyncing is off.
pub fn values(number: u32) -> Option<[u32; 3]> {
    lock(&STATE).as_ref().map(|state| state.resync.values(number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const HOST: u32 = 0xC00001;
    const JOINER: u32 = 0xC00002;
    const LEAD: u32 = 3;

    /// Two copies in lockstep, each sending frames ahead of running them.
    #[derive(Default)]
    struct Game {
        copies: [Resync; 2],
        total: [u32; 2],
        sent: HashMap<u32, ([Sent; 2], bool)>,
        number: u32,
        /// What each copy took.
        taken: [Vec<Vec<u32>>; 2],
        gave_up: u32,
        /// Whether each copy can resync.
        able: [bool; 2],
    }

    impl Game {
        fn new(able: [bool; 2]) -> Game {
            Game { able, ..Default::default() }
        }

        fn send(&mut self, number: u32) {
            let mut frame = [(0, [0; 3]); 2];
            for (i, copy) in self.copies.iter().enumerate() {
                if copy.rebases(number) {
                    self.total[i] = 0;
                }
                self.total[i] = self.total[i].wrapping_add(number);
                let values = if self.able[i] { copy.values(number) } else { [0; 3] };
                frame[i] = ([HOST, JOINER][i], values);
            }
            // the totals travel with the frame
            self.sent.insert(number, (frame, self.total[0] == self.total[1]));
        }

        /// Runs a frame and tells whether the session goes on.
        fn run(&mut self) -> bool {
            self.number += 1;
            self.send(self.number + LEAD);
            let Some((players, same)) = self.sent.get(&self.number).copied() else { return true };
            let mut goes_on = true;
            for i in 0..2 {
                if !self.able[i] {
                    goes_on &= same;
                    continue;
                }
                let (verdict, events) = self.copies[i].compared(self.number, same, &players);
                goes_on &= verdict;
                for event in events {
                    match event {
                        // the host's 3 characters and the joiner's 2
                        Event::Capture => self.copies[i].captured(snapshot(3 - i, i as u32)),
                        Event::Apply(words, _) => self.taken[i].push(words),
                        Event::GaveUp => self.gave_up += 1,
                        _ => {}
                    }
                }
            }
            goes_on
        }

        fn run_for(&mut self, frames: u32) -> bool {
            (0..frames).all(|_| self.run())
        }
    }

    fn snapshot(characters: usize, mark: u32) -> Vec<u32> {
        let len = world::HEADER + characters * world::EACH;
        let mut words: Vec<u32> = (0..len as u32).map(|i| mark * 1000 + i).collect();
        words[0] = len as u32;
        words
    }

    #[test]
    fn both_copies_take_the_host_s_and_agree_again() {
        let mut game = Game::new([true; 2]);
        assert!(game.run_for(100));
        game.total[1] += 1;
        assert!(game.run_for(300), "the session goes on");
        assert_eq!(game.taken[0], [snapshot(3, 0)]);
        assert_eq!(game.taken[1], [snapshot(3, 0)]);
        assert!(!game.copies[0].running() && !game.copies[1].running());
        assert_eq!(game.total[0], game.total[1]);
    }

    #[test]
    fn a_copy_with_no_characters_can_be_the_host_s() {
        let mut game = Game::new([true; 2]);
        game.run_for(100);
        game.copies[0].compared(101, false, &[(HOST, [MARK, 0, 0]), (JOINER, [MARK, 0, 0])]);
        game.copies[0].captured(snapshot(0, 0));
        assert_eq!(game.copies[0].values(101 + START), [2, 1, 0]);
    }

    #[test]
    fn a_player_who_cannot_leaves_the_game_as_it_was() {
        for able in [[true, false], [false, true]] {
            let mut game = Game::new(able);
            assert!(game.run_for(100));
            game.total[1] += 1;
            assert!(!game.run_for(LEAD + 1));
        }
    }

    #[test]
    fn gives_up_after_three_in_a_minute() {
        let mut game = Game::new([true; 2]);
        game.run_for(100);
        for attempt in 0..3 {
            game.total[1] += 1;
            assert!(game.run_for(200), "resync {attempt}");
        }
        game.total[1] += 1;
        assert!(!game.run_for(20));
        assert_eq!(game.gave_up, 2, "each copy");
    }

    #[test]
    fn resyncs_again_after_a_minute() {
        let mut game = Game::new([true; 2]);
        game.run_for(100);
        for _ in 0..6 {
            game.total[1] += 1;
            assert!(game.run_for(WINDOW / 2));
        }
    }

    #[test]
    fn differences_during_a_resync_are_not_counted() {
        let mut game = Game::new([true; 2]);
        game.run_for(100);
        for _ in 0..30 {
            game.total[1] += 1;
            assert!(game.run());
        }
        assert!(game.run_for(300));
        assert_eq!(game.taken[0].len(), 1);
    }
}
