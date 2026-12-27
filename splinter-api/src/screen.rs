//! Which menu screens the game has open, so that a script driving it with
//! remote control can wait for one instead of guessing how long it takes.

use crate::{hooks, lock, log, menu, page};
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// Puts a screen on top of a window's stack of screens.
const OPEN_SCREEN: &str = "83 ec 08 53 56 8b f1 8b 4e 04 85 c9 57 75 04 33 ff eb 20 8b 7e 08 2b f9 c1 ff 03";

/// Where a window keeps the start and end of its stack, and the size of one entry,
/// which begins with the screen.
const STACK: (usize, usize, usize) = (0x04, 0x08, 8);
/// A screen's number: the CRC-32 of its name.
const ID: usize = 0x14;
/// Stacks deeper than this are not stacks.
const DEEPEST: usize = 16;

/// The screens the game's program names.
const NAMES: &[&str] = &[
    "P_Briefing", "P_CDKeyEntry", "P_ChatIngame", "P_Computer", "P_ContextMenu", "P_Controls_Popup_Joy_Selection",
    "P_Controls_Popup_Selection", "P_Controls_joystick", "P_Controls_keyboard", "P_CreateAccount", "P_CreateProfile",
    "P_Datas", "P_Difficulty", "P_DisplayAdvanced", "P_DisplaySettings", "P_EEV", "P_Email", "P_EnterServerPassword",
    "P_Equipment", "P_Extras", "P_FriendsManagement", "P_GameOverOnline", "P_Goals", "P_Goals_details", "P_Image",
    "P_KeyPad", "P_LoadOut", "P_LoadOut_Infos", "P_LoadOut_Selection", "P_LoadingScreen", "P_LobbyLan",
    "P_LobbyOnline", "P_Login", "P_ManageAccount", "P_ManageGame", "P_Map", "P_MenuCoop", "P_MenuGameOver",
    "P_MenuGameType", "P_MenuLoadGame", "P_MenuLoadLevel", "P_MenuLobbyList", "P_MenuOnline", "P_MenuRoomCreateLan",
    "P_MenuRoomListLan", "P_MenuSaveGame", "P_MenuSolo", "P_MissionStatistics", "P_Movies", "P_MsgBox",
    "P_MsgBox_Training", "P_MusicsBio", "P_MusicsList", "P_Notes", "P_ObjectiveReview", "P_OfflineOnline",
    "P_OnlineCreate", "P_OnlineESRB", "P_OnlineQuickMatchFilter", "P_OnlineTermsOfUse", "P_Opsat", "P_OptionPopup",
    "P_OverallAchievement", "P_Panel", "P_Pause", "P_PauseOnline", "P_PrivateMessage", "P_Profiles", "P_Progress",
    "P_QuickInventory_pc", "P_RoomOnline", "P_SavingScreen", "P_ShaderAdvanced", "P_Sniper", "P_Sound",
    "P_SoundSettings", "P_TrainingVideo", "P_TrainingVideoMain", "P_WorkInProgress",
];

type OpenFn = unsafe extern "thiscall" fn(usize, usize, usize, usize) -> u32;

static OPEN: AtomicUsize = AtomicUsize::new(0);
/// The windows that have opened a screen.
static WINDOWS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Starts noting the windows. Screens opened before this are not seen.
pub fn hook() {
    let hooked = signature::locate(OPEN_SCREEN).is_ok_and(|target: *mut c_void| unsafe {
        hooks::create_at(target, open_screen as *const (), &OPEN) && hooks::enable()
    });
    if !hooked {
        log("remote control: the menu screens cannot be told apart in this version of the game");
    }
}

unsafe extern "thiscall" fn open_screen(window: usize, screen: usize, a: usize, b: usize) -> u32 {
    let game: OpenFn = std::mem::transmute(OPEN.load(Relaxed));
    let result = game(window, screen, a, b);
    let mut windows = lock(&WINDOWS);
    if !windows.contains(&window) {
        windows.push(window);
    }
    result
}

fn name(id: u32) -> Option<&'static str> {
    NAMES.iter().copied().find(|name| page::crc32(name) == id)
}

/// The screens in a window's stack, the top one last. `read` gives None for an
/// address that cannot be read, as a window the game has thrown away has.
fn stack(window: usize, read: impl Fn(usize) -> Option<u32>) -> Vec<&'static str> {
    let (begin, end, entry) = STACK;
    let (Some(begin), Some(end)) = (read(window + begin), read(window + end)) else { return Vec::new() };
    let count = (end.wrapping_sub(begin) as usize) / entry;
    if begin == 0 || count > DEEPEST {
        return Vec::new();
    }
    (0..count).filter_map(|i| name(read(read(begin as usize + i * entry)? as usize + ID)?)).collect()
}

/// The open screens, the top one of each window last, or "none".
pub fn open() -> String {
    let windows = lock(&WINDOWS).clone();
    let names: Vec<&str> =
        windows.iter().flat_map(|&window| stack(window, |at| unsafe { menu::probe(at) })).collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join(",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_stack_is_read_from_the_bottom_up() {
        let memory = HashMap::from([
            (0x104, 0x200),
            (0x108, 0x210),
            (0x200, 0x300),
            (0x208, 0x400),
            (0x314, page::crc32("P_MenuSolo")),
            (0x414, page::crc32("P_MsgBox")),
        ]);
        assert_eq!(stack(0x100, |at| memory.get(&at).copied()), ["P_MenuSolo", "P_MsgBox"]);
    }

    #[test]
    fn a_window_that_is_gone_has_no_screens() {
        assert!(stack(0x100, |_| None).is_empty());
        assert!(stack(0x100, |_| Some(0xFFFF_0000)).is_empty());
    }
}
