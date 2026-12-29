//! A map's level file: what has been moved and deleted in it, one line each.
//!
//!   move <name> <x> <y> <z>
//!   delete <name>
//!
//! Names are the map's own, so a file means the same on every copy of the game.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Move([f32; 3]),
    Delete,
}

/// What was changed, by name. In the order of the names, so that the same
/// changes are always written the same way.
pub type Changes = BTreeMap<String, Change>;

/// The changes in a file's text, and the lines that were not understood, counted
/// from 1.
pub fn read(text: &str) -> (Changes, Vec<usize>) {
    let mut changes = Changes::new();
    let mut bad = Vec::new();
    for (number, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let change = match words[..] {
            [] => continue,
            [first, ..] if first.starts_with('#') => continue,
            ["delete", name] => Some((name, Change::Delete)),
            ["move", name, x, y, z] => {
                let at = [x, y, z].map(|w| w.parse::<f32>().ok().filter(|c| c.is_finite()));
                match at {
                    [Some(x), Some(y), Some(z)] => Some((name, Change::Move([x, y, z]))),
                    _ => None,
                }
            }
            _ => None,
        };
        match change {
            // the later of two lines about one thing counts
            Some((name, change)) => drop(changes.insert(name.to_string(), change)),
            None => bad.push(number + 1),
        }
    }
    (changes, bad)
}

pub fn write(changes: &Changes) -> String {
    changes
        .iter()
        .map(|(name, change)| match change {
            Change::Move([x, y, z]) => format!("move {name} {x:.1} {y:.1} {z:.1}\r\n"),
            Change::Delete => format!("delete {name}\r\n"),
        })
        .collect()
}

/// The saved changes with this session's over them.
pub fn merged(saved: &Changes, session: &Changes) -> Changes {
    let mut all = saved.clone();
    all.extend(session.iter().map(|(name, &change)| (name.clone(), change)));
    all
}

/// Tells one set of changes from another, to compare the two copies of a co-op
/// game.
pub fn fingerprint(changes: &Changes) -> u32 {
    write(changes).bytes().fold(0x811C_9DC5, |all, byte| (all ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// Makes each change with `make`, and gives the names it could not.
pub fn apply(changes: &Changes, mut make: impl FnMut(&str, Change) -> bool) -> Vec<&str> {
    changes.iter().filter(|(name, &change)| !make(name, change)).map(|(name, _)| name.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        let changes = Changes::from([
            ("SM_truck_1".into(), Change::Delete),
            ("Guard2".into(), Change::Move([1.5, -2.0, 94.0])),
        ]);
        assert_eq!(read(&write(&changes)), (changes, vec![]));
    }

    #[test]
    fn bad_lines_are_skipped_and_counted() {
        let text = "# a comment\n\ndelete A\nmove B 1 2\nmove C 1 x 3\nmove D 1 NaN 3\nremove E\nmove F 1 2 3\n";
        let (changes, bad) = read(text);
        assert_eq!(changes.keys().collect::<Vec<_>>(), ["A", "F"]);
        assert_eq!(bad, [4, 5, 6, 7]);
    }

    #[test]
    fn a_session_is_merged_over_what_was_saved() {
        let (saved, _) = read("move A 1 1 1\ndelete B\n");
        let (session, _) = read("delete A\nmove C 2 2 2\n");
        let (all, _) = read("delete A\ndelete B\nmove C 2 2 2\n");
        assert_eq!(merged(&saved, &session), all);
    }

    #[test]
    fn unknown_names_are_given_back_and_the_rest_made() {
        let (changes, _) = read("delete Gone\ndelete Here\n");
        let mut made = Vec::new();
        let failed = apply(&changes, |name, _| {
            made.push(name.to_string());
            name == "Here"
        });
        assert_eq!(failed, ["Gone"]);
        assert_eq!(made, ["Gone", "Here"]);
    }

    #[test]
    fn different_changes_have_different_fingerprints() {
        let print = |text| fingerprint(&read(text).0);
        assert_eq!(print("delete A\ndelete B\n"), print("delete B\n# note\ndelete A\n"));
        assert_ne!(print("delete A\n"), print("delete B\n"));
        assert_ne!(print("move A 1 2 3\n"), print("move A 1 2 4\n"));
    }
}
