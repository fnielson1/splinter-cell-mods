//! Drives the game's menus by what is on them, for mods and for remote control:
//! waits for a control, screen or mission, steers the menu cursor to a control
//! and clicks it.
//!
//! Jobs run one at a time on a thread of their own, so that asking never holds
//! the game up. A mod is told the outcome on the render thread.

use crate::input::{self, Key};
use crate::screen::{Control, Tree};
use crate::{draw, lock, screen};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Which control is meant. What is None matches anything; text ignores case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: Option<String>,
    pub name: Option<String>,
    pub kind: Option<String>,
    pub screen: Option<String>,
    pub value: Option<String>,
}

impl Query {
    fn matches(&self, c: &Control) -> bool {
        let is = |wanted: &Option<String>, has: &str| {
            wanted.as_ref().is_none_or(|w| w.to_lowercase() == has.to_lowercase())
        };
        is(&self.text, &c.text)
            && is(&self.name, &c.name)
            && is(&self.kind, c.kind)
            && is(&self.screen, c.screen)
            && is(&self.value, &c.value)
    }

    fn told(&self) -> String {
        let mut told = self.kind.clone().unwrap_or_else(|| "control".into());
        if let Some(text) = &self.text {
            told += &format!(" '{text}'");
        }
        if let Some(name) = &self.name {
            told += &format!(" named {name}");
        }
        if let Some(screen) = &self.screen {
            told += &format!(" on {screen}");
        }
        if let Some(value) = &self.value {
            told += &format!(" set to '{value}'");
        }
        told
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Goal {
    Click(Query),
    /// Scrolls until the control is in view.
    ScrollTo(Query),
    Control(Query),
    Screen(String),
    NoScreen(String),
    Mission,
    NoMission,
    Tap(Key, u64),
    Screenshot(String),
}

/// What a job needs of the game.
pub trait Game {
    fn tree(&mut self) -> Tree;
    fn cursor(&mut self) -> (u32, u32);
    fn move_mouse(&mut self, x: i32, y: i32);
    /// False when the input cannot be taken now.
    fn key(&mut self, key: Key, down: bool) -> bool;
    /// False when the input cannot be taken now.
    fn wheel(&mut self, up: bool) -> bool;
    fn screenshot(&mut self, path: &str) -> Result<(), String>;
    fn now(&mut self) -> u64;
    fn sleep(&mut self, ms: u64);
}

fn line(c: &Control) -> String {
    let mut told = format!("  {} {} '{}'", c.screen, c.kind, c.text);
    if !c.value.is_empty() {
        told += &format!(" = '{}'", c.value);
    }
    if let Some((low, high)) = c.range {
        told += &format!(" of {low} to {high}");
    }
    if !c.name.is_empty() {
        told += &format!(" {}", c.name);
    }
    if c.focused {
        told += " focused";
    }
    if !c.enabled {
        told += " disabled";
    }
    if c.scroll.is_some() {
        told += " out of view";
    }
    told
}

fn on_screen(tree: &Tree) -> String {
    let screens = if tree.screens.is_empty() { "none".into() } else { tree.screens.join(", ") };
    let mut told = format!("screens: {screens}; co-op frame {}", tree.coop_frame);
    for control in &tree.controls {
        told.push('\n');
        told += &line(control);
    }
    told
}

/// Reads the tree until `test` gives something.
fn wait<G: Game, T>(
    game: &mut G,
    end: u64,
    wanted: &str,
    mut test: impl FnMut(&Tree) -> Result<Option<T>, String>,
) -> Result<T, String> {
    loop {
        let tree = game.tree();
        if let Some(found) = test(&tree)? {
            return Ok(found);
        }
        if game.now() >= end {
            return Err(format!("timed out waiting for {wanted}\n{}", on_screen(&tree)));
        }
        game.sleep(200);
    }
}

/// The one control that matches, if there is one.
fn only<'t>(tree: &'t Tree, query: &Query) -> Result<Option<&'t Control>, String> {
    let matched: Vec<&Control> = tree.controls.iter().filter(|c| query.matches(c)).collect();
    // waiting does not make two controls into one
    if matched.len() > 1 {
        let each: Vec<String> = matched.iter().map(|c| line(c)).collect();
        return Err(format!("{} matches {} controls\n{}", query.told(), matched.len(), each.join("\n")));
    }
    Ok(matched.first().copied())
}

