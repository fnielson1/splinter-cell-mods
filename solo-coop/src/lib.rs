//! Lets two players play Splinter Cell Chaos Theory's solo missions together,
//! by adding them to the co-op menu's MISSION list after the co-op ones.
//! SplinterAPI does the rest. Both players need this mod.

use splinter_api_sdk::{load, Files};
use std::sync::{Once, OnceLock};

/// The solo missions' maps, in the order they are played.
const MISSIONS: [&str; 11] = [
    "01_Lighthouse",
    "02_CargoShip",
    "03_Bank",
    "04_Penthouse",
    "05_Displace01",
    "06_Hokkaido",
    "07_Battery",
    "08_SeoulOne",
    "09_SeoulTwo",
    "10_BathHouse",
    "11_KokuboSosho",
];

static FILES: OnceLock<Files> = OnceLock::new();

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // also pins the DLL, because SplinterAPI calls into it
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        files.log(concat!("--- SoloCoop ", env!("CARGO_PKG_VERSION")));
        let api = match unsafe { load(files, 16) } {
            Ok(api) => api,
            Err(message) => return files.log(&message),
        };
        if files.ini_int("solo-coop", "Missions", 1) == 0 {
            return files.log("off in SoloCoop.ini");
        }
        let added = MISSIONS.iter().filter(|map| api.coop_mission(map, true)).count();
        files.log(&format!("added {added} of {} missions to the co-op list", MISSIONS.len()));
    });
}
