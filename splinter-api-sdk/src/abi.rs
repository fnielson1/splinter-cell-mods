//! The binary interface of SplinterAPI. A mod and SplinterAPI may be built at
//! different times, so only C types and C calls cross between them, and the
//! table only ever grows at its end within a major version.

/// A change that breaks existing mods.
pub const MAJOR: u32 = 1;
/// Something added at the end of the table.
pub const MINOR: u32 = 17;

/// Whether an installed version serves a mod built for the wanted one.
pub fn compatible(installed: (u32, u32), wanted: (u32, u32)) -> bool {
    installed.0 == wanted.0 && installed.1 >= wanted.1
}

/// An IPv4 address and port.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Endpoint {
    pub ip: [u8; 4],
    pub port: u16,
}

/// What a mod wants done with a packet the game is sending. Leaving `flags` zero
/// lets it go as it is.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SendDecision {
    /// Send it here instead, with `REPLACE`.
    pub replace: Endpoint,
    /// Also send a copy here, with `COPY`.
    pub copy: Endpoint,
    pub flags: u32,
}

pub const REPLACE: u32 = 1;
pub const COPY: u32 = 2;

/// Which of the game's network calls a callback comes from.
pub const VIA_SENDTO: u32 = 0;
pub const VIA_WSASENDTO: u32 = 1;
pub const VIA_CONNECT: u32 = 2;
pub const VIA_WSACONNECT: u32 = 3;
pub const VIA_RECVFROM: u32 = 0;
pub const VIA_WSARECVFROM: u32 = 1;
pub const VIA_OVERLAPPED: u32 = 2;

/// Mouse axes.
pub const AXIS_X: u32 = 0;
pub const AXIS_Y: u32 = 1;

/// Runs on the render thread once per frame, before panels are drawn.
pub type FrameFn = extern "system" fn();
/// The game created a Direct3D 9 device, given as its `IDirect3DDevice9`. Runs on
/// the thread that created it, before the game has drawn or loaded anything with
/// it. It happens more than once in a run. Added in 1.11.
pub type DeviceFn = extern "system" fn(device: *mut std::ffi::c_void);
/// Takes a mouse movement in the menus and returns the one the cursor gets.
pub type MouseFn = extern "system" fn(axis: u32, delta: f32) -> f32;
/// A map was opened. `name` is its file name in lower case, not terminated.
/// The first level of a texture the game has loaded, as it lies in memory.
#[repr(C)]
pub struct TextureInfo {
    pub width: u32,
    pub height: u32,
    /// A D3DFORMAT.
    pub format: u32,
    /// Bytes from one row to the next. A compressed format has a row of blocks
    /// for every four lines.
    pub pitch: u32,
    pub rows: u32,
    /// `pitch * rows` bytes, valid only during the call.
    pub data: *const u8,
    /// How many sizes the game has the texture in, this one included: 1 when it
    /// has no smaller ones. Added in 1.15.
    pub levels: u32,
}

/// Told of each texture, then once with null when there are no more for now.
pub type TextureFn = unsafe extern "system" fn(texture: *const TextureInfo);

pub type MapFn = unsafe extern "system" fn(name: *const u16, len: usize, mission: u8);
/// `to` is null when the call has no IPv4 destination. Only `redirectable` ones
/// can be replaced or copied.
pub type SendFn =
    unsafe extern "system" fn(via: u32, to: *const Endpoint, redirectable: u8, decision: *mut SendDecision);
/// May change the sender the game is told about.
pub type ReceiveFn = unsafe extern "system" fn(via: u32, from: *mut Endpoint);
/// May change the address and port a UDP socket of the game's is bound to. The
/// game is still told what it asked for.
pub type BindFn = unsafe extern "system" fn(local: *mut Endpoint);
/// Whether the game is to know of this PC's IPv4 address at `ip`, four bytes.
/// Not 0 to keep it.
pub type AddressFn = unsafe extern "system" fn(ip: *const u8) -> u8;
/// `to` is null when the call has no IPv4 destination.
pub type ConnectFn = unsafe extern "system" fn(via: u32, to: *const Endpoint);
/// Whether the security cameras, turrets and laser beams are to ignore this actor,
/// when not 0.
/// Runs on the game's thread.
pub type SightFn = extern "system" fn(actor: *const std::ffi::c_void) -> u8;
/// The value of a shared setting for the next frame of a co-op game, on when not
/// 0. `frame` counts them. Both copies get the same calls at the same points of the
/// simulation, on the game's thread, so what is done here keeps them in step.
pub type SharedFn = extern "system" fn(on: u8, frame: u32);
/// A slider runs from 0 to 200.
pub type SliderGetFn = extern "system" fn() -> f32;
pub type SliderSetFn = extern "system" fn(value: f32);
/// A checkbox is ticked when not 0.
pub type CheckboxGetFn = extern "system" fn() -> u8;
pub type CheckboxSetFn = extern "system" fn(checked: u8);
/// A button was pressed.
pub type ButtonFn = extern "system" fn();

