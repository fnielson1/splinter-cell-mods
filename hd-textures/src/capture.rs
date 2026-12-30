//! Saves the textures the game loads for a map, so that a pack can be made of
//! them: `HDTextures\captured\<map>\0x<ID>.dds`, the ID being the one texture
//! packs use.

use crate::{log, FILES};
use splinter_api_sdk::TextureInfo;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

struct State {
    /// The mission being captured, or empty outside one.
    map: String,
    saved: u32,
    present: u32,
    unknown: u32,
}

static STATE: Mutex<State> = Mutex::new(State { map: String::new(), saved: 0, present: 0, unknown: 0 });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// gMod's ID: a CRC-32 without the final inversion.
fn id(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    crc
}

/// How a D3DFORMAT lies in memory and is described in a `.dds` file.
struct Format {
    bits: u32,
    /// Bytes of a 4x4 block, or 0 for a format that is not compressed.
    block: u32,
    flags: u32,
    fourcc: u32,
    masks: [u32; 4],
}

fn format(d3d: u32) -> Option<Format> {
    let compressed = |block: u32| Format { bits: block / 2, block, flags: 0x4, fourcc: d3d, masks: [0; 4] };
    let plain = |bits, flags, masks| Format { bits, block: 0, flags, fourcc: 0, masks };
    Some(match &d3d.to_le_bytes() {
        b"DXT1" => compressed(8),
        b"DXT2" | b"DXT3" | b"DXT4" | b"DXT5" => compressed(16),
        _ => match d3d {
            21 => plain(32, 0x41, [0x00FF_0000, 0xFF00, 0xFF, 0xFF00_0000]),
            22 => plain(32, 0x40, [0x00FF_0000, 0xFF00, 0xFF, 0]),
            23 => plain(16, 0x40, [0xF800, 0x07E0, 0x1F, 0]),
            25 => plain(16, 0x41, [0x7C00, 0x03E0, 0x1F, 0x8000]),
            26 => plain(16, 0x41, [0x0F00, 0x00F0, 0x0F, 0xF000]),
            28 => plain(8, 0x2, [0, 0, 0, 0xFF]),
            50 => plain(8, 0x2_0000, [0xFF, 0, 0, 0]),
            51 => plain(16, 0x2_0001, [0xFF, 0, 0, 0xFF00]),
            60 => plain(16, 0x8_0000, [0xFF, 0xFF00, 0, 0]),
            _ => return None,
        },
    })
}

/// Where a captured `.dds` keeps how many sizes the game has the texture in: the
/// first word the format sets aside, 0 when it was not known.
const LEVELS: usize = 32;

/// The ID and the `.dds` file of a texture's first level, `data` being its rows
/// `pitch` bytes apart. None for a format that cannot be written.
fn dds(width: u32, height: u32, d3d: u32, levels: u32, pitch: usize, data: &[u8]) -> Option<(u32, Vec<u8>)> {
    let format = format(d3d)?;
    let (row, rows) = if format.block == 0 {
        (width * format.bits / 8, height)
    } else {
        (width.div_ceil(4).max(1) * format.block, height.div_ceil(4).max(1))
    };
    let (row, rows) = (row as usize, rows as usize);
    // what gMod hashes, however the rows are padded
    let hashed = data.get(..(format.bits * width * height / 8) as usize)?;
    if row > pitch || pitch * rows > data.len() {
        return None;
    }
    let mut header = [0u32; 31];
    header[0] = 124;
    header[1] = 0x1007 | if format.block == 0 { 0x8 } else { 0x8_0000 };
    header[2] = height;
    header[3] = width;
    header[4] = if format.block == 0 { row as u32 } else { (row * rows) as u32 };
    header[LEVELS / 4 - 1] = levels;
    header[18] = 32;
    header[19] = format.flags;
    header[20] = format.fourcc;
    header[21] = if format.block == 0 { format.bits } else { 0 };
    header[22..26].copy_from_slice(&format.masks);
    header[26] = 0x1000;
    let mut file = b"DDS ".to_vec();
    file.extend(header.iter().flat_map(|word| word.to_le_bytes()));
    for line in data.chunks(pitch).take(rows) {
        file.extend_from_slice(&line[..row]);
    }
    Some((id(hashed), file))
}

fn recorded(file: &[u8]) -> u32 {
    file.get(LEVELS..LEVELS + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Whether SplinterAPI says how many sizes a texture has.
pub static KNOWS_LEVELS: AtomicBool = AtomicBool::new(false);

pub unsafe extern "system" fn map_opened(name: *const u16, len: usize, mission: u8) {
    let name = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
    let Some(map) = name.strip_suffix(".scl") else { return };
    state().map = if mission != 0 { map.to_string() } else { String::new() };
}

pub unsafe extern "system" fn texture(info: *const TextureInfo) {
    let mut state = state();
    let Some(files) = FILES.get() else { return };
    let Some(info) = info.as_ref() else {
        if state.saved + state.present + state.unknown > 0 {
            log(&format!(
                "captured {}: {} textures saved, {} already there, {} of a format that cannot be saved",
                state.map, state.saved, state.present, state.unknown
            ));
        }
        (state.saved, state.present, state.unknown) = (0, 0, 0);
        return;
    };
    if state.map.is_empty() {
        return;
    }
    let data = std::slice::from_raw_parts(info.data, info.pitch as usize * info.rows as usize);
    let levels = if KNOWS_LEVELS.load(Relaxed) { info.levels } else { 0 };
    let Some((id, file)) = dds(info.width, info.height, info.format, levels, info.pitch as usize, data) else {
        state.unknown += 1;
        return;
    };
    let folder = files.folder().join("HDTextures").join("captured").join(&state.map);
    let path = folder.join(format!("0x{id:08X}.dds"));
    // written again to record a count that an earlier capture did not have, or
    // had lower: the same picture can be loaded twice
    if std::fs::read(&path).is_ok_and(|old| recorded(&old) >= levels) {
        state.present += 1;
    } else if std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, file)).is_ok() {
        state.saved += 1;
    } else {
        log(&format!("cannot write {}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::{dds, id};

    #[test]
    fn the_id_is_a_crc_32_without_the_last_inversion() {
        assert_eq!(id(b"123456789"), !0xCBF4_3926);
    }

    #[test]
    fn writes_rows_without_their_padding() {
        // 2x2 A8R8G8B8 with 4 bytes of padding after each row
        let data: Vec<u8> = (0..24).collect();
        let (got, file) = dds(2, 2, 21, 1, 12, &data).unwrap();
        assert_eq!(got, id(&data[..16]), "gMod hashes on through the padding");
        assert_eq!(&file[..4], b"DDS ");
        assert_eq!(file.len(), 128 + 16);
        assert_eq!(&file[128..], [&data[0..8], &data[12..20]].concat());
    }

    #[test]
    fn a_compressed_texture_is_its_blocks() {
        let dxt1 = u32::from_le_bytes(*b"DXT1");
        let (got, file) = dds(8, 8, dxt1, 4, 16, &[7; 32]).unwrap();
        assert_eq!((got, file.len()), (id(&[7; 32]), 128 + 32));
        assert_eq!(&file[84..88], b"DXT1");
        assert!(dds(8, 8, 999, 1, 16, &[0; 32]).is_none());
        assert_eq!(super::recorded(&file), 4);
    }
}
