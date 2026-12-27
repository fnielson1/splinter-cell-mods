//! Seeing and driving the game's menus, from interface 1.5: wait for what the
//! player would see, then click it, with nothing outside the game.
//!
//! ```ignore
//! let input = api.input()?;
//! input.unfocused(true);
//! input.click(&Find::text("COOP"), Duration::from_secs(30), |outcome| { /* next */ });
//! ```

use crate::abi::{self, Text};
use crate::{Input, SplinterApi};
use std::ffi::c_void;
use std::time::Duration;

/// Which control is meant. Text ignores case; what is not given matches anything.
#[derive(Clone, Copy, Default)]
pub struct Find<'a> {
    pub text: Option<&'a str>,
    /// The name the game gives it, such as "B_Join".
    pub name: Option<&'a str>,
    /// "button", "label", "item", "checkbox" or "slider".
    pub kind: Option<&'a str>,
    /// Such as "P_MenuCoop".
    pub screen: Option<&'a str>,
    /// What a list row or slider is set to, or a checkbox's "on" or "off".
    pub value: Option<&'a str>,
}

impl<'a> Find<'a> {
    pub fn text(text: &'a str) -> Self {
        Find { text: Some(text), ..Find::default() }
    }

    pub fn name(name: &'a str) -> Self {
        Find { name: Some(name), ..Find::default() }
    }

    pub fn kind(mut self, kind: &'a str) -> Self {
        self.kind = Some(kind);
        self
    }

    pub fn on(mut self, screen: &'a str) -> Self {
        self.screen = Some(screen);
        self
    }

    pub fn set_to(mut self, value: &'a str) -> Self {
        self.value = Some(value);
        self
    }
}

