//! MenuMouse.ini and MenuMouse.log, both next to the mod.

use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_PIN,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::System::WindowsProgramming::{GetPrivateProfileStringW, WritePrivateProfileStringW};

/// This file's path without its extension.
static BASE: OnceLock<PathBuf> = OnceLock::new();

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// Finds the mod's own path. Also pins the DLL, because the hook needs it to stay
/// loaded.
pub fn load() {
    let mut module = std::ptr::null_mut();
    let mut path = [0u16; 1024];
    let len = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            load as *const () as *const u16,
            &mut module,
        );
        GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32)
    };
    let path = PathBuf::from(String::from_utf16_lossy(&path[..len as usize]));
    let _ = BASE.set(path.with_extension(""));
}

fn read_sensitivity() -> f32 {
    let Some(base) = BASE.get() else { return 1.0 };
    let ini = wide(base.with_extension("ini"));
    let mut value = [0u16; 32];
    let len = unsafe {
        GetPrivateProfileStringW(
            wide("mouse").as_ptr(),
            wide("Sensitivity").as_ptr(),
            wide("1.0").as_ptr(),
            value.as_mut_ptr(),
            value.len() as u32,
            ini.as_ptr(),
        )
    };
    parse(&String::from_utf16_lossy(&value[..len as usize]))
}

/// Accepts a decimal point or comma. Anything unusable means no change.
fn parse(value: &str) -> f32 {
    match value.trim().replace(',', ".").parse::<f32>() {
        Ok(v) if v.is_finite() && v > 0.0 => v.clamp(0.05, 10.0),
        _ => 1.0,
    }
}

/// The setting last read, and when.
static CACHE: Mutex<Option<(u64, f32)>> = Mutex::new(None);

/// The current setting. The file is read again after a second, so an edit takes
/// effect without restarting the game.
pub fn sensitivity() -> f32 {
    let now = unsafe { GetTickCount64() };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match *cache {
        Some((read, value)) if now - read < 1000 => value,
        before => {
            let value = read_sensitivity();
            if before.is_some_and(|(_, old)| old != value) {
                log(&format!("sensitivity changed to {value}"));
            }
            *cache = Some((now, value));
            value
        }
    }
}

/// Saves a setting chosen in the game.
pub fn set_sensitivity(value: f32) {
    let Some(base) = BASE.get() else { return };
    let value = value.clamp(0.05, 10.0);
    let ini = wide(base.with_extension("ini"));
    unsafe {
        WritePrivateProfileStringW(
            wide("mouse").as_ptr(),
            wide("Sensitivity").as_ptr(),
            wide(value.to_string()).as_ptr(),
            ini.as_ptr(),
        );
    }
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((unsafe { GetTickCount64() }, value));
}

pub fn log(message: &str) {
    let Some(base) = BASE.get() else { return };
    let file = std::fs::OpenOptions::new().append(true).create(true).open(base.with_extension("log"));
    if let Ok(mut f) = file {
        let mut t = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}  {message}\r\n",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
        );
        let _ = f.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_the_setting() {
        assert_eq!(parse("0.5"), 0.5);
        assert_eq!(parse(" 1,5 "), 1.5);
        assert_eq!(parse("100"), 10.0);
        for unusable in ["", "fast", "0", "-1", "nan"] {
            assert_eq!(parse(unusable), 1.0, "{unusable}");
        }
    }
}