/// Turns the wheel over the control's list until it is in view.
fn scroll<G: Game>(game: &mut G, end: u64, query: &Query) -> Result<Control, String> {
    let mut taken = false;
    loop {
        // a screen on its way in has its controls in the corner
        let control = wait(game, end, &format!("a usable {}", query.told()), |tree| {
            let found = only(tree, query)?.filter(|c| c.enabled && (c.scroll.is_some() || (c.x, c.y) != (0, 0)));
            Ok(found.cloned())
        })?;
        let Some(scroll) = control.scroll else { return wait_control(game, end, query) };
        if game.now() >= end {
            return Err(format!("timed out scrolling to {}", query.told()));
        }
        if let Some(bar) = scroll.bar.filter(|_| !taken) {
            steer(game, bar)?;
            tap(game, Key::Button(0), 100)?;
            taken = true;
            continue;
        }
        steer(game, scroll.at)?;
        if !game.wheel(scroll.up) {
            return Err("the input was not taken: the window has no focus".into());
        }
        game.sleep(150);
    }
}

/// Exactly one usable control, seen twice in the same place: one on a screen
/// that is still sliding in is not usable yet.
fn wait_control<G: Game>(game: &mut G, end: u64, query: &Query) -> Result<Control, String> {
    let mut place = None;
    wait(game, end, &format!("a usable {}", query.told()), |tree| {
        // a screen on its way in has its controls in the corner, as do those
        // scrolled out of view
        let Some(control) = only(tree, query)?.filter(|c| c.enabled && (c.x, c.y) != (0, 0)) else {
            place = None;
            return Ok(None);
        };
        let here = Some((control.screen, control.x, control.y));
        if place == here {
            return Ok(Some(control.clone()));
        }
        place = here;
        Ok(None)
    })
}

/// How far from the wanted place will do.
const NEAR: i32 = 4;

fn place(at: (u32, u32)) -> [i32; 2] {
    [at.0 as i32, at.1 as i32]
}

/// How long the cursor has to stay put to have stopped.
const STILL: u64 = 150;

/// Where the cursor is once it has stopped. In a mission it moves some frames
/// after the mouse did, so this also gives it time to leave `from`.
fn stopped<G: Game>(game: &mut G, from: [i32; 2]) -> [i32; 2] {
    let started = game.now();
    let (mut at, mut since) = (from, started);
    loop {
        game.sleep(25);
        let (now, time) = (place(game.cursor()), game.now());
        if now != at {
            (at, since) = (now, time);
        }
        // at an edge it does not leave at all
        let still = time - since >= STILL && (at != from || time - started >= 500);
        if still || time - started >= 2000 {
            return at;
        }
    }
}

/// A movement does not move the cursor by as much, so this looks where it got
/// to and moves again.
fn steer<G: Game>(game: &mut G, to: (u32, u32)) -> Result<(), String> {
    let to = [to.0 as i32, to.1 as i32];
    let mut gain = [1.0f32; 2];
    for _ in 0..25 {
        let at = place(game.cursor());
        let left = [to[0] - at[0], to[1] - at[1]];
        if left.iter().all(|d| d.abs() <= NEAR) {
            return Ok(());
        }
        let by = [0, 1].map(|axis| (left[axis] as f32 / gain[axis]).round() as i32);
        // spread over some milliseconds, as a hand would
        for step in 1..=5 {
            let part = |total: i32| total * step / 5 - total * (step - 1) / 5;
            game.move_mouse(part(by[0]), part(by[1]));
            game.sleep(10);
        }
        let now = stopped(game, at);
        for axis in 0..2 {
            if by[axis].abs() >= 20 && now[axis] != at[axis] {
                gain[axis] = ((now[axis] - at[axis]) as f32 / by[axis] as f32).clamp(0.2, 5.0);
            }
        }
    }
    let at = game.cursor();
    Err(format!("the cursor would not go to {},{}; it is at {},{}", to[0], to[1], at.0, at.1))
}

fn tap<G: Game>(game: &mut G, key: Key, ms: u64) -> Result<(), String> {
    if !game.key(key, true) {
        return Err("the input was not taken: the window has no focus".into());
    }
    game.sleep(ms);
    game.key(key, false);
    // so that a following press of the same key is a new one
    game.sleep(50);
    Ok(())
}

/// Does a job within `timeout` milliseconds, and gives the control it found.
pub fn run<G: Game>(game: &mut G, goal: &Goal, timeout: u64) -> Result<Option<Control>, String> {
    let end = game.now() + timeout;
    let state = |game: &mut G, wanted: &str, holds: &dyn Fn(&Tree) -> bool| {
        wait(game, end, wanted, |tree| Ok(holds(tree).then_some(()))).map(|()| None)
    };
    let open = |tree: &Tree, name: &str| tree.screens.iter().any(|s| s.eq_ignore_ascii_case(name));
    match goal {
        Goal::Control(query) => wait_control(game, end, query).map(Some),
        Goal::Click(query) => {
            let control = wait_control(game, end, query)?;
            // a little way in from the top left corner. A list row takes the
            // mouse some pixels below where it says it starts, so its middle
            let down = if control.kind == "item" { 13 } else { 7 };
            steer(game, (control.x + 12, control.y + down))?;
            tap(game, Key::Button(0), 100)?;
            Ok(Some(control))
        }
        Goal::ScrollTo(query) => scroll(game, end, query).map(Some),
        Goal::Screen(name) => state(game, &format!("the screen {name}"), &|t| open(t, name)),
        Goal::NoScreen(name) => state(game, &format!("the screen {name} to close"), &|t| !open(t, name)),
        Goal::Mission => state(game, "a co-op mission", &|t| t.coop_frame > 0),
        Goal::NoMission => state(game, "the co-op mission to end", &|t| t.coop_frame == 0),
        Goal::Tap(key, ms) => tap(game, *key, *ms).map(|()| None),
        Goal::Screenshot(path) => game.screenshot(path).map(|()| None),
    }
}

