//! Finds SplinterAPI from a mod and wraps its table.

use crate::abi::*;
use crate::files::{wide, Files};
use std::path::Path;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

const FILE: &str = "SplinterAPI.asi";

/// Loads SplinterAPI from the mod's own folder. The ASI loader may load it before
/// or after the mod; either way it is the same module.
///
/// `minor` is the oldest interface that serves the mod: the one that added the
/// newest thing it cannot do without, not the one it was built with. Asking for
/// more makes players update SplinterAPI for nothing.
///
/// The error is a message for the mod's log. A mod that gets one must leave the
/// game alone.
///
/// # Safety
/// Must not be called under the loader lock.
pub unsafe fn load(files: &Files, minor: u32) -> Result<SplinterApi, String> {
    load_from(&files.folder().join(FILE), minor)
}

unsafe fn load_from(path: &Path, minor: u32) -> Result<SplinterApi, String> {
    let library = LoadLibraryW(wide(path).as_ptr());
    if library.is_null() {
        return Err(format!("cannot load {FILE}: it must be next to this mod ({})", path.display()));
    }
    let Some(get) = GetProcAddress(library, c"SplinterAPI_Get".as_ptr().cast()) else {
        return Err(format!("{FILE} is not SplinterAPI: it has no SplinterAPI_Get"));
    };
    ask(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetFn>(get), minor)
}

unsafe fn ask(get: GetFn, minor: u32) -> Result<SplinterApi, String> {
    let (mut installed_major, mut installed_minor) = (0, 0);
    let table = get(MAJOR, minor, &mut installed_major, &mut installed_minor);
    if table.is_null() {
        return Err(format!(
            "SplinterAPI is version {installed_major}.{installed_minor}, this mod needs {MAJOR}.{minor}"
        ));
    }
    Ok(SplinterApi(table))
}

#[derive(Clone, Copy)]
pub struct SplinterApi(
    /// Not a reference: an older SplinterAPI's table is shorter than `Table`.
    /// What was added after 1.0 is only read once `minor` says it is there.
    *const Table,
);

// The table is never written and lives as long as the game.
unsafe impl Send for SplinterApi {}
unsafe impl Sync for SplinterApi {}

#[derive(Clone, Copy)]
pub struct Panel {
    api: SplinterApi,
    id: u32,
}

#[derive(Clone, Copy)]
pub struct Capture {
    api: SplinterApi,
    id: u32,
}

/// Sends keyboard and mouse input to the game. It can be used from any thread and
/// never waits. The game holds a key until it is released, so to tap one, release
/// it in a later frame.
///
/// Input is only taken while the game's window has the focus, and what is held is
/// released when it loses it. The calls return false when it was not taken.
///
/// Keys that are held also read as down to `GetAsyncKeyState`, so a mod that
/// watches the player's keys sees these too.
#[derive(Clone, Copy)]
pub struct Input {
    api: SplinterApi,
    id: u32,
}

impl Input {
    pub(crate) fn api(&self) -> SplinterApi {
        self.api
    }

    pub(crate) fn id(&self) -> u32 {
        self.id
    }

    /// `scan_code` is a DirectInput one (`DIK_*`): W is 0x11, E 0x12, Space 0x39,
    /// left Ctrl 0x1D.
    pub fn key(&self, scan_code: u8, down: bool) -> bool {
        unsafe { ((*self.api.0).input_key)(self.id, scan_code as u32, down as u8) }
    }

    /// Buttons are counted from 0: left, right, middle and the two side buttons.
    pub fn button(&self, button: u8, down: bool) -> bool {
        unsafe { ((*self.api.0).input_button)(self.id, button as u32, down as u8) }
    }

    /// Moves the mouse, right and down being positive. Turning and aiming need the
    /// Widescreen Fix's raw mouse input, and how far the view turns depends on the
    /// player's sensitivity and zoom.
    pub fn mouse_move(&self, x: i32, y: i32) -> bool {
        unsafe { ((*self.api.0).input_move)(self.id, x, y) }
    }

    /// Releases every key and button this handle holds.
    pub fn release(&self) {
        unsafe { ((*self.api.0).input_release)(self.id) }
    }
}

