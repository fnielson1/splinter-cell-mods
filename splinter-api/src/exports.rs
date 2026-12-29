//! The mod interface's side of `automation` and of reading the level.

use crate::automation::{self, Goal, Outcome, Query};
use crate::input::{self, Key};
use crate::screen::{self, Control};
use crate::world::{actors, objects};
use crate::{draw, resync};
use splinter_api_sdk as sdk;
use std::ffi::c_void;

/// The text a mod passed, or None for none.
unsafe fn read(text: sdk::Text) -> Option<String> {
    (!text.ptr.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(text.ptr, text.len)))
}

/// Calls `with` with texts and a control that last until it returns.
fn lend<R>(control: &Control, with: impl FnOnce(&sdk::Control) -> R) -> R {
    let wide: [Vec<u16>; 5] = [control.screen, control.kind, &control.text, &control.value, &control.name]
        .map(|s| s.encode_utf16().collect());
    let text = |i: usize| sdk::Text { ptr: wide[i].as_ptr(), len: wide[i].len() };
    with(&sdk::Control {
        screen: text(0),
        kind: text(1),
        text: text(2),
        value: text(3),
        name: text(4),
        focused: control.focused as u8,
        enabled: control.enabled as u8,
        x: control.x,
        y: control.y,
        min: control.range.map_or(0, |r| r.0),
        max: control.range.map_or(0, |r| r.1),
        in_view: control.scroll.is_none() as u8,
    })
}

pub unsafe extern "system" fn read_menu(screen: sdk::ScreenFn, control: sdk::ControlFn, context: *mut c_void) {
    let tree = screen::read();
    for name in &tree.screens {
        let wide: Vec<u16> = name.encode_utf16().collect();
        screen(context, &sdk::Text { ptr: wide.as_ptr(), len: wide.len() });
    }
    for found in &tree.controls {
        lend(found, |c| control(context, c));
    }
}

pub unsafe extern "system" fn game_state(state: *mut sdk::GameState) {
    if state.is_null() {
        return;
    }
    let (width, height) = draw::size();
    let (cursor_x, cursor_y) = screen::cursor();
    *state = sdk::GameState {
        width,
        height,
        cursor_x,
        cursor_y,
        coop_frame: crate::coop::frames().0,
        movements_read: input::movements_read(),
    };
}

/// A pointer of a mod's, handed back to it on the render thread.
struct Context(*mut c_void);
// only the mod reads what it points at
unsafe impl Send for Context {}

impl Context {
    fn tell(self, done: sdk::DoneFn, outcome: Outcome) {
        let (ok, message, control) = match outcome {
            Ok(control) => (1, String::new(), control),
            Err(message) => (0, message, None),
        };
        let wide: Vec<u16> = message.encode_utf16().collect();
        let message = sdk::Text { ptr: wide.as_ptr(), len: wide.len() };
        unsafe {
            match control {
                Some(control) => lend(&control, |c| done(self.0, ok, &message, c)),
                None => done(self.0, ok, &message, std::ptr::null()),
            }
        }
    }
}

fn goal(kind: u32, query: Query) -> Option<Goal> {
    let described = query != Query::default();
    match kind {
        sdk::CLICK if described => Some(Goal::Click(query)),
        sdk::SCROLL_TO if described => Some(Goal::ScrollTo(query)),
        sdk::WAIT_CONTROL if described => Some(Goal::Control(query)),
        sdk::WAIT_SCREEN => query.screen.map(Goal::Screen),
        sdk::WAIT_NO_SCREEN => query.screen.map(Goal::NoScreen),
        sdk::WAIT_MISSION => Some(Goal::Mission),
        sdk::WAIT_NO_MISSION => Some(Goal::NoMission),
        sdk::SCREENSHOT => query.value.map(Goal::Screenshot),
        _ => None,
    }
}

pub unsafe extern "system" fn automate(
    handle: u32,
    kind: u32,
    query: *const sdk::Query,
    timeout_ms: u32,
    done: sdk::DoneFn,
    context: *mut c_void,
) -> bool {
    let query = query.as_ref().map_or_else(Query::default, |q| Query {
        text: read(q.text),
        name: read(q.name),
        kind: read(q.kind),
        screen: read(q.screen),
        value: read(q.value),
    });
    let Some(goal) = goal(kind, query) else { return false };
    // only these need input, and it is refused when it comes to use it
    let source = match input::mods_source(handle) {
        Some(source) => source,
        None if kind == sdk::CLICK || kind == sdk::SCROLL_TO => return false,
        None => handle as usize,
    };
    let context = Context(context);
    automation::submit_for_frame(source, goal, timeout_ms as u64, move |outcome| context.tell(done, outcome));
    true
}

