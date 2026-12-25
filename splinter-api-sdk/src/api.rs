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

    pub fn on_frame(self, callback: FrameFn) -> bool {
        unsafe { ((*self.0).on_frame)(callback) }
    }

    pub fn on_network(self, send: Option<SendFn>, receive: Option<ReceiveFn>, connect: Option<ConnectFn>) -> bool {
        unsafe { ((*self.0).on_network)(send, receive, connect) }
    }

    pub fn on_map(self, callback: MapFn) -> bool {
        unsafe { ((*self.0).on_map)(callback) }
    }

    pub fn on_mouse(self, callback: MouseFn) -> bool {
        unsafe { ((*self.0).on_mouse)(callback) }
    }

    /// Adds a slider to Settings > Controls.
    pub fn add_slider(self, label: &str, get: SliderGetFn, set: SliderSetFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        unsafe { ((*self.0).add_slider)(label.as_ptr(), label.len(), get, set) }
    }

    /// Whether the installed interface is at least `MAJOR.minor`.
    fn has(self, minor: u32) -> bool {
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

    #[test]
    fn a_mod_needing_only_1_0_runs_on_1_0_without_the_newer_settings() {
        let api = unsafe { ask(version_1_0, 0) }.expect("1.0 serves it");
        assert!(!api.add_checkbox("BOX", value, changed));
        assert!(!api.add_button("BUTTON", pressed));
    }

    #[test]
    fn a_mod_needing_1_1_is_refused_by_1_0() {
        let error = unsafe { ask(version_1_0, 1) }.err().unwrap();
        assert_eq!(error, "SplinterAPI is version 1.0, this mod needs 1.1");
    }
}
