//! ipoverlay.ini and ipoverlay.log, both next to the DLL.

use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntW, GetPrivateProfileStringW,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Auto,
    Always,
    Hidden,
}

pub struct Settings {
    pub show: Show,
    pub public_ip: bool,
    pub hotkey: i32,
    pub hide_in_mission: bool,
    log_file: PathBuf,
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();
const F10: i32 = 0x79;

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

pub fn load(dir: PathBuf) {
    let ini = wide(dir.join("ipoverlay.ini"));
    let section = wide("overlay");
    let number = |key: &str, default: i32| unsafe {
        GetPrivateProfileIntW(section.as_ptr(), wide(key).as_ptr(), default, ini.as_ptr()) as i32
    };
    let mut show = [0u16; 16];
    let len = unsafe {
        GetPrivateProfileStringW(
            section.as_ptr(),
            wide("Show").as_ptr(),
            wide("auto").as_ptr(),
            show.as_mut_ptr(),
            show.len() as u32,
            ini.as_ptr(),
        )
    };
    let show = match String::from_utf16_lossy(&show[..len as usize]).to_lowercase().as_str() {
        "always" => Show::Always,
        "hidden" => Show::Hidden,
        _ => Show::Auto,
    };
    let _ = SETTINGS.set(Settings {
        show,
        public_ip: number("PublicIP", 0) != 0,
        hotkey: number("Hotkey", F10),
        hide_in_mission: number("HideInMission", 1) != 0,
        log_file: dir.join("ipoverlay.log"),
    });
}

pub fn get() -> &'static Settings {
    static DEFAULTS: Settings = Settings {
        show: Show::Auto,
        public_ip: false,
        hotkey: F10,
        hide_in_mission: true,
        log_file: PathBuf::new(),
    };
    SETTINGS.get().unwrap_or(&DEFAULTS)
}

pub fn log(message: &str) {
    let path: &Path = &get().log_file;
    if path.as_os_str().is_empty() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
        // one write per line, so two copies of the game do not interleave mid-line
        let _ = f.write_all(format!("{message}\r\n").as_bytes());
    }
}
