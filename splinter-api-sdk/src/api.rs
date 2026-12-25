//! Finds SplinterAPI from a mod and wraps its table.

use crate::abi::*;
use crate::files::{wide, Files};
use std::path::Path;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

const FILE: &str = "SplinterAPI.asi";

/// Loads SplinterAPI from the mod's own folder. The ASI loader may load it before
/// or after the mod; either way it is the same module.
///
/// The error is a message for the mod's log. A mod that gets one must leave the
/// game alone.
///
/// # Safety
/// Must not be called under the loader lock.
pub unsafe fn load(files: &Files) -> Result<SplinterApi, String> {
    load_from(&files.folder().join(FILE))
}

unsafe fn load_from(path: &Path) -> Result<SplinterApi, String> {
    let library = LoadLibraryW(wide(path).as_ptr());
    if library.is_null() {
        return Err(format!("cannot load {FILE}: it must be next to this mod ({})", path.display()));
    }
    let Some(get) = GetProcAddress(library, c"SplinterAPI_Get".as_ptr().cast()) else {
        return Err(format!("{FILE} is not SplinterAPI: it has no SplinterAPI_Get"));
    };
    let get: GetFn = std::mem::transmute(get);
    let (mut major, mut minor) = (0, 0);
    match get(MAJOR, MINOR, &mut major, &mut minor).as_ref() {
        Some(table) => Ok(SplinterApi(table)),
        None => Err(format!("SplinterAPI is version {major}.{minor}, this mod needs {MAJOR}.{MINOR}")),
    }
}

#[derive(Clone, Copy)]
pub struct SplinterApi(&'static Table);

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
        unsafe { (self.api.0.panel_set)(self.id, text.as_ptr(), text.len()) }
    }
}

impl Capture {
    /// While held, the game gets no keyboard input.
    pub fn set(&self, held: bool) {
        (self.api.0.capture_set)(self.id, held as u8)
    }
}

impl SplinterApi {
    pub fn panel(self) -> Option<Panel> {
        let id = (self.0.panel_create)();
        (id != 0).then_some(Panel { api: self, id })
    }

    pub fn capture(self) -> Option<Capture> {
        let id = (self.0.capture_create)();
        (id != 0).then_some(Capture { api: self, id })
    }

    pub fn on_frame(self, callback: FrameFn) -> bool {
        (self.0.on_frame)(callback)
    }

    pub fn on_network(self, send: Option<SendFn>, receive: Option<ReceiveFn>, connect: Option<ConnectFn>) -> bool {
        (self.0.on_network)(send, receive, connect)
    }

    pub fn on_map(self, callback: MapFn) -> bool {
        (self.0.on_map)(callback)
    }

    pub fn on_mouse(self, callback: MouseFn) -> bool {
        (self.0.on_mouse)(callback)
    }

    /// Adds a slider to Settings > Controls.
    pub fn add_slider(self, label: &str, get: SliderGetFn, set: SliderSetFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        unsafe { (self.0.add_slider)(label.as_ptr(), label.len(), get, set) }
    }

    /// Adds an on/off setting to Settings > Controls.
    pub fn add_checkbox(self, label: &str, get: CheckboxGetFn, set: CheckboxSetFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        unsafe { (self.0.add_checkbox)(label.as_ptr(), label.len(), get, set) }
    }

    /// Adds a button to Settings > Controls.
    pub fn add_button(self, label: &str, press: ButtonFn) -> bool {
        let label: Vec<u16> = label.encode_utf16().collect();
        unsafe { (self.0.add_button)(label.as_ptr(), label.len(), press) }
    }
}

#[cfg(test)]
mod tests {
    use super::load_from;
    use std::path::Path;

    #[test]
    fn a_missing_file_is_named() {
        let error = unsafe { load_from(Path::new("nowhere\\SplinterAPI.asi")) }.err().unwrap();
        assert!(error.contains("cannot load SplinterAPI.asi"), "{error}");
    }
}
