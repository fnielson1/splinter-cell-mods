//! Calls the engine's script functions that are written in native code, the way
//! the script interpreter does: with a frame whose script holds the arguments.

use super::pointer;
use splinter_api_sdk::signature;
use std::ffi::c_void;

/// Code that calls through the table of native functions, and where its address
/// is. Two identical functions match, and either will do.
const TABLE: (&str, usize) = ("83 ec 24 56 8b 74 24 2c 8b 46 0c c7 44 24 0c 00 00 00 00 0f b6 10 40 57 89 46 0c \
    8d 44 24 10 50 8b f9 8b 4e 08 56 ff 14 95", 41);
/// Actor.SetCollision's and Actor.Destroy's numbers.
const SET_COLLISION: usize = 262;
const DESTROY: usize = 279;
/// Actor.GetCurrentMapName's number.
pub const MAP_NAME: usize = 1419;
/// What starts the wait for the screen a mission ends with, called by a
/// player's controller as it ends.
pub const END_SCREEN: usize = 0x659;
/// What reads a string out of a script's code, among the same functions.
const STRING_CONST: usize = 0x1f;

/// What the interpreter keeps about the function it is running.
#[repr(C)]
struct Frame {
    table: *const [usize; 16],
    node: usize,
    object: *const u8,
    code: *const u8,
    locals: *mut u8,
    extra: [u8; 64],
}

pub type Native = unsafe extern "thiscall" fn(*const u8, *mut c_void, *mut c_void);

/// A string as the game keeps it.
#[repr(C)]
pub struct Text {
    pub data: *const u16,
    /// Including the terminator, or zero for an empty string.
    pub len: i32,
    pub max: i32,
}

/// Stands in for the frame's log output, which nothing should reach.
unsafe extern "thiscall" fn quiet(_: *const c_void, _: *const u16, _: i32) {}

/// Looked for once, as that takes about a millisecond.
unsafe fn table() -> Result<*const usize, String> {
    static TABLE_AT: std::sync::OnceLock<Result<usize, String>> = std::sync::OnceLock::new();
    TABLE_AT.get_or_init(|| find_table().map(|at| at as usize)).clone().map(|at| at as *const usize)
}

unsafe fn find_table() -> Result<*const usize, String> {
    let pattern = signature::parse(TABLE.0);
    let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as *const u8;
    let code = signature::code_section(module).ok_or("the game has no .text section")?;
    let at = code
        .windows(pattern.len())
        .position(|window| window.iter().zip(&pattern).all(|(byte, want)| want.is_none_or(|w| w == *byte)))
        .ok_or("a game function was not found: unsupported game version")?;
    Ok(pointer(code.as_ptr().add(at), TABLE.1).cast())
}

/// Where the native function with this number is.
pub unsafe fn at(number: usize) -> Result<*mut c_void, String> {
    Ok(*table()?.add(number) as *mut c_void)
}

/// Puts `text`, which must be plain ASCII, in a string the game owns, so that the
/// game's own memory functions make room for it.
pub unsafe fn assign(object: *const u8, to: *mut c_void, text: &str) -> bool {
    let mut script = text.as_bytes().to_vec();
    script.push(0);
    run(STRING_CONST, object, &script, to).is_some()
}

/// Calls the native function with this number on `object`, with `script` as the
/// code of its arguments. What it returns, if anything.
pub(super) unsafe fn call(number: usize, object: *const u8, script: &[u8]) -> Option<u32> {
    let mut result = [0u32; 8];
    run(number, object, script, result.as_mut_ptr().cast())?;
    Some(result[0])
}

unsafe fn run(number: usize, object: *const u8, script: &[u8], result: *mut c_void) -> Option<()> {
    let table = table().ok()?;
    let native: Native = std::mem::transmute(*table.add(number));
    let quiet = [quiet as *const () as usize; 16];
    let mut locals = [0u8; 256];
    let mut frame =
        Frame { table: &quiet, node: 0, object, code: script.as_ptr(), locals: locals.as_mut_ptr(), extra: [0; 64] };
    native(object, (&mut frame as *mut Frame).cast(), result);
    Some(())
}

/// `SetCollision(false, false, false)` on an actor. Destroying one is not enough:
/// what has been destroyed with its collision on still stops whoever walks there.
pub unsafe fn no_collision(object: *const u8) {
    // three times "false", the end of the arguments, and the byte looked at after
    call(SET_COLLISION, object, &[0x28, 0x28, 0x28, 0x16, 0, 0]);
}

/// `Destroy()` on an actor. Whether the engine did it.
pub unsafe fn destroy(object: *const u8) -> bool {
    // the end of the arguments, and the byte the native looks at after it
    call(DESTROY, object, &[0x16, 0, 0]).is_some_and(|done| done != 0)
}
