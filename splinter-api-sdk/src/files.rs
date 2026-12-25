//! The ini and log files next to a mod, named after it.

use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_PIN,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntW, GetPrivateProfileStringW, WritePrivateProfileStringW,
};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

pub struct Files {
    /// The mod's path without its extension.
    base: PathBuf,
}

impl Files {
    /// The files of the module that holds `address`. Also pins that module,
    /// because hooks and callbacks need it to stay loaded.
    pub fn of(address: *const ()) -> Files {
        let mut module = std::ptr::null_mut();
        let mut path = [0u16; 1024];
        let len = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                address as *const u16,
                &mut module,
            );
            GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32)
        };
        Files::at(PathBuf::from(String::from_utf16_lossy(&path[..len as usize])))
    }

    /// The files that go with the mod at `path`.
    pub fn at(path: impl AsRef<Path>) -> Files {
        Files { base: path.as_ref().with_extension("") }
    }

    pub fn folder(&self) -> &Path {
        self.base.parent().unwrap_or(Path::new(""))
    }

    fn ini(&self) -> Vec<u16> {
        wide(self.base.with_extension("ini"))
    }

    pub fn ini_string(&self, section: &str, key: &str, default: &str) -> String {
        let mut value = [0u16; 64];
        let len = unsafe {
            GetPrivateProfileStringW(
                wide(section).as_ptr(),
                wide(key).as_ptr(),
                wide(default).as_ptr(),
                value.as_mut_ptr(),
                value.len() as u32,
                self.ini().as_ptr(),
            )
        };
        String::from_utf16_lossy(&value[..len as usize])
    }

    pub fn ini_int(&self, section: &str, key: &str, default: i32) -> i32 {
        unsafe {
            GetPrivateProfileIntW(wide(section).as_ptr(), wide(key).as_ptr(), default, self.ini().as_ptr()) as i32
        }
    }

    pub fn ini_write(&self, section: &str, key: &str, value: &str) {
        unsafe {
            WritePrivateProfileStringW(
                wide(section).as_ptr(),
                wide(key).as_ptr(),
                wide(value).as_ptr(),
                self.ini().as_ptr(),
            );
        }
    }

    pub fn log(&self, message: &str) {
        let file = std::fs::OpenOptions::new().append(true).create(true).open(self.base.with_extension("log"));
        if let Ok(mut f) = file {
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
}

#[cfg(test)]
mod tests {
    use super::Files;

    #[test]
    fn files_are_named_after_the_mod_and_keep_their_values() {
        let folder = std::env::temp_dir().join(format!("splinter-sdk-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let files = Files::at(folder.join("Some.asi"));
        assert_eq!(files.ini_string("a", "Text", "none"), "none");
        files.ini_write("a", "Text", "0.5");
        files.ini_write("a", "Number", "7");
        assert_eq!(files.ini_string("a", "Text", "none"), "0.5");
        assert_eq!(files.ini_int("a", "Number", 1), 7);
        files.log("hello");
        assert!(folder.join("Some.ini").exists());
        assert!(std::fs::read_to_string(folder.join("Some.log")).unwrap().ends_with("  hello\r\n"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
