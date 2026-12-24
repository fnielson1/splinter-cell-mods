//! d3d8.dll for Versus (Versus\System folder).

use std::ffi::c_void;

/// # Safety
/// Called by the game as the real Direct3D 8 entry point.
#[no_mangle]
pub unsafe extern "system" fn Direct3DCreate8(sdk: u32) -> *mut c_void {
    ip_overlay_core::create_d3d(&ip_overlay_core::D3D8, sdk)
}