/// The running game, with input from one source.
struct Live {
    source: usize,
    started: Instant,
}

impl Game for Live {
    fn tree(&mut self) -> Tree {
        screen::find_mouse();
        screen::read()
    }

    fn cursor(&mut self) -> (u32, u32) {
        screen::cursor()
    }

    fn move_mouse(&mut self, x: i32, y: i32) {
        input::move_mouse(x, y);
    }

    fn key(&mut self, key: Key, down: bool) -> bool {
        // a release is never refused
        if down && !input::takes(self.source) {
            return false;
        }
        input::set(self.source, key, down);
        true
    }

    fn wheel(&mut self, up: bool) -> bool {
        if !input::takes(self.source) {
            return false;
        }
        input::turn_wheel(up);
        true
    }

    fn screenshot(&mut self, path: &str) -> Result<(), String> {
        draw::screenshot(path.into())
    }

    fn now(&mut self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn sleep(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

pub type Outcome = Result<Option<Control>, String>;
type Done = Box<dyn FnOnce(Outcome) + Send>;

struct Job {
    source: usize,
    goal: Goal,
    timeout: u64,
    done: Done,
}

/// Queues a job. `done` runs on the worker's thread.
pub fn submit(source: usize, goal: Goal, timeout: u64, done: impl FnOnce(Outcome) + Send + 'static) {
    static QUEUE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (send, jobs) = channel::<Job>();
        std::thread::spawn(move || {
            for job in jobs {
                let mut game = Live { source: job.source, started: Instant::now() };
                (job.done)(run(&mut game, &job.goal, job.timeout));
            }
        });
        Mutex::new(send)
    });
    let _ = lock(queue).send(Job { source, goal, timeout, done: Box::new(done) });
}

static FINISHED: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

extern "system" fn deliver() {
    let finished = std::mem::take(&mut *lock(&FINISHED));
    for tell in finished {
        tell();
    }
}

/// Queues a job and has `done` run on the render thread.
pub fn submit_for_frame(source: usize, goal: Goal, timeout: u64, done: impl FnOnce(Outcome) + Send + 'static) {
    static DELIVERING: OnceLock<bool> = OnceLock::new();
    DELIVERING.get_or_init(|| draw::on_frame(deliver));
    submit(source, goal, timeout, move |outcome| lock(&FINISHED).push(Box::new(move || done(outcome))));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with a menu that appears after a while and a cursor that goes only
    /// half as far as it is moved.
    #[derive(Default)]
    struct Fake {
        now: u64,
        appears: u64,
        controls: Vec<Control>,
        cursor: (i32, i32),
        clicked: Vec<(i32, i32)>,
        unfocused: bool,
        wheeled: Vec<bool>,
        /// How long after the mouse the cursor moves.
        lag: u64,
        moving: Vec<(u64, i32, i32)>,
    }

    impl Game for Fake {
        fn tree(&mut self) -> Tree {
            let controls = if self.now >= self.appears { self.controls.clone() } else { Vec::new() };
            Tree { screens: vec!["P_MenuSolo"], controls, coop_frame: 0 }
        }

        fn cursor(&mut self) -> (u32, u32) {
            let now = self.now;
            for &(_, x, y) in self.moving.iter().filter(|m| m.0 <= now) {
                self.cursor = (self.cursor.0 + x, self.cursor.1 + y);
            }
            self.moving.retain(|m| m.0 > now);
            (self.cursor.0 as u32, self.cursor.1 as u32)
        }

        fn move_mouse(&mut self, x: i32, y: i32) {
            self.moving.push((self.now + self.lag, x / 2, y / 2));
        }

        fn key(&mut self, _: Key, down: bool) -> bool {
            if down && !self.unfocused {
                self.clicked.push(self.cursor);
            }
            !self.unfocused
        }

        fn wheel(&mut self, up: bool) -> bool {
            // each notch brings it a step nearer
            for c in &mut self.controls {
                if c.scroll.is_some() {
                    self.wheeled.push(up);
                    if self.wheeled.len() == 3 {
                        (c.x, c.y, c.scroll) = (60, 300, None);
                    }
                }
            }
            true
        }

        fn screenshot(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }

        fn now(&mut self) -> u64 {
            self.now
        }

        fn sleep(&mut self, ms: u64) {
            self.now += ms;
        }
    }

    fn button(text: &str) -> Control {
        Control { screen: "P_MenuSolo", kind: "button", text: text.into(), enabled: true, x: 60, y: 240, ..Control::default() }
    }

    fn text(text: &str) -> Query {
        Query { text: Some(text.into()), ..Query::default() }
    }

    #[test]
    fn waits_for_a_control_and_clicks_where_it_is() {
        let mut game = Fake { appears: 3000, controls: vec![button("PLAY")], ..Fake::default() };
        let found = run(&mut game, &Goal::Click(text("play")), 10_000).unwrap().unwrap();
        assert_eq!(found.text, "PLAY");
        let [(x, y)] = game.clicked[..] else { panic!("{:?}", game.clicked) };
        assert!((x - 72).abs() <= NEAR && (y - 247).abs() <= NEAR, "{x},{y}");
        assert!(game.now >= 3000);
    }

    #[test]
    fn clicks_when_the_cursor_moves_late() {
        let mut game = Fake { lag: 130, controls: vec![button("MAP")], ..Fake::default() };
        run(&mut game, &Goal::Click(text("MAP")), 10_000).unwrap();
        let [(x, y)] = game.clicked[..] else { panic!("{:?}", game.clicked) };
        assert!((x - 72).abs() <= NEAR && (y - 247).abs() <= NEAR, "{x},{y}");
    }

    #[test]
    fn a_list_row_is_clicked_in_its_middle() {
        let mut game = Fake { controls: vec![Control { kind: "item", ..button("MAP") }], ..Fake::default() };
        run(&mut game, &Goal::Click(text("MAP")), 10_000).unwrap();
        let [(_, y)] = game.clicked[..] else { panic!("{:?}", game.clicked) };
        assert!((y - 253).abs() <= NEAR, "{y}");
    }

    #[test]
    fn scrolls_until_the_control_is_in_view() {
        let below = Control { x: 0, y: 0, scroll: Some(screen::Scroll { at: (300, 330), up: false, bar: Some((579, 199)) }), ..button("PLAY") };
        let mut game = Fake { controls: vec![below.clone()], ..Fake::default() };
        let found = run(&mut game, &Goal::ScrollTo(text("PLAY")), 10_000).unwrap().unwrap();
        assert_eq!((found.x, found.y, game.wheeled.as_slice()), (60, 300, &[false; 3][..]));
        // only the scrollbar, before the wheel
        let [(x, y)] = game.clicked[..] else { panic!("{:?}", game.clicked) };
        assert!((x - 579).abs() <= NEAR && (y - 199).abs() <= NEAR, "{x},{y}");

        let mut game = Fake { controls: vec![below], ..Fake::default() };
        let failed = run(&mut game, &Goal::Click(text("PLAY")), 1000).unwrap_err();
        assert!(failed.contains("out of view"), "{failed}");
    }

    #[test]
    fn two_matches_are_named_and_nothing_is_pressed() {
        let mut game = Fake { controls: vec![button("PLAY"), button("Play")], ..Fake::default() };
        let failed = run(&mut game, &Goal::Click(text("play")), 10_000).unwrap_err();
        assert!(failed.contains("matches 2") && failed.contains("'Play'"), "{failed}");
        assert!(game.clicked.is_empty());
    }

    #[test]
    fn a_timeout_says_what_was_on_screen() {
        let mut off = button("PLAY");
        off.enabled = false;
        let mut game = Fake { controls: vec![off], ..Fake::default() };
        let failed = run(&mut game, &Goal::Click(text("PLAY")), 1000).unwrap_err();
        assert!(failed.contains("usable control 'PLAY'") && failed.contains("disabled"), "{failed}");
    }

    #[test]
    fn screens_and_missions_are_waited_for() {
        let mut game = Fake::default();
        assert_eq!(run(&mut game, &Goal::Screen("p_menusolo".into()), 1000).map(|c| c.is_none()), Ok(true));
        assert!(run(&mut game, &Goal::NoScreen("P_MenuSolo".into()), 1000).is_err());
        assert!(run(&mut game, &Goal::Mission, 1000).is_err());
        assert!(run(&mut game, &Goal::NoMission, 1000).is_ok());
    }

    #[test]
    fn a_click_that_is_not_taken_fails() {
        let mut game = Fake { controls: vec![button("PLAY")], unfocused: true, ..Fake::default() };
        assert!(run(&mut game, &Goal::Click(text("PLAY")), 1000).unwrap_err().contains("focus"));
    }
}
