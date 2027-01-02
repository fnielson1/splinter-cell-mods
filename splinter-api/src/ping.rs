//! For tests on one PC: treats what this copy sends as a real connection would.
//! Only on in a copy started with one of these:
//!
//! - `SPLINTERAPI_PING`: a round trip in milliseconds (`200`), or a range it
//!   wanders in (`60-200`). Each copy holds its own packets for half of that.
//! - `SPLINTERAPI_LOSS`: how many packets in a hundred never leave.
//! - `SPLINTERAPI_REORDER`: how many in a hundred are held back longer, so that
//!   packets sent after them arrive first.

use crate::log;
use std::cmp::Reverse;
use std::collections::hash_map::RandomState;
use std::collections::BTreeMap;
use std::hash::BuildHasher;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// How long the ping stays at one value before it wanders on.
const STEP: Duration = Duration::from_millis(500);
/// How much longer a packet that arrives out of order is held, in milliseconds.
const LATE: (u64, u64) = (30, 150);
/// How often the log says what became of the packets.
const REPORT: u64 = 1000;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Asked {
    ping: (u64, u64),
    loss: u64,
    reorder: u64,
}

/// The lowest and highest round trip asked for.
fn parse(text: &str) -> Option<(u64, u64)> {
    let (low, high) = text.split_once('-').unwrap_or((text, text));
    let (low, high) = (low.trim().parse().ok()?, high.trim().parse().ok()?);
    (low <= high && high > 0 && high <= 2000).then_some((low, high))
}

/// So many in a hundred, from 1 to 100.
fn percent(text: &str) -> Option<u64> {
    text.trim().parse().ok().filter(|n| (1..=100).contains(n))
}

/// What the three settings come to, or nothing when none of them is set.
fn settings(ping: &str, loss: &str, reorder: &str) -> Option<Asked> {
    let (ping, loss, reorder) = (parse(ping), percent(loss), percent(reorder));
    if ping.is_none() && loss.is_none() && reorder.is_none() {
        return None;
    }
    Some(Asked { ping: ping.unwrap_or((0, 0)), loss: loss.unwrap_or(0), reorder: reorder.unwrap_or(0) })
}

fn asked() -> Option<Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let var = |name| std::env::var(name).unwrap_or_default();
        settings(&var("SPLINTERAPI_PING"), &var("SPLINTERAPI_LOSS"), &var("SPLINTERAPI_REORDER"))
    })
}

pub fn wanted() -> bool {
    asked().is_some()
}

/// A value between `low` and `high`, both included.
fn between(low: u64, high: u64, random: u64) -> u64 {
    low + random % (high - low + 1)
}

fn random() -> u64 {
    RandomState::new().hash_one(0u8)
}

/// Runs jobs when they are due, the earliest first.
struct Line {
    jobs: Sender<(Instant, Job)>,
}