/// UTF-16, not terminated. A null `ptr` is no text.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Text {
    pub ptr: *const u16,
    pub len: usize,
}

/// Which control is meant; a field without text matches anything.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Query {
    pub text: Text,
    pub name: Text,
    /// "button", "label", "item", "checkbox" or "slider".
    pub kind: Text,
    pub screen: Text,
    pub value: Text,
}

/// A control on a menu screen. Its texts are only valid during the call that
/// gives it. SplinterAPI older than a field's version does not have the field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Control {
    pub screen: Text,
    pub kind: Text,
    pub text: Text,
    /// What a list row or a slider is set to, or "on" or "off" for a checkbox.
    /// Sliders and checkboxes have it from 1.6.
    pub value: Text,
    pub name: Text,
    pub focused: u8,
    pub enabled: u8,
    /// On the menus' 640x480 page.
    pub x: u32,
    pub y: u32,
    // added in 1.6
    /// A slider's lowest and highest value. Both 0 for other controls.
    pub min: i32,
    pub max: i32,
    // added in 1.7
    /// 0 when it is scrolled out of view, and then x and y are 0.
    pub in_view: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GameState {
    /// The back buffer's size.
    pub width: u32,
    pub height: u32,
    /// The menu cursor, on the 640x480 page.
    pub cursor_x: u32,
    pub cursor_y: u32,
    /// The co-op frame of a running mission, or 0.
    pub coop_frame: u32,
    /// How many mouse movements sent through SplinterAPI the game has read.
    pub movements_read: u32,
}

/// What kind of thing an `Actor` is.
pub const ACTOR_PLAYER: u32 = 0;
/// Every character the game controls: soldiers, civilians and drones.
pub const ACTOR_GUARD: u32 = 1;
pub const ACTOR_CAMERA: u32 = 2;
pub const ACTOR_TURRET: u32 = 3;
/// Another thing that watches.
pub const ACTOR_SENSOR: u32 = 4;

/// Dead, unconscious, stunned or asleep.
pub const ACTOR_DOWN: u32 = 1;
pub const ACTOR_DEAD: u32 = 2;
pub const ACTOR_CROUCHED: u32 = 4;
pub const ACTOR_INVISIBLE: u32 = 8;
/// A guard whose squad is attacking, or a device with a target.
pub const ACTOR_ALERTED: u32 = 16;
/// The player at this copy of the game.
pub const ACTOR_LOCAL: u32 = 32;
/// A device that is switched off.
pub const ACTOR_OFF: u32 = 64;
/// A guard whose squad is searching.
pub const ACTOR_SEARCHING: u32 = 128;

/// A player, guard, camera or turret, for `read_world`. Its texts are only valid
/// during the call that gives it. Added in 1.8.
///
/// Places are in the game's units (about a centimetre), with z up. Angles are in
/// degrees, as pitch (up is positive), yaw and roll; yaw 0 faces along x and 90
/// along y.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Actor {
    pub name: Text,
    pub class: Text,
    /// Made from the name, so the same for both players of a co-op game.
    pub id: u32,
    pub kind: u32,
    pub flags: u32,
    pub health: i32,
    pub position: [f32; 3],
    /// Which way the body or the device faces.
    pub rotation: [f32; 3],
    /// Where it sees from: a player's camera, a guard's eyes, a device's lens.
    pub eye: [f32; 3],
    /// Which way it looks.
    pub look: [f32; 3],
    /// How wide it sees, from side to side. 0 when unknown.
    pub view_angle: f32,
    /// How high it sees, or 0 for the same as `view_angle`.
    pub view_angle_vertical: f32,
    /// How far it sees, or 0 for no limit.
    pub view_distance: f32,
    /// The `id` of whom it is after, or 0.
    pub target: u32,
    /// The size of the upright cylinder it takes up: its radius and half height.
    pub radius: f32,
    pub height: f32,
}

