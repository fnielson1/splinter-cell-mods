//! ipoverlay.ini and ipoverlay.log, both next to the DLL.

use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntW, GetPrivateProfileStringW, WritePrivateProfileStringW,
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
    /// Where to send the game's search for hosts, in addition to the broadcast.
    pub join_ip: Option<std::net::Ipv4Addr>,
    log_file: PathBuf,
    ini_file: Vec<u16>,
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
    let mut join = [0u16; 64];
    let len = unsafe {
        GetPrivateProfileStringW(section.as_ptr(), wide("JoinIP").as_ptr(), wide("").as_ptr(), join.as_mut_ptr(), join.len() as u32, ini.as_ptr())
    };
    let join_ip = String::from_utf16_lossy(&join[..len as usize]).trim().parse().ok();
    let _ = SETTINGS.set(Settings {
        join_ip,
        show,
        public_ip: number("PublicIP", 0) != 0,
        hotkey: number("Hotkey", F10),
        hide_in_mission: number("HideInMission", 1) != 0,
        log_file: dir.join("ipoverlay.log"),
        ini_file: ini.clone(),
    });
}

/// Remembers the typed address for the next start.
pub fn save_join_ip(ip: Option<std::net::Ipv4Addr>) {
    let ini = &get().ini_file;
    if ini.is_empty() {
        return;
    }
    let value = wide(ip.map_or_else(String::new, |ip| ip.to_string()));
    unsafe {
        WritePrivateProfileStringW(wide("overlay").as_ptr(), wide("JoinIP").as_ptr(), value.as_ptr(), ini.as_ptr());
    }
}

pub fn get() -> &'static Settings {
    static DEFAULTS: Settings = Settings {
        show: Show::Auto,
        public_ip: false,
        hotkey: F10,
        hide_in_mission: true,
        join_ip: None,
        log_file: PathBuf::new(),
        ini_file: Vec::new(),
    };
    SETTINGS.get().unwrap_or(&DEFAULTS)
}

pub fn log(message: &str) {
    let path: &Path = &get().log_file;
    if path.as_os_str().is_empty() {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
        let mut t = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}  {message}\r\n",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
        );
        // one write per line, so two copies of the game do not interleave mid-line
        let _ = f.write_all(line.as_bytes());
    }
}
