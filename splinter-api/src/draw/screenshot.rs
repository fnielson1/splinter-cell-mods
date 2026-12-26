//! Copies what Direct3D 9 is about to show into memory.

use super::method;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

/// Vtable positions in IDirect3DDevice9, IDirect3DSurface9 and IUnknown.
const GET_BACK_BUFFER: usize = 18;
const CREATE_RENDER_TARGET: usize = 28;
const GET_RENDER_TARGET_DATA: usize = 32;
const STRETCH_RECT: usize = 34;
const CREATE_PLAIN_SURFACE: usize = 36;
const GET_DESC: usize = 12;
const LOCK_RECT: usize = 13;
const UNLOCK_RECT: usize = 14;
const RELEASE: usize = 2;

type Object = *mut c_void;

/// A COM object that is released when dropped.
struct Owned(Object);

impl Drop for Owned {
    fn drop(&mut self) {
        type Release = unsafe extern "system" fn(Object) -> u32;
        if !self.0.is_null() {
            unsafe {
                let release: Release = std::mem::transmute(*method(self.0, RELEASE));
                release(self.0);
            }
        }
    }
}

fn check(result: i32, what: &str) -> Result<(), String> {
    (result >= 0).then_some(()).ok_or_else(|| format!("{what} failed: 0x{:08X}", result as u32))
}

/// The back buffer's size and its pixels, 32 bits each, top row first.
pub unsafe fn read(device: Object) -> Result<(u32, u32, Vec<u8>), String> {
    type GetBackBuffer = unsafe extern "system" fn(Object, u32, u32, u32, *mut Object) -> i32;
    type GetDesc = unsafe extern "system" fn(Object, *mut [u32; 8]) -> i32;
    type CreateTarget = unsafe extern "system" fn(Object, u32, u32, u32, u32, u32, i32, *mut Object, *const c_void) -> i32;
    type StretchRect = unsafe extern "system" fn(Object, Object, *const c_void, Object, *const c_void, u32) -> i32;
    type CreatePlain = unsafe extern "system" fn(Object, u32, u32, u32, u32, *mut Object, *const c_void) -> i32;
    type GetData = unsafe extern "system" fn(Object, Object, Object) -> i32;
    #[repr(C)]
    struct Locked {
        pitch: i32,
        bits: *const u8,
    }
    type LockRect = unsafe extern "system" fn(Object, *mut Locked, *const c_void, u32) -> i32;
    type UnlockRect = unsafe extern "system" fn(Object) -> i32;

    let back_buffer: GetBackBuffer = std::mem::transmute(*method(device, GET_BACK_BUFFER));
    let mut back = Owned(null_mut());
    check(back_buffer(device, 0, 0, 0, &mut back.0), "GetBackBuffer")?;
    let describe: GetDesc = std::mem::transmute(*method(back.0, GET_DESC));
    let mut desc = [0u32; 8];
    check(describe(back.0, &mut desc), "GetDesc")?;
    let [format, _, _, _, multisample, _, w, h] = desc;
    // A8R8G8B8 and X8R8G8B8
    if format != 21 && format != 22 {
        return Err(format!("unsupported back buffer format {format}"));
    }

    // a multisampled buffer cannot be read back, so it is flattened first
    let mut flat = Owned(null_mut());
    if multisample != 0 {
        let create: CreateTarget = std::mem::transmute(*method(device, CREATE_RENDER_TARGET));
        check(create(device, w, h, format, 0, 0, 0, &mut flat.0, null()), "CreateRenderTarget")?;
        let stretch: StretchRect = std::mem::transmute(*method(device, STRETCH_RECT));
        check(stretch(device, back.0, null(), flat.0, null(), 0), "StretchRect")?;
    }
    let source = if multisample != 0 { flat.0 } else { back.0 };

    let create: CreatePlain = std::mem::transmute(*method(device, CREATE_PLAIN_SURFACE));
    let mut copy = Owned(null_mut());
    const SYSTEM_MEMORY: u32 = 2;
    check(create(device, w, h, format, SYSTEM_MEMORY, &mut copy.0, null()), "CreateOffscreenPlainSurface")?;
    let get: GetData = std::mem::transmute(*method(device, GET_RENDER_TARGET_DATA));
    check(get(device, source, copy.0), "GetRenderTargetData")?;

    let lock: LockRect = std::mem::transmute(*method(copy.0, LOCK_RECT));
    let mut locked = Locked { pitch: 0, bits: null() };
    const READ_ONLY: u32 = 0x10;
    check(lock(copy.0, &mut locked, null(), READ_ONLY), "LockRect")?;
    let row = w as usize * 4;
    let mut pixels = Vec::with_capacity(row * h as usize);
    for y in 0..h as isize {
        pixels.extend_from_slice(std::slice::from_raw_parts(locked.bits.offset(y * locked.pitch as isize), row));
    }
    let unlock: UnlockRect = std::mem::transmute(*method(copy.0, UNLOCK_RECT));
    unlock(copy.0);
    Ok((w, h, pixels))
}

/// A 32-bit BMP file of pixels stored top row first.
pub fn bmp(w: u32, h: u32, pixels: &[u8]) -> Vec<u8> {
    const HEADERS: u32 = 14 + 40;
    let mut file = Vec::with_capacity(HEADERS as usize + pixels.len());
    file.extend_from_slice(b"BM");
    for value in [HEADERS + pixels.len() as u32, 0, HEADERS, 40, w, (h as i32).wrapping_neg() as u32] {
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&1u16.to_le_bytes()); // planes
    file.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    file.extend_from_slice(&[0; 24]); // uncompressed, no palette
    file.extend_from_slice(pixels);
    file
}

#[cfg(test)]
mod tests {
    use super::bmp;

    #[test]
    fn a_bmp_holds_its_size_top_row_first() {
        let file = bmp(2, 1, &[0; 8]);
        assert_eq!(file.len(), 14 + 40 + 8);
        assert_eq!(&file[0..2], b"BM");
        assert_eq!(i32::from_le_bytes(file[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(file[22..26].try_into().unwrap()), -1);
    }
}
