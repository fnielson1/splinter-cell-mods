//! The three rows F10 opens: the host's address, the port and this PC's address.

use crate::redirect::PORTS;
use std::net::Ipv4Addr;

#[derive(Clone, Copy)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Erase,
    Type(char),
}

pub struct Form {
    row: usize,
    host: String,
    port: String,
    /// The row's text is still the saved one, which typing replaces.
    fresh: [bool; 2],
    /// This PC's adapters; none when a port and adapter cannot be chosen.
    adapters: Vec<(String, Ipv4Addr)>,
    adapter: Option<Ipv4Addr>,
    local: bool,
}

impl Form {
    pub fn new(host: Option<Ipv4Addr>, port: Option<u16>, adapter: Option<Ipv4Addr>, adapters: Option<Vec<(String, Ipv4Addr)>>) -> Form {
        Form {
            row: 0,
            host: host.map_or_else(String::new, |ip| ip.to_string()),
            port: port.map_or_else(String::new, |p| p.to_string()),
            fresh: [host.is_some(), port.is_some()],
            local: adapters.is_some(),
            adapters: adapters.unwrap_or_default(),
            adapter,
        }
    }

    fn rows(&self) -> usize {
        if self.local { 3 } else { 1 }
    }

    pub fn press(&mut self, key: Key) {
        let rows = self.rows();
        match key {
            Key::Up => self.row = (self.row + rows - 1) % rows,
            Key::Down => self.row = (self.row + 1) % rows,
            Key::Left | Key::Right if self.row == 2 => self.step(matches!(key, Key::Right)),
            Key::Erase if self.row == 2 => self.adapter = None,
            Key::Erase | Key::Type(_) if self.row < 2 => self.edit(key),
            _ => {}
        }
    }

    fn edit(&mut self, key: Key) {
        let fresh = std::mem::take(&mut self.fresh[self.row]);
        let (text, most) = if self.row == 0 { (&mut self.host, 15) } else { (&mut self.port, 5) };
        if fresh {
            text.clear();
        }
        match key {
            Key::Erase => {
                text.pop();
            }
            Key::Type(c) if text.len() < most && (self.row == 0 || c != '.') => text.push(c),
            _ => {}
        }
    }

    /// The next or previous of "all" and the adapters.
    fn step(&mut self, forward: bool) {
        let count = self.adapters.len() + 1;
        let at = self.adapters.iter().position(|(_, a)| Some(*a) == self.adapter).map_or(0, |i| i + 1);
        let next = (at + if forward { 1 } else { count - 1 }) % count;
        self.adapter = next.checked_sub(1).map(|i| self.adapters[i].1);
    }

    /// What was chosen, unless a row does not make sense.
    pub fn values(&self) -> Option<(Option<Ipv4Addr>, Option<u16>, Option<Ipv4Addr>)> {
        let host = match self.host.as_str() {
            "" => None,
            text => Some(text.parse().ok()?),
        };
        let port = match self.port.as_str() {
            "" => None,
            text => Some(text.parse().ok().filter(|p| PORTS.contains(p))?),
        };
        Some((host, port, self.adapter))
    }

    pub fn lines(&self) -> Vec<String> {
        let row = |i: usize, name: &str, value: String| {
            let mark = if self.row == i { ">" } else { " " };
            let cursor = if self.row == i && i < 2 { "_" } else { "" };
            format!("{mark} {name}: {value}{cursor}")
        };
        let mut lines = vec![row(0, "HOST IP", self.host.clone())];
        if self.local {
            let port = if self.port.is_empty() && self.row != 1 { "game's own".into() } else { self.port.clone() };
            lines.push(row(1, "PORT", port));
            let adapter = match self.adapter {
                None => "all".into(),
                Some(ip) => match self.adapters.iter().find(|(_, a)| *a == ip) {
                    Some((name, _)) => format!("{name} {ip}"),
                    None => format!("{ip} (not here now)"),
                },
            };
            lines.push(row(2, "MY ADAPTER", adapter));
            lines.push("  Up/Down = row   Left/Right = adapter".into());
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 5);

    fn typed(form: &mut Form, text: &str) {
        text.chars().for_each(|c| form.press(Key::Type(c)));
    }

    #[test]
    fn each_row_is_typed_or_picked() {
        let mut form = Form::new(None, None, None, Some(vec![("Ethernet".into(), HOME)]));
        typed(&mut form, "10.0.0.2");
        form.press(Key::Down);
        typed(&mut form, "9300");
        form.press(Key::Down);
        form.press(Key::Right);
        assert_eq!(form.values(), Some((Some(Ipv4Addr::new(10, 0, 0, 2)), Some(9300), Some(HOME))));
        form.press(Key::Right);
        assert_eq!(form.values().unwrap().2, None);
    }

    #[test]
    fn typing_replaces_what_was_saved_and_nonsense_is_not_taken() {
        let mut form = Form::new(Some(HOME), None, None, None);
        typed(&mut form, "10.0");
        assert_eq!(form.values(), None);
        form.press(Key::Down);
        typed(&mut form, ".0.1");
        assert!(form.values().is_some());
        let mut form = Form::new(None, None, None, Some(Vec::new()));
        form.press(Key::Down);
        typed(&mut form, "80");
        assert_eq!(form.values(), None);
    }
}