pub extern "system" fn input_tap(handle: u32, code: u32, button: u8, ms: u32) -> bool {
    let Ok(code) = u8::try_from(code) else { return false };
    if button != 0 && code >= input::BUTTONS {
        return false;
    }
    let Some(source) = input::mods_source(handle) else { return false };
    let key = if button != 0 { Key::Button(code) } else { Key::Board(code) };
    automation::submit(source, Goal::Tap(key, ms.min(10_000) as u64), 0, |_| {});
    true
}

pub extern "system" fn coop_desync(kind: u32) -> bool {
    let what = match kind {
        sdk::DESYNC_STOP => "stop",
        sdk::DESYNC_TOTAL => "total",
        sdk::DESYNC_GUARD => "guard",
        sdk::DESYNC_KEEP => "keep",
        _ => return false,
    };
    resync::desync(what).is_ok()
}

/// Calls `with` with an actor whose texts last until it returns.
fn lend_actor(a: &actors::Actor, with: impl FnOnce(&sdk::Actor)) {
    let wide: [Vec<u16>; 2] = [&a.name, &a.class].map(|s| s.encode_utf16().collect());
    let text = |i: usize| sdk::Text { ptr: wide[i].as_ptr(), len: wide[i].len() };
    with(&sdk::Actor {
        name: text(0),
        class: text(1),
        id: a.id,
        kind: a.kind,
        flags: a.flags,
        health: a.health,
        position: a.position,
        rotation: a.rotation,
        eye: a.eye,
        look: a.look,
        view_angle: a.view_angle,
        view_angle_vertical: a.view_angle_vertical,
        view_distance: a.view_distance,
        target: a.target,
        radius: a.radius,
        height: a.height,
    })
}

pub unsafe extern "system" fn read_world(actor: sdk::ActorFn, context: *mut c_void) {
    for found in actors::actors() {
        lend_actor(&found, |a| actor(context, a));
    }
}

pub unsafe extern "system" fn sight(viewer: u32, target: u32, sight: *mut sdk::Sight) -> bool {
    let Some(found) = actors::sight(viewer, target).filter(|_| !sight.is_null()) else { return false };
    *sight = found;
    true
}

pub unsafe extern "system" fn view_area(
    viewer: u32,
    query: *const sdk::AreaQuery,
    span: sdk::SpanFn,
    context: *mut c_void,
) -> bool {
    if query.is_null() {
        return false;
    }
    let Some(spans) = actors::view_area(viewer, *query) else { return false };
    for found in &spans {
        span(context, found);
    }
    true
}

pub unsafe extern "system" fn teleport(actor: u32, place: *const [f32; 3]) -> bool {
    !place.is_null() && crate::moves::teleport(actor, *place)
}

pub unsafe extern "system" fn light_at(point: *const [f32; 3], light: *mut f32) -> bool {
    if point.is_null() || light.is_null() {
        return false;
    }
    let Some(found) = actors::light_at(*point) else { return false };
    *light = found;
    true
}

pub unsafe extern "system" fn actor_light(actor: u32, light: *mut f32) -> bool {
    let Some(found) = actors::actor_light(actor).filter(|_| !light.is_null()) else { return false };
    *light = found;
    true
}

/// Calls `with` with an object whose texts last until it returns.
fn lend_object(o: &objects::Object, with: impl FnOnce(&sdk::Object)) {
    let wide: [Vec<u16>; 2] = [&o.name, &o.class].map(|s| s.encode_utf16().collect());
    let text = |i: usize| sdk::Text { ptr: wide[i].as_ptr(), len: wide[i].len() };
    with(&sdk::Object {
        name: text(0),
        class: text(1),
        position: o.position,
        radius: o.radius,
        height: o.height,
        flags: o.flags,
    })
}

pub unsafe extern "system" fn read_objects(object: sdk::ObjectFn, context: *mut c_void) {
    for found in objects::objects() {
        lend_object(&found, |o| object(context, o));
    }
}

pub unsafe extern "system" fn aim(
    from: *const [f32; 3],
    to: *const [f32; 3],
    object: sdk::ObjectFn,
    context: *mut c_void,
) -> bool {
    if from.is_null() || to.is_null() {
        return false;
    }
    let Some(found) = objects::aim(*from, *to) else { return false };
    lend_object(&found, |o| object(context, o));
    true
}

pub unsafe extern "system" fn move_object(name: *const u16, len: usize, place: *const [f32; 3]) -> bool {
    let name = read(sdk::Text { ptr: name, len });
    name.is_some_and(|name| !place.is_null() && objects::move_object(&name, *place))
}

pub unsafe extern "system" fn remove_object(name: *const u16, len: usize) -> bool {
    read(sdk::Text { ptr: name, len }).is_some_and(|name| objects::remove_object(&name))
}