impl Panel {
    /// Shows these lines. None hides the panel.
    pub fn set(&self, lines: &[String]) {
        let text: Vec<u16> = lines.join("\n").encode_utf16().collect();
        unsafe { ((*self.api.0).panel_set)(self.id, text.as_ptr(), text.len()) }
    }
}

impl Capture {
    /// While held, the game gets no keyboard input.
    pub fn set(&self, held: bool) {
        unsafe { ((*self.api.0).capture_set)(self.id, held as u8) }
    }
}

impl SplinterApi {
    pub fn panel(self) -> Option<Panel> {
        let id = unsafe { ((*self.0).panel_create)() };
        (id != 0).then_some(Panel { api: self, id })
    }

    pub fn capture(self) -> Option<Capture> {
        let id = unsafe { ((*self.0).capture_create)() };
        (id != 0).then_some(Capture { api: self, id })
    }

    /// A way to send input to the game. None in Versus. Needs 1.2.
    pub fn input(self) -> Option<Input> {
        if !self.has(2) {
            return None;
        }
        let id = unsafe { ((*self.0).input_create)() };
        (id != 0).then_some(Input { api: self, id })
    }

    pub fn on_frame(self, callback: FrameFn) -> bool {
        unsafe { ((*self.0).on_frame)(callback) }
    }

    /// Tells of each Direct3D 9 device the game creates. Needs 1.11.
    pub fn on_device(self, callback: DeviceFn) -> bool {
        self.has(11) && unsafe { ((*self.0).on_device)(callback) }
    }

    pub fn on_network(self, send: Option<SendFn>, receive: Option<ReceiveFn>, connect: Option<ConnectFn>) -> bool {
        unsafe { ((*self.0).on_network)(send, receive, connect) }
    }

    /// Lets a mod bind the game's UDP sockets to another address or port, such
    /// as one adapter's. The game is told what it asked for. What it sends, and
    /// whom it hears from, still have to be changed to match with `on_network`.
    /// False before 1.17.
    pub fn on_bind(self, callback: BindFn) -> bool {
        self.has(17) && unsafe { ((*self.0).on_bind)(callback) }
    }

    /// Lets a mod hide some of this PC's addresses from the game, which picks
    /// one of those it knows for others to join. When all would be hidden, none
    /// is. False before 1.17.
    pub fn on_address(self, callback: AddressFn) -> bool {
        self.has(17) && unsafe { ((*self.0).on_address)(callback) }
    }

    /// Gives each still texture the game loads, a few seconds after it has
    /// stopped creating them, on its thread. Register before the game starts its
    /// graphics. False in Versus, or before 1.12.
    pub fn on_texture(self, callback: TextureFn) -> bool {
        self.has(12) && unsafe { ((*self.0).on_texture)(callback) }
    }

    /// Whether `on_texture` says how many sizes a texture has, which
    /// `TextureInfo::levels` holds from 1.15. Read it only then.
    pub fn texture_levels(self) -> bool {
        self.has(15)
    }

    /// Has a co-op mission load the map `to` where the menu chose `from`, such as
    /// "01_Lighthouse" for "01_Panama", when both players' mods name the same.
    /// Otherwise both load the menu's map and are told. A map made for one
    /// player gets a second one. `None` takes the choice back.
    ///
    /// Call it when the mod loads, also with `None`, and again whenever the
    /// choice changes: a copy that never does says nothing to its partner.
    /// False in Versus, for a name with a folder or extension, or before 1.14.
    pub fn coop_map(self, from: &str, to: Option<&str>) -> bool {
        let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let (from, to) = (wide(from), wide(to.unwrap_or_default()));
        self.has(14) && unsafe { ((*self.0).coop_map)(from.as_ptr(), from.len(), to.as_ptr(), to.len()) }
    }

