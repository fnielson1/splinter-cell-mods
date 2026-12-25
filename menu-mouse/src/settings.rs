//! MenuMouse.ini and MenuMouse.log, both next to the mod.

use splinter_api_sdk::Files;
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

static FILES: OnceLock<Files> = OnceLock::new();

/// Finds the mod's own files. Also pins the DLL, because SplinterAPI calls into
/// it.
pub fn load() -> &'static Files {
    FILES.get_or_init(|| Files::of(load as *const ()))
}

fn read_sensitivity() -> f32 {
    FILES.get().map_or(1.0, |f| parse(&f.ini_string("mouse", "Sensitivity", "1.0")))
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
    let Some(files) = FILES.get() else { return };
    let value = value.clamp(0.05, 10.0);
    files.ini_write("mouse", "Sensitivity", &value.to_string());
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((unsafe { GetTickCount64() }, value));
}

pub fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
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
