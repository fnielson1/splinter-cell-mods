//! A test that runs inside the game: from the first menu it creates a co-op game
//! on Panama by clicking what the player would, and writes how it went to
//! MenuTest.log. It needs SplinterAPI 1.10.0, with or without remote control.
//!
//!   cargo build --release -p menu-test
//!   copy the built menu_test.dll to System\scripts\MenuTest.asi

use splinter_api_sdk::{load, Files, Find, Input, SplinterApi, Until};
use std::sync::{Once, OnceLock};
use std::time::Duration;

static FILES: OnceLock<Files> = OnceLock::new();

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

const CLICKS: &[Find] = &[
    Find { text: Some("COOP"), name: None, kind: None, screen: Some("P_MenuGameType"), value: None },
    Find { text: Some("LAN"), name: None, kind: None, screen: Some("P_OfflineOnline"), value: None },
    Find { text: Some("CREATE GAME"), name: None, kind: None, screen: Some("P_MenuCoop"), value: None },
    Find { text: Some("MISSION"), name: None, kind: None, screen: Some("P_MenuRoomCreateLan"), value: None },
    Find { text: Some("PANAMA"), name: None, kind: None, screen: Some("P_OptionPopup"), value: None },
    Find { text: Some("CREATE GAME"), name: None, kind: Some("button"), screen: Some("P_MenuRoomCreateLan"), value: None },
];

/// Clicks each in turn, the next once the last is done.
fn step(api: SplinterApi, input: Input, at: usize) {
    let Some(find) = CLICKS.get(at) else { return lobby(api) };
    let text = find.text.unwrap_or_default();
    let asked = input.click(find, Duration::from_secs(120), move |outcome| match outcome {
        Ok(_) => {
            log(&format!("clicked {text}"));
            step(api, input, at + 1);
        }
        Err(message) => log(&format!("FAILED at {text}: {message}")),
    });
    if !asked {
        log(&format!("FAILED: the click on {text} was refused"));
    }
}

fn lobby(api: SplinterApi) {
    api.wait_for(Until::Control(Find::name("L_SessionMap_Val").on("P_LobbyLan")), Duration::from_secs(30), move |outcome| {
        match outcome {
            Ok(Some(map)) if map.text == "PANAMA" => log("PASSED: in the lobby on PANAMA"),
            Ok(found) => log(&format!("FAILED: the lobby shows {found:?}")),
            Err(message) => log(&format!("FAILED: no lobby: {message}")),
        }
        if let Some(state) = api.game_state() {
            log(&format!("state: {state:?}"));
        }
        if let Some(menu) = api.menu() {
            log(&format!("screens: {}; {} controls", menu.screens.join(", "), menu.controls.len()));
        }
        let shot = FILES.get().map(|files| files.folder().join("MenuTest.bmp"));
        if let Some(shot) = shot {
            api.screenshot(&shot.to_string_lossy(), |outcome| log(&format!("screenshot: {:?}", outcome.map(|_| "saved"))));
        }
    });
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log("--- MenuTest");
        let api = match unsafe { load(files, 5) } {
            Ok(api) => api,
            Err(message) => return log(&message),
        };
        // the game may well be behind other windows while it is tested
        match api.input() {
            Some(input) if input.unfocused(true) => step(api, input, 0),
            _ => log("FAILED: no input"),
        }
    });
}
