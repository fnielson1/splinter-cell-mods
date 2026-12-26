//! Finds a function in the game by its first bytes.

use std::ffi::c_void;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

/// Where the game's function that starts like `pattern` is.
pub fn locate(pattern: &str) -> Result<*mut c_void, String> {
    let code = unsafe { code_section(GetModuleHandleW(std::ptr::null()) as *const u8) }
        .ok_or("the game has no .text section")?;
    find_only(code, &parse(pattern))
        .map(|offset| code[offset..].as_ptr() as *mut c_void)
        .ok_or_else(|| "a game function was not found: unsupported game version".to_string())
}

/// Turns "8b f9 ??" into bytes, with `None` where any byte matches.
pub fn parse(text: &str) -> Vec<Option<u8>> {
    text.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok()).collect()
}

/// Where `pattern` occurs, if it occurs exactly once.
pub fn find_only(code: &[u8], pattern: &[Option<u8>]) -> Option<usize> {
    let mut found = code
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, window)| window.iter().zip(pattern).all(|(byte, want)| want.is_none_or(|w| w == *byte)))
        .map(|(offset, _)| offset);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The code of a loaded program, from its PE headers.
///
/// # Safety
/// `module` must be the base address of a loaded executable.
pub unsafe fn code_section<'a>(module: *const u8) -> Option<&'a [u8]> {
    let u16_at = |offset: usize| (module.add(offset) as *const u16).read_unaligned() as usize;
    let u32_at = |offset: usize| (module.add(offset) as *const u32).read_unaligned() as usize;
    let headers = u32_at(0x3C);
    let first = headers + 24 + u16_at(headers + 20);
    (0..u16_at(headers + 6))
        .map(|i| first + i * 40)
        .find(|&section| std::slice::from_raw_parts(module.add(section), 8) == b".text\0\0\0")
        .map(|section| std::slice::from_raw_parts(module.add(u32_at(section + 12)), u32_at(section + 8)))
}

#[cfg(test)]
mod tests {
    use super::{find_only, parse};

    #[test]
    fn matches_wildcards_and_rejects_repeats() {
        let pattern = parse("8b ?? e8");
        assert_eq!(find_only(&[0, 0x8b, 7, 0xe8, 0], &pattern), Some(1));
        assert_eq!(find_only(&[0x8b, 7, 0xe8, 0x8b, 9, 0xe8], &pattern), None);
        assert_eq!(find_only(&[0x8b, 7], &pattern), None);
    }
}
