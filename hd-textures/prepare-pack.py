r"""Turns TexMod/uMod texture packs (.tpf, or .zip) into packs the 32-bit game has room for.

    python prepare-pack.py -o <game>\System\scripts\HDTextures\packs 1.tpf 2.tpf

Each becomes a .zip with no texture longer than --size on a side, without the
textures named in --skip. Needs only Python, and Pillow (pip install pillow) for
a texture that is too large and has no smaller levels of its own.
"""
import argparse
import io
import struct
import sys
import zipfile
from pathlib import Path

# every .tpf is a zip with this password, its bytes then XORed
PASSWORD = bytes([0x73,0x2A,0x63,0x7D,0x5F,0x0A,0xA6,0xBD,0x7D,0x65,0x7E,0x67,0x61,0x2A,0x7F,0x7F,0x74,0x61,0x67,0x5B,0x60,0x70,0x45,0x74,0x5C,0x22,0x74,0x5D,0x6E,0x6A,0x73,0x41,0x77,0x6E,0x46,0x47,0x77,0x49,0x0C,0x4B,0x46,0x6F])


def open_tpf(path):
    data = path.read_bytes()
    whole = len(data) // 4 * 4
    key = int.from_bytes(b"\xa4\x3f" * (whole // 2), "little")
    plain = bytearray((int.from_bytes(data[:whole], "little") ^ key).to_bytes(whole, "little"))
    plain += bytes(b ^ 0xA4 for b in data[whole:])
    # what follows the last zero byte is not part of the zip
    end = plain.rfind(0)
    plain[end + 1:] = bytes(len(plain) - end - 1)
    archive = zipfile.ZipFile(io.BytesIO(bytes(plain)))
    archive.setpassword(PASSWORD)
    return archive


def level_bytes(width, height):
    return max(1, (width + 3) // 4) * max(1, (height + 3) // 4) * 16


def shrink(data, size):
    """A DXT5 .dds no longer than size on a side. Anything else is left alone."""
    if data[:4] != b"DDS " or data[84:88] != b"DXT5":
        return data
    height, width = struct.unpack_from("<II", data, 12)
    mips = struct.unpack_from("<I", data, 28)[0] or 1
    skipped, offset = 0, 128
    while max(width, height) > size and mips - skipped > 1:
        offset += level_bytes(width, height)
        width, height = max(1, width // 2), max(1, height // 2)
        skipped += 1
    if skipped:
        header = bytearray(data[:128])
        struct.pack_into("<III", header, 12, height, width, level_bytes(width, height))
        struct.pack_into("<I", header, 28, mips - skipped)
        data = bytes(header) + data[offset:]
    if max(width, height) <= size:
        return data
    try:
        from PIL import Image
    except ImportError:
        sys.exit("A texture has to be resized, which needs Pillow: pip install pillow")
    image = Image.open(io.BytesIO(data)).convert("RGBA")
    scale = size / max(width, height)
    image = image.resize((int(width * scale), int(height * scale)), Image.LANCZOS)
    levels = []
    while True:
        saved = io.BytesIO()
        image.save(saved, "DDS", pixel_format="DXT5")
        levels.append(saved.getvalue())
        if min(image.size) <= 4:
            break
        image = image.resize((image.width // 2, image.height // 2), Image.LANCZOS)
    header = bytearray(levels[0][:128])
    struct.pack_into("<I", header, 8, struct.unpack_from("<I", header, 8)[0] | 0x20000)
    struct.pack_into("<I", header, 28, len(levels))
    struct.pack_into("<I", header, 108, 0x401008)
    return bytes(header) + b"".join(level[128:] for level in levels)


def skip_list(path):
    """Texture hashes, one to a line, with # starting a comment."""
    if path is None:
        return set()
    lines = (line.split("#")[0].strip() for line in path.read_text().splitlines())
    return {line.upper().removeprefix("0X") for line in lines if line}


def entries(source):
    """The pack, its (hash, file name) pairs and whether a texmod.def lists them."""
    archive = open_tpf(source) if source.suffix.lower() == ".tpf" else zipfile.ZipFile(source)
    if "texmod.def" in archive.namelist():
        lines = (line.partition("|") for line in archive.read("texmod.def").decode("latin1").splitlines())
        return archive, [(hash_.strip(), name.strip()) for hash_, _, name in lines if name], True
    # without one, the hash ends each file's name: ..._T_0X1234ABCD.dds
    return archive, [(Path(name).stem.split("_")[-1], name) for name in archive.namelist() if not name.endswith("/")], False


def convert(source, target, size, skip):
    archive, listed, defined = entries(source)
    kept, dropped = [], set()
    for hash_, name in listed:
        if hash_.upper().removeprefix("0X") in skip:
            dropped.add(name)
        else:
            kept.append((hash_, name))
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as out:
        for name in dict.fromkeys(name for _, name in kept):
            out.writestr(name, shrink(archive.read(name), size))
        if defined:
            out.writestr("texmod.def", "".join(f"{hash_}|{name}\r\n" for hash_, name in kept))
    print(f"{source.name} -> {target}: {len(kept)} textures, {len(dropped)} left out")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("packs", nargs="+", type=Path, help=".tpf or .zip files")
    parser.add_argument("-o", "--out", type=Path, required=True, help="folder for the prepared packs")
    parser.add_argument("--size", type=int, default=2048, help="longest side allowed (default 2048)")
    parser.add_argument("--skip", type=Path, help="file of texture hashes to leave as the game has them")
    parser.add_argument("--prefix", default="", help="put before each pack's name, such as mission1-")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    skip = skip_list(args.skip)
    for source in args.packs:
        convert(source, args.out / f"{args.prefix}{source.stem}.zip", args.size, skip)


if __name__ == "__main__":
    main()
