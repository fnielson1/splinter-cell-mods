//! Keeps the players and guards facing the same way in both copies of a co-op
//! game, once how they turn is no longer part of the check.
//!
//! With each frame a copy sends the facing of two of them, taking turns. When the
//! frame is about to run, the other copy compares the host's with what it had
//! itself when it sent that frame, and turns by the difference. Only a
//! difference moves anyone, however long the frame took to arrive.

use std::collections::VecDeque;

/// How many characters go with each frame.
pub const EACH: usize = 2;
/// Frames of what was sent that are kept, more than a frame is sent ahead.
const KEPT: u32 = 64;
/// Frames after a correction in which a character is left alone, as what arrives
/// was sent before it.
const HELD: u32 = 12;

#[derive(Default)]
pub struct Facing {
    /// The frame, name and yaw of what this copy sent.
    sent: VecDeque<(u32, u16, u16)>,
    /// Those corrected, and until which frame they are left alone.
    held: Vec<(u16, u32)>,
}

/// Which of `count` characters go with frame `number`.
pub fn pick(number: u32, count: usize) -> impl Iterator<Item = usize> {
    (0..EACH.min(count)).map(move |i| (number as usize * EACH + i) % count)
}

impl Facing {
    /// The word to send with frame `number` for the character `name`, of which
    /// 65536 make a turn of `yaw`.
    pub fn send(&mut self, number: u32, name: u16, yaw: u16) -> u32 {
        while self.sent.front().is_some_and(|s| s.0 + KEPT < number) {
            self.sent.pop_front();
        }
        self.sent.push_back((number, name, yaw));
        (name as u32) << 16 | yaw as u32
    }

    /// Takes the host's word for frame `number`, which is about to run, and
    /// gives whom to turn and by how much.
    pub fn heard(&mut self, number: u32, word: u32) -> Option<(u16, i16)> {
        let (name, theirs) = ((word >> 16) as u16, word as u16);
        let own = self.sent.iter().rev().find(|s| s.0 == number && s.1 == name)?.2;
        let by = theirs.wrapping_sub(own) as i16;
        self.held.retain(|h| h.1 > number);
        if by == 0 || self.held.iter().any(|h| h.0 == name) {
            return None;
        }
        self.held.push((name, number + HELD));
        Some((name, by))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_gets_a_turn() {
        let mut seen: Vec<usize> = (0..5).flat_map(|number| pick(number, 10)).collect();
        seen.sort();
        assert_eq!(seen, (0..10).collect::<Vec<_>>());
        assert_eq!(pick(3, 1).collect::<Vec<_>>(), [0]);
        assert_eq!(pick(3, 0).count(), 0);
    }

    #[test]
    fn only_a_difference_turns_anyone_and_the_short_way_round() {
        let (mut host, mut joiner) = (Facing::default(), Facing::default());
        let word = host.send(5, 7, 10);
        joiner.send(5, 7, 10);
        assert_eq!(joiner.heard(5, word), None);
        let word = host.send(6, 7, 10);
        joiner.send(6, 7, 65530);
        assert_eq!(joiner.heard(6, word), Some((7, 16)));
        assert_eq!(host.heard(6, word), None, "the host's own");
    }

    #[test]
    fn what_was_sent_before_a_correction_is_not_applied_again() {
        let mut facing = Facing::default();
        for number in 1..=20 {
            facing.send(number, 7, 0);
        }
        assert_eq!(facing.heard(1, 7 << 16 | 100), Some((7, 100)));
        assert_eq!(facing.heard(2, 7 << 16 | 100), None);
        assert_eq!(facing.heard(13, 7 << 16 | 100), Some((7, 100)));
    }

    #[test]
    fn someone_this_copy_did_not_send_is_left_alone() {
        let mut facing = Facing::default();
        facing.send(1, 7, 0);
        assert_eq!(facing.heard(1, 8 << 16 | 100), None);
        assert_eq!(facing.heard(2, 7 << 16 | 100), None);
    }
}