/// Nearer than it sees.
pub const SIGHT_IN_RANGE: u32 = 1;
/// Within its view angles.
pub const SIGHT_IN_VIEW: u32 = 2;
/// Nothing is in the way.
pub const SIGHT_CLEAR: u32 = 4;
/// The viewer is neither down nor switched off.
pub const SIGHT_AWAKE: u32 = 8;
/// What is in the way could not be asked of this version of the game.
pub const SIGHT_UNCHECKED: u32 = 16;
/// The other is in too little light for the viewer to notice. Added in 1.9.
pub const SIGHT_DARK: u32 = 32;
/// Only smoke is in the way, so `SIGHT_CLEAR` is not set. Added in 1.10.
pub const SIGHT_SMOKE: u32 = 64;

/// The levels of light the game rates by, as `light_at` and `actor_light` give
/// it. Under `LIGHT_BARELY` it counts as invisible. Added in 1.9.
pub const LIGHT_BARELY: f32 = 10.0;
pub const LIGHT_PARTIALLY: f32 = 45.0;
pub const LIGHT_MOSTLY: f32 = 80.0;
pub const LIGHT_FULLY: f32 = 120.0;

/// How one actor sees another. Added in 1.8.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sight {
    /// From the viewer's eye.
    pub distance: f32,
    /// Degrees between where the viewer looks and where the other is.
    pub angle: f32,
    pub flags: u32,
}

/// Which part of a viewer's view `view_area` is to give. Added in 1.9.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AreaQuery {
    /// The area is the flat one at this z, such as a player's `position[2]`.
    pub height: f32,
    /// Degrees from one bearing to the next, or 0 for 3.
    pub degrees: f32,
    /// How far apart the places asked about along a bearing are, or 0 for 50.
    pub step: f32,
    /// How far out to ask, or 0 for as far as the viewer sees, and 3000 for one
    /// with no limit.
    pub range: f32,
    /// What darkness does. 0 as the game has it for this viewer: a guard without
    /// night or thermal vision misses what is dark unless it is close in front,
    /// and players, cameras and turrets are not limited. Above 0, only places at
    /// least this light, such as `LIGHT_BARELY`. Below 0, light is left out.
    pub light: f32,
}

/// A stretch the viewer sees along one bearing: from `from` to `to` away from
/// its eye, measured flat, towards `yaw` degrees. A bearing with something in
/// the way can have several. Added in 1.9.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AreaSpan {
    pub yaw: f32,
    pub from: f32,
    pub to: f32,
}

/// Gets one stretch of a view area.
pub type SpanFn = unsafe extern "system" fn(context: *mut std::ffi::c_void, span: *const AreaSpan);

/// Gets one actor.
pub type ActorFn = unsafe extern "system" fn(context: *mut std::ffi::c_void, actor: *const Actor);

/// What an `Object` is. Added in 1.13.
pub const OBJECT_GUARD: u32 = 1;
/// It can be moved: a guard can, a static object cannot.
pub const OBJECT_MOVABLE: u32 = 2;

/// A guard or static object, for `read_objects`. Its texts are only valid during
/// the call that gives it. Added in 1.13.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Object {
    /// The map's name for it, the same each time and for both co-op players.
    pub name: Text,
    pub class: Text,
    pub position: [f32; 3],
    pub radius: f32,
    pub height: f32,
    pub flags: u32,
}

/// Gets one object.
pub type ObjectFn = unsafe extern "system" fn(context: *mut std::ffi::c_void, object: *const Object);

/// A fingerprint of the level changes a mod has for the map in play, for
/// `on_level`, or 0 when it has none. Added in 1.13.
pub type LevelWantFn = extern "system" fn() -> u32;
/// A mission's level is ready: make the changes when `apply` is not 0. It is 0 in
/// co-op when the players' changes differ. Added in 1.13.
pub type LevelFn = extern "system" fn(apply: u8);

/// Where a camera is and how it looks. Added in 1.13.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub position: [f32; 3],
    /// Pitch (up is positive), yaw and roll in degrees.
    pub rotation: [f32; 3],
    /// Degrees seen from side to side, on a 4:3 screen.
    pub fov: f32,
}

/// What to wait for or do, for `automate`.
pub const CLICK: u32 = 0;
pub const WAIT_CONTROL: u32 = 1;
/// The screen named by the query's `screen`.
pub const WAIT_SCREEN: u32 = 2;
pub const WAIT_NO_SCREEN: u32 = 3;
pub const WAIT_MISSION: u32 = 4;
pub const WAIT_NO_MISSION: u32 = 5;
/// Saves a screenshot to the path in the query's `value`.
pub const SCREENSHOT: u32 = 6;
/// Scrolls until the control is in view. Added in 1.7.
pub const SCROLL_TO: u32 = 7;

