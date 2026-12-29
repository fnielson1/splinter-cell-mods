//! Moving someone in a co-op game.
//!
//! Each copy runs its own simulation, so a move made in one alone ends the
//! session. A move asked for is sent with the frames instead (see `frame`), and
//! both copies make it as they are about to run the same one. `resync` sends what
//! this gives and hands it what each player sent.

use std::collections::VecDeque;

/// Sent by a copy with nothing else to send, to say it can do this.
pub const ABLE: u32 = 0x5C5B_0003;
/// Starts a move.
const TAG: u32 = 0x5C5B_0004;

/// Moves the player or guard `id`, in a co-op game in both copies a few frames
/// from now. False when it cannot be done.
///
/// # Safety
/// Only on the game's thread.
pub unsafe fn teleport(id: u32, place: [f32; 3]) -> bool {
    if crate::coop::in_coop() {
        crate::resync::move_both(id, place)
    } else {
        crate::world::actors::teleport(id, place)
    }
}

/// The actor's id and where it goes.
pub type Move = (u32, [f32; 3]);

#[derive(Default)]
pub struct Moves {
    asked: VecDeque<Move>,
    /// What is left to send of the move being sent.
    out: VecDeque<[u32; 2]>,
    /// What has arrived of each station's move.
    inbox: Vec<(u32, Vec<u32>)>,
}

impl Moves {
    pub fn ask(&mut self, to: Move) {
        self.asked.push_back(to);
    }

    /// The two values to send with the next frame, or None when there is nothing
    /// to move.
    pub fn next(&mut self) -> Option<[u32; 2]> {
        if self.out.is_empty() {
            let (id, [x, y, z]) = self.asked.pop_front()?;
            self.out.extend([[TAG, id], [x.to_bits(), y.to_bits()], [z.to_bits(), 0]]);
        }
        self.out.pop_front()
    }

    /// Takes the two values `station` sent with the frame about to run, and gives
    /// the move when that completes one.
    pub fn heard(&mut self, station: u32, words: [u32; 2]) -> Option<Move> {
        let Some(at) = self.inbox.iter().position(|m| m.0 == station) else {
            if words[0] == TAG {
                self.inbox.push((station, vec![words[1]]));
            }
            return None;
        };
        self.inbox[at].1.extend(words);
        if self.inbox[at].1.len() < 4 {
            return None;
        }
        let words = self.inbox.remove(at).1;
        let place = std::array::from_fn(|i| f32::from_bits(words[1 + i]));
        Some((words[0], place))
    }

    /// Forgets the moves on their way. Those not yet sent are kept.
    pub fn interrupted(&mut self) {
        self.out.clear();
        self.inbox.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: [f32; 3] = [1.0, -2.5, 300.0];

    #[test]
    fn a_move_arrives_whole() {
        let (mut sender, mut receiver) = (Moves::default(), Moves::default());
        sender.ask((7, PLACE));
        sender.ask((8, PLACE));
        let mut made = Vec::new();
        while let Some(words) = sender.next() {
            made.extend(receiver.heard(1, words));
        }
        assert_eq!(made, [(7, PLACE), (8, PLACE)]);
    }

    #[test]
    fn two_players_can_move_at_once() {
        let (mut one, mut two, mut receiver) = (Moves::default(), Moves::default(), Moves::default());
        one.ask((1, PLACE));
        two.ask((2, PLACE));
        let mut made = Vec::new();
        while let (Some(a), Some(b)) = (one.next(), two.next()) {
            made.extend(receiver.heard(1, a));
            made.extend(receiver.heard(2, b));
        }
        assert_eq!(made, [(1, PLACE), (2, PLACE)]);
    }

    #[test]
    fn an_interrupted_move_is_dropped() {
        let (mut sender, mut receiver) = (Moves::default(), Moves::default());
        sender.ask((7, PLACE));
        assert_eq!(receiver.heard(1, sender.next().unwrap()), None);
        sender.interrupted();
        receiver.interrupted();
        assert_eq!(sender.next(), None);
        assert_eq!(receiver.heard(1, [0x5C5B_0002, ABLE]), None, "idle values");
    }
}