impl Line {
    fn new() -> Line {
        let (jobs, given) = channel::<(Instant, Job)>();
        thread::spawn(move || {
            // by time, then by the order given
            let mut waiting = BTreeMap::<Reverse<(Reverse<Instant>, Reverse<u64>)>, Job>::new();
            let mut count = 0u64;
            loop {
                let next = waiting.first_key_value().map(|(Reverse((Reverse(at), _)), _)| *at);
                let got = match next {
                    // std's timeouts are precise to about a millisecond
                    Some(at) => given.recv_timeout(at.saturating_duration_since(Instant::now())),
                    None => given.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match got {
                    Ok((at, job)) => {
                        count += 1;
                        waiting.insert(Reverse((Reverse(at), Reverse(count))), job);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) if waiting.is_empty() => return,
                    Err(RecvTimeoutError::Disconnected) => {
                        thread::sleep(next.map_or(Duration::ZERO, |at| at.saturating_duration_since(Instant::now())));
                    }
                }
                while let Some(entry) = waiting.first_entry() {
                    let Reverse((Reverse(at), _)) = *entry.key();
                    if at > Instant::now() {
                        break;
                    }
                    entry.remove()();
                }
            }
        });
        Line { jobs }
    }

    fn add(&self, at: Instant, job: Job) {
        let _ = self.jobs.send((at, job));
    }
}

#[derive(Debug, PartialEq)]
enum Fate {
    Lost,
    /// Held back this many milliseconds more than the others.
    Late(u64),
    Normal,
}

/// What becomes of one packet, from two random numbers.
fn fate(asked: Asked, first: u64, second: u64) -> Fate {
    if first % 100 < asked.loss {
        Fate::Lost
    } else if first / 100 % 100 < asked.reorder {
        Fate::Late(between(LATE.0, LATE.1, second))
    } else {
        Fate::Normal
    }
}

/// Runs `send` when this packet would arrive, or never.
pub fn later(send: impl FnOnce() + Send + 'static) {
    struct State {
        line: Line,
        round_trip: u64,
        until: Instant,
        /// When the last packet that kept its place is due.
        last: Instant,
        sent: u64,
        lost: u64,
        late: u64,
    }
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    let Some(asked) = asked() else { return send() };
    let (low, high) = asked.ping;
    let state = STATE.get_or_init(|| {
        log(&format!(
            "ping: a test connection, round trip {low}-{high} ms, {}% lost, {}% out of order, for what is sent here",
            asked.loss, asked.reorder
        ));
        let now = Instant::now();
        Mutex::new(State { line: Line::new(), round_trip: high, until: now, last: now, sent: 0, lost: 0, late: 0 })
    });
    let mut state = crate::lock(state);
    let now = Instant::now();
    if now >= state.until {
        state.until = now + STEP;
        state.round_trip = between(low, high, random());
    }
    state.sent += 1;
    if state.sent % REPORT == 0 {
        log(&format!("ping: {} packets so far, {} lost, {} out of order", state.sent, state.lost, state.late));
    }
    // a falling ping alone does not put packets out of order
    let due = (now + Duration::from_millis(state.round_trip / 2)).max(state.last);
    match fate(asked, random(), random()) {
        Fate::Lost => state.lost += 1,
        Fate::Late(more) => {
            state.late += 1;
            state.line.add(due + Duration::from_millis(more), Box::new(send));
        }
        Fate::Normal => {
            state.last = due;
            state.line.add(due, Box::new(send));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ping_is_a_number_or_a_range() {
        assert_eq!(parse("200"), Some((200, 200)));
        assert_eq!(parse("60-200"), Some((60, 200)));
        assert_eq!(parse("0-200"), Some((0, 200)));
        for bad in ["", "0", "200-60", "fast", "60-", "5000"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!((0..100).all(|r| (60..=200).contains(&between(60, 200, r))));
        assert_eq!((between(60, 200, 0), between(60, 200, 140)), (60, 200));
    }

    #[test]
    fn any_of_the_three_settings_turns_it_on() {
        assert_eq!(settings("", "", ""), None);
        assert_eq!(settings("", "0", "101"), None);
        assert_eq!(settings("", "5", ""), Some(Asked { ping: (0, 0), loss: 5, reorder: 0 }));
        assert_eq!(settings("60-200", "", "10"), Some(Asked { ping: (60, 200), loss: 0, reorder: 10 }));
    }

    #[test]
    fn packets_are_lost_or_late_as_often_as_asked() {
        let asked = Asked { ping: (0, 0), loss: 5, reorder: 10 };
        let fates: Vec<_> = (0..10_000).map(|n| fate(asked, n, 0)).collect();
        assert_eq!(fates.iter().filter(|f| **f == Fate::Lost).count(), 500);
        // of those not lost, 10 in a hundred
        assert_eq!(fates.iter().filter(|f| **f == Fate::Late(LATE.0)).count(), 950);
        assert_eq!(fate(Asked { loss: 0, reorder: 0, ..asked }, 0, 0), Fate::Normal);
    }

    #[test]
    fn jobs_run_when_due_the_earliest_first() {
        let line = Line::new();
        let (done, seen) = channel();
        let start = Instant::now();
        for (name, delay) in [(1, 60), (2, 20), (3, 80), (4, 60)] {
            let done = done.clone();
            let job = move || done.send((name, start.elapsed())).unwrap();
            line.add(start + Duration::from_millis(delay), Box::new(job));
        }
        let ran: Vec<_> = (0..4).map(|_| seen.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(ran.iter().map(|r| r.0).collect::<Vec<_>>(), [2, 1, 4, 3]);
        assert!(ran[0].1 >= Duration::from_millis(20) && ran[3].1 >= Duration::from_millis(80), "{ran:?}");
    }
}