/// A differences to force on a co-op game, for `coop_desync`.
pub const DESYNC_STOP: u32 = 0;
pub const DESYNC_TOTAL: u32 = 1;
pub const DESYNC_GUARD: u32 = 2;
pub const DESYNC_KEEP: u32 = 3;

/// Gets an open screen's name, then each control.
pub type ScreenFn = unsafe extern "system" fn(context: *mut std::ffi::c_void, name: *const Text);
pub type ControlFn = unsafe extern "system" fn(context: *mut std::ffi::c_void, control: *const Control);
/// The outcome of `automate`, once, on the render thread. `message` says why it
/// failed; `control` is the one found, or null.
pub type DoneFn = unsafe extern "system" fn(
    context: *mut std::ffi::c_void,
    ok: u8,
    message: *const Text,
    control: *const Control,
);

/// The table `SplinterAPI_Get` returns. Functions that register something return
/// false, or 0 for a handle, when the feature is unavailable in this game.
#[repr(C)]
pub struct Table {
    pub major: u32,
    pub minor: u32,
    pub size: u32,
    pub panel_create: extern "system" fn() -> u32,
    /// Lines are separated by '\n'. No text hides the panel.
    pub panel_set: unsafe extern "system" fn(panel: u32, text: *const u16, len: usize),
    pub on_frame: extern "system" fn(callback: FrameFn) -> bool,
    pub capture_create: extern "system" fn() -> u32,
    pub capture_set: extern "system" fn(capture: u32, held: u8),
    pub on_network:
        extern "system" fn(send: Option<SendFn>, receive: Option<ReceiveFn>, connect: Option<ConnectFn>) -> bool,
    pub on_map: extern "system" fn(callback: MapFn) -> bool,
    pub on_mouse: extern "system" fn(callback: MouseFn) -> bool,
    pub add_slider:
        unsafe extern "system" fn(label: *const u16, len: usize, get: SliderGetFn, set: SliderSetFn) -> bool,
    // added in 1.1
    pub add_checkbox:
        unsafe extern "system" fn(label: *const u16, len: usize, get: CheckboxGetFn, set: CheckboxSetFn) -> bool,
    pub add_button: unsafe extern "system" fn(label: *const u16, len: usize, press: ButtonFn) -> bool,
    // added in 1.2
    /// A handle for sending input, or 0.
    pub input_create: extern "system" fn() -> u32,
    pub input_key: extern "system" fn(input: u32, scan_code: u32, down: u8) -> bool,
    pub input_button: extern "system" fn(input: u32, button: u32, down: u8) -> bool,
    pub input_move: extern "system" fn(input: u32, x: i32, y: i32) -> bool,
    pub input_release: extern "system" fn(input: u32),
    // added in 1.3
    pub on_sight: extern "system" fn(callback: SightFn) -> bool,
    // added in 1.4
    pub add_shared_flag: extern "system" fn(want: CheckboxGetFn, apply: SharedFn) -> bool,
    pub in_coop: extern "system" fn() -> u8,
    // added in 1.5
    pub read_menu:
        unsafe extern "system" fn(screen: ScreenFn, control: ControlFn, context: *mut std::ffi::c_void),
    pub game_state: unsafe extern "system" fn(state: *mut GameState),
    /// Returns false, never calling `done`, when the job cannot be started.
    pub automate: unsafe extern "system" fn(
        input: u32,
        goal: u32,
        query: *const Query,
        timeout_ms: u32,
        done: DoneFn,
        context: *mut std::ffi::c_void,
    ) -> bool,
    /// Presses a key or button and releases it `ms` later. Jobs run in order.
    pub input_tap: extern "system" fn(input: u32, code: u32, button: u8, ms: u32) -> bool,
    pub input_unfocused: extern "system" fn(input: u32, on: u8) -> bool,
    pub coop_desync: extern "system" fn(kind: u32) -> bool,
    // added in 1.8
    /// Only on the game's thread, as `on_frame` callbacks are.
    pub read_world: unsafe extern "system" fn(actor: ActorFn, context: *mut std::ffi::c_void),
    /// False when either is not there. Only on the game's thread.
    pub sight: unsafe extern "system" fn(viewer: u32, target: u32, sight: *mut Sight) -> bool,
    // added in 1.9
    /// False when the viewer is not there. Only on the game's thread.
    pub view_area: unsafe extern "system" fn(
        viewer: u32,
        query: *const AreaQuery,
        span: SpanFn,
        context: *mut std::ffi::c_void,
    ) -> bool,
    /// The light at a point, from 0 up. False when it cannot be asked. Only on
    /// the game's thread.
    pub light_at: unsafe extern "system" fn(point: *const [f32; 3], light: *mut f32) -> bool,
    /// The light on a player or guard. False when it is not there or is neither.
    /// Only on the game's thread.
    pub actor_light: unsafe extern "system" fn(actor: u32, light: *mut f32) -> bool,
    // added in 1.11
    /// Register when the mod loads: devices created earlier are not told of. False
    /// in Versus, which uses Direct3D 8.
    pub on_device: extern "system" fn(callback: DeviceFn) -> bool,
    // added in 1.12
    pub on_texture: extern "system" fn(callback: TextureFn) -> bool,
    /// Moves a player or guard. False when it is not there, is neither or would
    /// not move. Only on the game's thread.
    ///
    /// In co-op they are moved in both copies, a few frames later, so true says
    /// only that the move was taken. False when the partner's copy cannot do it
    /// or resyncing is off.
    pub teleport: unsafe extern "system" fn(actor: u32, place: *const [f32; 3]) -> bool,
    // added in 1.13
    /// Only on the game's thread.
    pub read_objects: unsafe extern "system" fn(object: ObjectFn, context: *mut std::ffi::c_void),
    /// Gives the guard or static object a line between the two points hits
    /// first. False when it hits none. Only on the game's thread.
    pub aim: unsafe extern "system" fn(
        from: *const [f32; 3],
        to: *const [f32; 3],
        object: ObjectFn,
        context: *mut std::ffi::c_void,
    ) -> bool,
    /// Moves a guard. False when it is not there, is not a guard, would not move
    /// or a co-op game may not be changed now. Only on the game's thread.
    pub move_object: unsafe extern "system" fn(name: *const u16, len: usize, place: *const [f32; 3]) -> bool,
    /// Removes a guard, with what they carry, or a static object. False as above.
    pub remove_object: unsafe extern "system" fn(name: *const u16, len: usize) -> bool,
    pub on_level: extern "system" fn(want: LevelWantFn, ready: LevelFn) -> bool,
    /// Only on the game's thread. False until the camera is known.
    pub camera: unsafe extern "system" fn(view: *mut View) -> bool,
    /// Null gives the camera back.
    pub set_camera: unsafe extern "system" fn(view: *const View) -> bool,
    /// Only on the game's thread.
    pub pause: extern "system" fn(on: u8) -> bool,
    pub capture_mouse: extern "system" fn(on: u8) -> bool,
    pub mouse_moved: unsafe extern "system" fn(x: *mut i32, y: *mut i32),
    /// Draws these rectangles (left, top, right, bottom in pixels) over the
    /// game until the next call. No rectangles takes them away.
    pub marks: unsafe extern "system" fn(rects: *const [i32; 4], count: usize),
    // added in 1.14
    /// Has a co-op mission load the map `to` where the menu chose `from`, when
    /// both players' mods say the same. An empty `to` takes it back.
    pub coop_map: unsafe extern "system" fn(from: *const u16, from_len: usize, to: *const u16, to_len: usize) -> bool,
    // added in 1.16
    /// Adds the mission on this map to the co-op menu's MISSION list, after the
    /// game's own, or with `on` false takes it out.
    pub coop_mission: unsafe extern "system" fn(map: *const u16, len: usize, on: bool) -> bool,
    // added in 1.17
    /// Has `callback` see every address the game binds a UDP socket to.
    pub on_bind: unsafe extern "system" fn(callback: BindFn) -> bool,
    /// Has `callback` say which of this PC's addresses the game is told about.
    pub on_address: unsafe extern "system" fn(callback: AddressFn) -> bool,
}

/// The one function SplinterAPI exports. Returns null for a version it cannot
/// serve. The installed version is written either way.
pub type GetFn =
    unsafe extern "system" fn(major: u32, minor: u32, installed_major: *mut u32, installed_minor: *mut u32) -> *const Table;

#[cfg(test)]
mod tests {
    use super::compatible;

    #[test]
    fn serves_the_same_major_and_an_equal_or_newer_minor() {
        assert!(compatible((1, 0), (1, 0)));
        assert!(compatible((1, 3), (1, 1)));
        assert!(!compatible((1, 0), (1, 1)), "older than the mod needs");
        assert!(!compatible((2, 0), (1, 0)));
        assert!(!compatible((1, 0), (2, 0)));
    }
}
