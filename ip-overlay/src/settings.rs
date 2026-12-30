//! ipoverlay.ini and ipoverlay.log, both next to the DLL.

pub use splinter_api_sdk::wide;
use splinter_api_sdk::Files;
use std::sync::OnceLock;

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
    /// The port co-op games use in place of the game's own. 0 = the game's.
    pub port: u16,
    /// The address of this PC the game is to use. None = all of them.
    pub adapter: Option<std::net::Ipv4Addr>,
    files: Option<Files>,
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();
const F10: i32 = 0x79;

pub fn load(files: Files) {
    let number = |key: &str, default: i32| files.ini_int("overlay", key, default);
    let show = match files.ini_string("overlay", "Show", "auto").to_lowercase().as_str() {
        "always" => Show::Always,
        "hidden" => Show::Hidden,
        _ => Show::Auto,
    };
    let join_ip = files.ini_string("overlay", "JoinIP", "").trim().parse().ok();
    let port = files.ini_string("overlay", "Port", "").trim().parse().unwrap_or(0);
    let adapter = files.ini_string("overlay", "Adapter", "").trim().parse().ok();
    let (public_ip, hotkey) = (number("PublicIP", 0) != 0, number("Hotkey", F10));
    let hide_in_mission = number("HideInMission", 1) != 0;
    let _ = SETTINGS.set(Settings { show, public_ip, hotkey, hide_in_mission, join_ip, port, adapter, files: Some(files) });
}

/// Remembers what was chosen in game for the next start. Empty = none.
pub fn save(key: &str, value: Option<String>) {
    if let Some(files) = &get().files {
        files.ini_write("overlay", key, &value.unwrap_or_default());
    }
}

pub fn get() -> &'static Settings {
    static DEFAULTS: Settings = Settings {
        show: Show::Auto,
        public_ip: false,
        hotkey: F10,
        hide_in_mission: true,
        join_ip: None,
        port: 0,
        adapter: None,
        files: None,
    };
    SETTINGS.get().unwrap_or(&DEFAULTS)
}

pub fn log(message: &str) {
    if let Some(files) = &get().files {
        files.log(message);
    }
}