    /// Offers the mission on `map`, such as `01_Lighthouse`, in the co-op menu's
    /// MISSION list, after the game's own and in the order added. With `on`
    /// false it is taken out. Both players need it: the partner's game shows
    /// what the host picked, but only takes two players on a map its own mods
    /// added. False in Versus, for a name with a folder or extension, on a game
    /// version it does not know, or before 1.16.
    pub fn coop_mission(self, map: &str, on: bool) -> bool {
        let wide = map.encode_utf16().collect::<Vec<u16>>();
        self.has(16) && unsafe { ((*self.0).coop_mission)(wide.as_ptr(), wide.len(), on) }
    }

    pub fn on_map(self, callback: MapFn) -> bool {
        unsafe { ((*self.0).on_map)(callback) }
    }

    pub fn on_mouse(self, callback: MouseFn) -> bool {
        unsafe { ((*self.0).on_mouse)(callback) }
    }

    /// Asks about each actor a security camera or turret sees, or a laser beam
    /// hits. SplinterAPI 1.5.0 does not yet ask for lasers. Needs 1.3.
    pub fn on_sight(self, callback: SightFn) -> bool {
        self.has(3) && unsafe { ((*self.0).on_sight)(callback) }
    }

    /// Has both copies of a co-op game follow the host's setting: `want` says what
    /// this player has set, and `apply` gets what to use. Off unless both players
    /// have this. Outside co-op `apply` is not called. SplinterAPI 1.21.0 takes
    /// several, matched between the players by the order registered; an older one
    /// takes one and returns false for the next. Needs 1.4.
    pub fn add_shared_flag(self, want: CheckboxGetFn, apply: SharedFn) -> bool {
        self.has(4) && unsafe { ((*self.0).add_shared_flag)(want, apply) }
    }

    /// Whether a co-op game is running. False before 1.4.
    pub fn in_coop(self) -> bool {
        self.has(4) && unsafe { ((*self.0).in_coop)() != 0 }
    }

    /// Adds a slider to Settings > Controls.
    pub fn add_slider(self, label: &str, get: SliderGetFn, set: SliderSetFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        unsafe { ((*self.0).add_slider)(label.as_ptr(), label.len(), get, set) }
    }

    /// The table, of which only what `has` says is there may be called.
    pub(crate) fn table(&self) -> *const Table {
        self.0
    }

    pub(crate) fn minor(self) -> u32 {
        unsafe { (*self.0).minor }
    }

    /// Whether the installed interface is at least `MAJOR.minor`.
    pub(crate) fn has(self, minor: u32) -> bool {
        unsafe { (*self.0).minor >= minor }
    }

    /// Adds an on/off setting to Settings > Controls. Needs 1.1.
    pub fn add_checkbox(self, label: &str, get: CheckboxGetFn, set: CheckboxSetFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        self.has(1) && unsafe { ((*self.0).add_checkbox)(label.as_ptr(), label.len(), get, set) }
    }

    /// Adds a button to Settings > Controls. Needs 1.1.
    pub fn add_button(self, label: &str, press: ButtonFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        self.has(1) && unsafe { ((*self.0).add_button)(label.as_ptr(), label.len(), press) }
    }
}

#[cfg(test)]
mod tests {
    use super::{ask, load_from};
    use crate::abi::*;
    use std::mem::{offset_of, MaybeUninit};
    use std::path::Path;

    #[test]
    fn a_missing_file_is_named() {
        let error = unsafe { load_from(Path::new("nowhere\\SplinterAPI.asi"), 0) }.err().unwrap();
        assert!(error.contains("cannot load SplinterAPI.asi"), "{error}");
    }

    /// Stands in for SplinterAPI 1.0. Its table stops before `add_checkbox`, so
    /// calling anything added since would jump to nothing.
    unsafe extern "system" fn version_1_0(
        major: u32,
        minor: u32,
        installed_major: *mut u32,
        installed_minor: *mut u32,
    ) -> *const Table {
        *installed_major = 1;
        *installed_minor = 0;
        if !compatible((1, 0), (major, minor)) {
            return std::ptr::null();
        }
        let table = Box::leak(Box::new(MaybeUninit::<Table>::zeroed())).as_mut_ptr().cast::<u8>();
        table.add(offset_of!(Table, major)).cast::<u32>().write(1);
        table.cast_const().cast()
    }

