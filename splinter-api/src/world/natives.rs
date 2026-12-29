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

type Native = unsafe extern "thiscall" fn(*const u8, *mut Frame, *mut u32);

/// Stands in for the frame's log output, which nothing should reach.
unsafe extern "thiscall" fn quiet(_: *const c_void, _: *const u16, _: i32) {}

unsafe fn table() -> Result<*const usize, String> {
    let pattern = signature::parse(TABLE.0);
    let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as *const u8;
    let code = signature::code_section(module).ok_or("the game has no .text section")?;
    let at = code
        .windows(pattern.len())
        .position(|window| window.iter().zip(&pattern).all(|(byte, want)| want.is_none_or(|w| w == *byte)))
        .ok_or("a game function was not found: unsupported game version")?;
    Ok(pointer(code.as_ptr().add(at), TABLE.1).cast())
}

/// Calls the native function with this number on `object`, with `script` as the
/// code of its arguments. What it returns, if anything.
pub(super) unsafe fn call(number: usize, object: *const u8, script: &[u8]) -> Option<u32> {
    let table = table().ok()?;
    let native: Native = std::mem::transmute(*table.add(number));
    let quiet = [quiet as *const () as usize; 16];
    let mut locals = [0u8; 256];
    let mut result = [0u32; 8];
    let mut frame =
        Frame { table: &quiet, node: 0, object, code: script.as_ptr(), locals: locals.as_mut_ptr(), extra: [0; 64] };
    native(object, &mut frame, result.as_mut_ptr());
    Some(result[0])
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