/// What to wait for.
#[derive(Clone, Copy)]
pub enum Until<'a> {
    Control(Find<'a>),
    Screen(&'a str),
    NoScreen(&'a str),
    /// A co-op mission is running.
    Mission,
    NoMission,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Control {
    pub screen: String,
    pub kind: String,
    pub text: String,
    /// What a list row or a slider is set to, or "on" or "off" for a checkbox.
    /// Sliders and checkboxes have it from 1.6.
    pub value: String,
    /// A slider's lowest and highest value. None for other controls, and before
    /// 1.6.
    pub range: Option<(i32, i32)>,
    pub name: String,
    pub focused: bool,
    pub enabled: bool,
    /// On the menus' 640x480 page.
    pub x: u32,
    pub y: u32,
    /// False when it is scrolled out of view, and then x and y are 0: see
    /// `Input::scroll_to`. Always true before 1.7, which cannot tell.
    pub in_view: bool,
}

/// The open screens, and the controls of the screen on top of each window.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Menu {
    pub screens: Vec<String>,
    pub controls: Vec<Control>,
}

/// The control found, if the job was for one, or why it failed with what was on
/// screen.
pub type Outcome = Result<Option<Control>, String>;

unsafe fn owned(text: *const Text) -> String {
    match text.as_ref() {
        Some(t) if !t.ptr.is_null() => String::from_utf16_lossy(std::slice::from_raw_parts(t.ptr, t.len)),
        _ => String::new(),
    }
}

/// An older SplinterAPI's control ends before the fields added since, `minor`
/// being its version, so they are read one by one, never the whole of it.
unsafe fn control(c: *const abi::Control, minor: u32) -> Control {
    let kind = owned(std::ptr::addr_of!((*c).kind));
    let range = (minor >= 6 && kind == "slider").then(|| ((*c).min, (*c).max));
    Control {
        range,
        in_view: minor < 7 || (*c).in_view != 0,
        kind,
        screen: owned(std::ptr::addr_of!((*c).screen)),
        text: owned(std::ptr::addr_of!((*c).text)),
        value: owned(std::ptr::addr_of!((*c).value)),
        name: owned(std::ptr::addr_of!((*c).name)),
        focused: (*c).focused != 0,
        enabled: (*c).enabled != 0,
        x: (*c).x,
        y: (*c).y,
    }
}

struct Reading {
    menu: Menu,
    minor: u32,
}

unsafe extern "system" fn add_screen(menu: *mut c_void, name: *const Text) {
    (*menu.cast::<Reading>()).menu.screens.push(owned(name));
}

unsafe extern "system" fn add_control(menu: *mut c_void, found: *const abi::Control) {
    let reading = &mut *menu.cast::<Reading>();
    reading.menu.controls.push(control(found, reading.minor));
}

/// What to call with the outcome, and the installed minor version.
type Told = (Box<dyn FnOnce(Outcome) + Send>, u32);

unsafe extern "system" fn done(context: *mut c_void, ok: u8, message: *const Text, found: *const abi::Control) {
    let (told, minor) = *Box::from_raw(context.cast::<Told>());
    told(if ok != 0 { Ok((!found.is_null()).then(|| control(found, minor))) } else { Err(owned(message)) });
}

impl SplinterApi {
    /// What the menus show now. None before 1.5.
    pub fn menu(self) -> Option<Menu> {
        if !self.has(5) {
            return None;
        }
        let mut reading = Reading { menu: Menu::default(), minor: self.minor() };
        unsafe { ((*self.table()).read_menu)(add_screen, add_control, (&mut reading as *mut Reading).cast()) };
        Some(reading.menu)
    }

    /// None before 1.5.
    pub fn game_state(self) -> Option<abi::GameState> {
        if !self.has(5) {
            return None;
        }
        let mut state = abi::GameState::default();
        unsafe { ((*self.table()).game_state)(&mut state) };
        Some(state)
    }

    /// Waits, and tells `then` on the render thread. Returns at once; false when
    /// it cannot be waited for, and then `then` is never called. Jobs run one at
    /// a time, in the order asked. Needs 1.5.
    pub fn wait_for(self, until: Until, timeout: Duration, then: impl FnOnce(Outcome) + Send + 'static) -> bool {
        let (kind, find) = match until {
            Until::Control(find) => (abi::WAIT_CONTROL, find),
            Until::Screen(screen) => (abi::WAIT_SCREEN, Find::default().on(screen)),
            Until::NoScreen(screen) => (abi::WAIT_NO_SCREEN, Find::default().on(screen)),
            Until::Mission => (abi::WAIT_MISSION, Find::default()),
            Until::NoMission => (abi::WAIT_NO_MISSION, Find::default()),
        };
        self.automate(0, kind, find, timeout, then)
    }

    /// Saves the next frame drawn as a BMP file. Direct3D 9 only. Needs 1.5.
    pub fn screenshot(self, path: &str, then: impl FnOnce(Outcome) + Send + 'static) -> bool {
        let find = Find { value: Some(path), ..Find::default() };
        self.automate(0, abi::SCREENSHOT, find, Duration::ZERO, then)
    }

    /// Forces a difference on a running co-op game, to test resyncing with: one
    /// of the `DESYNC_` values. Needs 1.5.
    pub fn coop_desync(self, kind: u32) -> bool {
        self.has(5) && unsafe { ((*self.table()).coop_desync)(kind) }
    }

    fn automate(
        self,
        input: u32,
        kind: u32,
        find: Find,
        timeout: Duration,
        then: impl FnOnce(Outcome) + Send + 'static,
    ) -> bool {
        if !self.has(5) {
            return false;
        }
        let wide: [Option<Vec<u16>>; 5] =
            [find.text, find.name, find.kind, find.screen, find.value].map(|s| s.map(|s| s.encode_utf16().collect()));
        let text = |i: usize| match &wide[i] {
            Some(w) => Text { ptr: w.as_ptr(), len: w.len() },
            None => Text { ptr: std::ptr::null(), len: 0 },
        };
        let query = abi::Query { text: text(0), name: text(1), kind: text(2), screen: text(3), value: text(4) };
        let told: Told = (Box::new(then), self.minor());
        let context = Box::into_raw(Box::new(told));
        let timeout = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        let started = unsafe { ((*self.table()).automate)(input, kind, &query, timeout, done, context.cast()) };
        if !started {
            drop(unsafe { Box::from_raw(context) });
        }
        started
    }
}

impl Input {
    /// Has this input reach the game while its window has no focus, as a test on
    /// a copy behind other windows needs. Needs 1.5.
    pub fn unfocused(&self, on: bool) -> bool {
        let api = self.api();
        api.has(5) && unsafe { ((*api.table()).input_unfocused)(self.id(), on as u8) }
    }

    /// Waits for the control, moves the menu cursor to it and clicks. Returns at
    /// once; `then` hears the outcome on the render thread. Needs 1.5.
    pub fn click(&self, find: &Find, timeout: Duration, then: impl FnOnce(Outcome) + Send + 'static) -> bool {
        self.api().automate(self.id(), abi::CLICK, *find, timeout, then)
    }

    /// Waits for the control, then turns the mouse wheel over its list until it
    /// is in view. `then` hears the control where it now is. Needs 1.7.
    pub fn scroll_to(&self, find: &Find, timeout: Duration, then: impl FnOnce(Outcome) + Send + 'static) -> bool {
        self.api().has(7) && self.api().automate(self.id(), abi::SCROLL_TO, *find, timeout, then)
    }

    /// Presses a key and releases it `ms` later, after the jobs asked before.
    /// Needs 1.5.
    pub fn tap_key(&self, scan_code: u8, ms: u32) -> bool {
        let api = self.api();
        api.has(5) && unsafe { ((*api.table()).input_tap)(self.id(), scan_code as u32, 0, ms) }
    }

    /// As `tap_key`, for a mouse button. Needs 1.5.
    pub fn tap_button(&self, button: u8, ms: u32) -> bool {
        let api = self.api();
        api.has(5) && unsafe { ((*api.table()).input_tap)(self.id(), button as u32, 1, ms) }
    }
}