    extern "system" fn value() -> u8 {
        0
    }
    extern "system" fn changed(_: u8) {}
    extern "system" fn pressed() {}
    extern "system" fn unseen(_: *const std::ffi::c_void) -> u8 {
        0
    }

    #[test]
    fn a_mod_needing_only_1_0_runs_on_1_0_without_the_newer_settings() {
        let api = unsafe { ask(version_1_0, 0) }.expect("1.0 serves it");
        assert!(!api.add_checkbox("BOX", value, changed));
        assert!(!api.add_button("BUTTON", pressed));
    }

    /// Stands in for SplinterAPI 1.1, whose table stops before `input_create`.
    unsafe extern "system" fn version_1_1(
        major: u32,
        minor: u32,
        installed_major: *mut u32,
        installed_minor: *mut u32,
    ) -> *const Table {
        *installed_major = 1;
        *installed_minor = 1;
        if !compatible((1, 1), (major, minor)) {
            return std::ptr::null();
        }
        let table = Box::leak(Box::new(MaybeUninit::<Table>::zeroed())).as_mut_ptr().cast::<u8>();
        table.add(offset_of!(Table, major)).cast::<u32>().write(1);
        table.add(offset_of!(Table, minor)).cast::<u32>().write(1);
        table.cast_const().cast()
    }

    #[test]
    fn input_is_unavailable_on_1_1() {
        let api = unsafe { ask(version_1_1, 0) }.expect("1.1 serves it");
        assert!(api.input().is_none());
        assert!(!api.on_sight(unseen));
    }

    unsafe extern "system" fn version_1_4(
        _: u32,
        _: u32,
        installed_major: *mut u32,
        installed_minor: *mut u32,
    ) -> *const Table {
        *installed_major = 1;
        *installed_minor = 4;
        let table = Box::leak(Box::new(MaybeUninit::<Table>::zeroed())).as_mut_ptr().cast::<u8>();
        table.add(offset_of!(Table, major)).cast::<u32>().write(1);
        table.add(offset_of!(Table, minor)).cast::<u32>().write(4);
        table.cast_const().cast()
    }

    #[test]
    fn menus_cannot_be_driven_on_1_4() {
        let api = unsafe { ask(version_1_4, 4) }.expect("1.4 serves it");
        assert!(api.menu().is_none() && api.game_state().is_none());
        assert!(!api.wait_for(crate::Until::Mission, std::time::Duration::ZERO, |_| panic!("never told")));
        assert!(!api.screenshot("x.bmp", |_| panic!("never told")));
    }

    #[test]
    fn a_mod_needing_1_1_is_refused_by_1_0() {
        let error = unsafe { ask(version_1_0, 1) }.err().unwrap();
        assert_eq!(error, "SplinterAPI is version 1.0, this mod needs 1.1");
    }

    /// Stands in for SplinterAPI 1.12, whose table stops before `read_objects`.
    unsafe extern "system" fn version_1_12(
        major: u32,
        minor: u32,
        installed_major: *mut u32,
        installed_minor: *mut u32,
    ) -> *const Table {
        *installed_major = 1;
        *installed_minor = 12;
        if !compatible((1, 12), (major, minor)) {
            return std::ptr::null();
        }
        let table = Box::leak(Box::new(MaybeUninit::<Table>::zeroed())).as_mut_ptr().cast::<u8>();
        table.add(offset_of!(Table, major)).cast::<u32>().write(1);
        table.add(offset_of!(Table, minor)).cast::<u32>().write(12);
        table.cast_const().cast()
    }

    extern "system" fn fingerprint() -> u32 {
        0
    }
    extern "system" fn ready(_: u8) {}

    #[test]
    fn the_level_cannot_be_changed_before_1_13() {
        let api = unsafe { ask(version_1_12, 0) }.expect("1.12 serves it");
        assert_eq!(api.objects(), None);
        assert_eq!(api.aim([0.0; 3], [1.0; 3]), None);
        assert!(!api.move_object("Guard", [0.0; 3]));
        assert!(!api.remove_object("Guard"));
        assert!(!api.on_level(fingerprint, ready));
        assert!(!api.coop_map("01_Panama", Some("01_Lighthouse")), "added in 1.14");
    }
}
