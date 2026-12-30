r"""Makes a texture pack out of textures HDTextures has captured, by enlarging
them with Real-ESRGAN:

    python upscale-pack.py System\scripts\HDTextures\captured\05_displace01 ^
        -o System\scripts\HDTextures\packs\05_displace01\upscaled.zip

The upscaler (realesrgan-ncnn-vulkan, BSD 3-Clause, needs a graphics card with
Vulkan) is downloaded on the first run, next to this file. Needs Pillow:
pip install pillow
"""

import argparse
import hashlib
import io
import struct
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from collections import Counter
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageStat

URL = "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip"
SHA256 = "abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d"
MODEL = "realesrgan-x4plus"
SCALE = 4
# pixels of the texture's other side put around it, so that tiles still meet
BORDER = 16
SMALLEST = 32
# The game's artwork. Its other formats hold lighting tables, fonts, effects and
# interface images, and replacing those breaks the lighting.
ARTWORK = (b"DXT1", b"DXT3")
# Chaos Theory's textures that look like artwork but light the scene: replacing
# them changes the lighting.
LIGHTING = {
    "24CED59D",  # a dark cloud: without it Lighthouse's cliff goes darker
}


def skip_list(path):
    """Hashes, one a line, with anything after a # left out."""
    lines = Path(path).read_text().splitlines() if path else []
    return {line.split("#")[0].strip().upper().removeprefix("0X") for line in lines} - {""}


def shape_map(image):
    """Whether it describes surface shape: mostly pointing straight out, which
    is stored as half red, half green and full blue."""
    red, green, blue = ImageStat.Stat(image.convert("RGB")).median
    return abs(red - 128) < 40 and abs(green - 128) < 40 and blue > 200


def why_not(path, image, skip):
    """Why a captured texture is left as the game has it, or None."""
    name = path.stem.upper().removeprefix("0X")
    if name in skip:
        return "listed to leave out"
    if name in LIGHTING:
        return "known to light the scene"
    if path.read_bytes()[84:88] not in ARTWORK:
        return "not artwork (lighting, effects, interface)"
    if image is None:
        return "cannot be read"
    if min(image.size) < SMALLEST:
        return f"smaller than {SMALLEST} pixels"
    if shape_map(image):
        return "surface shape"
    if all(high - low < 8 for low, high in image.getextrema()):
        return "one plain colour"
    return None


def load(path):
    try:
        with Image.open(path) as image:
            return image.convert("RGBA")
    except Exception:
        return None


def see_through(image):
    return image.getchannel("A").getextrema()[0] < 255


def memory(size, alpha):
    """Bytes a texture takes, with its smaller versions."""
    return size[0] * size[1] * (2 if alpha else 1) // 2 * 4 // 3


def plan(sizes, largest, limit):
    """The size each texture is enlarged to, and how many were made smaller than
    that to fit. `sizes` maps a name to (size, has alpha). A texture that does
    not fit even at its own size is missing from the result."""
    out = {}
    for name, (size, _) in sizes.items():
        scale = max(1.0, min(SCALE, largest / max(size)))
        out[name] = (round(size[0] * scale), round(size[1] * scale))
    total = sum(memory(out[name], alpha) for name, (_, alpha) in sizes.items())
    reduced = set()
    while total > limit:
        shrinkable = [n for n in out if out[n][0] >= 2 * sizes[n][0][0] and out[n][1] >= 2 * sizes[n][0][1]]
        if shrinkable:
            name = max(shrinkable, key=lambda n: (memory(out[n], sizes[n][1]), n))
            total -= memory(out[name], sizes[name][1])
            out[name] = (out[name][0] // 2, out[name][1] // 2)
            total += memory(out[name], sizes[name][1])
            reduced.add(name)
        else:
            name = max(out, key=lambda n: (memory(out[n], sizes[n][1]), n))
            total -= memory(out.pop(name), sizes[name][1])
            reduced.discard(name)
    return out, len(reduced)


def wrapped(image):
    """The image with BORDER pixels of its repetition around it."""
    width, height = image.size
    canvas = Image.new(image.mode, (width + 2 * BORDER, height + 2 * BORDER))
    for x in range(-((BORDER + width - 1) // width), (BORDER + width - 1) // width + 1):
        for y in range(-((BORDER + height - 1) // height), (BORDER + height - 1) // height + 1):
            canvas.paste(image, (BORDER + x * width, BORDER + y * height))
    return canvas


def unwrapped(image, original, size):
    """Cuts the border off an enlarged wrapped image and gives it `size`."""
    sx = image.width / (original[0] + 2 * BORDER)
    sy = image.height / (original[1] + 2 * BORDER)
    box = (round(BORDER * sx), round(BORDER * sy), round((BORDER + original[0]) * sx), round((BORDER + original[1]) * sy))
    return image.resize(size, Image.LANCZOS, box=box)


def same_colour(big, original):
    """Gives an enlarged image the original's colour and brightness from place
    to place. The upscaler smooths grain away, and with it some of the light."""
    difference = ImageChops.subtract(original, big.resize(original.size, Image.BOX), offset=128)
    return ImageChops.add(big, difference.resize(big.size, Image.BILINEAR), offset=-128)


def resized(image, size, filter):
    """Resizes each channel by itself. Pillow would otherwise lose the colour
    under see-through pixels, which the game may use: alpha is not always
    transparency."""
    return Image.merge(image.mode, [channel.resize(size, filter) for channel in image.split()])


def game_levels(path):
    """How many sizes the game has a captured texture in, or 0 when the capture
    did not record it."""
    return struct.unpack_from("<I", path.read_bytes(), 32)[0]


def smallest_in_game(size, levels):
    """The smallest size the game has a texture of `size` in, or 1x1 when that
    was not recorded."""
    if not levels:
        return (1, 1)
    return (max(1, size[0] >> levels - 1), max(1, size[1] >> levels - 1))


def dds(image, alpha, smallest=(1, 1)):
    """A compressed .dds with its smaller versions, none smaller than
    `smallest`: further off the game would draw one of them where it has nothing
    that small itself, and the picture turns to mush."""
    kind = "DXT5" if alpha else "DXT1"
    image = image if alpha else image.convert("RGB").convert("RGBA")
    levels = []
    size = image.size
    while True:
        level = image if size == image.size else resized(image, size, Image.BOX)
        # compression works on 4x4 blocks
        blocks = Image.new("RGBA", ((size[0] + 3) // 4 * 4, (size[1] + 3) // 4 * 4))
        for x in range(0, blocks.width, size[0]):
            for y in range(0, blocks.height, size[1]):
                blocks.paste(level, (x, y))
        out = io.BytesIO()
        blocks.save(out, "DDS", pixel_format=kind)
        levels.append(out.getvalue())
        if size[0] <= smallest[0] or size[1] <= smallest[1]:
            break
        size = (max(1, size[0] // 2), max(1, size[1] // 2))
    header = bytearray(levels[0][:128])
    flags = struct.unpack_from("<I", header, 8)[0] | 0x20000  # has mipmaps
    struct.pack_into("<I", header, 8, flags)
    struct.pack_into("<II", header, 12, image.height, image.width)
    struct.pack_into("<I", header, 28, len(levels))
    # complex, texture, mipmap
    struct.pack_into("<I", header, 108, 0x401008 if len(levels) > 1 else 0x1000)
    return bytes(header) + b"".join(level[128:] for level in levels)


def upscaler():
    """The Real-ESRGAN program, downloaded the first time."""
    folder = Path(__file__).resolve().parent / "realesrgan"
    program = folder / "realesrgan-ncnn-vulkan.exe"
    if not program.exists():
        print(f"downloading {URL}")
        with urllib.request.urlopen(URL) as response:
            data = response.read()
        if hashlib.sha256(data).hexdigest() != SHA256:
            raise SystemExit("The download does not match the expected hash.")
        zipfile.ZipFile(io.BytesIO(data)).extractall(folder)
    return program


def enlarge(source, target):
    """Enlarges every .png in `source` into `target`."""
    program = upscaler()
    subprocess.run([str(program), "-i", str(source), "-o", str(target), "-n", MODEL, "-f", "png"],
                   cwd=program.parent, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def sheets(path, pairs):
    """Before and after, side by side, 40 textures a sheet."""
    for page in range((len(pairs) + 39) // 40):
        sheet = Image.new("RGB", (4 * 530, 10 * 275), (90, 0, 90))
        draw = ImageDraw.Draw(sheet)
        for i, (name, before, after) in enumerate(pairs[page * 40:(page + 1) * 40]):
            x, y = i % 4 * 530, i // 4 * 275
            for k, image in enumerate((before, after)):
                sheet.paste(image.convert("RGB").resize((256, 256), Image.NEAREST if k == 0 else Image.LANCZOS), (x + k * 260, y))
            draw.text((x + 2, y + 260), name, fill="white")
        sheet.save(path.with_name(f"{path.stem}-{page + 1}.png"))


def build(folder, target, skip, largest, limit, enlarge=enlarge, sheet=None):
    """Writes the pack and returns what went in and what was left out."""
    files = sorted(Path(folder).glob("*.dds"))
    if not files:
        raise SystemExit(f"no captured textures in {folder}")
    left_out = Counter()
    images, sizes, smallest = {}, {}, {}
    for file in files:
        image = load(file)
        reason = why_not(file, image, skip)
        if reason:
            left_out[reason] += 1
        else:
            images[file.stem] = image
            smallest[file.stem] = smallest_in_game(image.size, game_levels(file))
            sizes[file.stem] = (image.size, see_through(image))
    out, reduced = plan(sizes, largest, limit)
    if len(out) < len(sizes):
        left_out["over the memory limit"] = len(sizes) - len(out)

    with tempfile.TemporaryDirectory() as work:
        source, result = Path(work, "in"), Path(work, "out")
        source.mkdir()
        result.mkdir()
        for name in out:
            wrapped(images[name].convert("RGB")).save(source / f"{name}.png")
        enlarge(source, result)

        target = Path(target)
        target.parent.mkdir(parents=True, exist_ok=True)
        pairs = []
        with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as pack:
            lines = []
            for name, size in out.items():
                original, alpha = images[name], sizes[name][1]
                with Image.open(result / f"{name}.png") as big:
                    big = same_colour(big.convert("RGB"), wrapped(original.convert("RGB")))
                image = unwrapped(big, original.size, size).convert("RGBA")
                if alpha:
                    # the upscaler sees colour only
                    mask = wrapped(original.getchannel("A"))
                    mask = mask.resize((mask.width * SCALE, mask.height * SCALE), Image.LANCZOS)
                    image.putalpha(unwrapped(mask, original.size, size))
                pack.writestr(f"{name}.dds", dds(image, alpha, smallest[name]))
                lines.append(f"{name}|{name}.dds\r\n")
                if sheet:
                    pairs.append((name, original, image.copy() if max(size) <= 512 else resized(image, (512, 512), Image.LANCZOS)))
            pack.writestr("texmod.def", "".join(lines))
    if sheet:
        sheets(Path(sheet), pairs)
    used = sum(memory(size, sizes[name][1]) for name, size in out.items())
    return {"in": len(out), "reduced": reduced, "left out": dict(left_out), "bytes": used}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", help="a map's folder in HDTextures\\captured")
    parser.add_argument("-o", "--out", required=True, help="the pack to write")
    parser.add_argument("--skip", help="file of hashes to leave out, one a line")
    parser.add_argument("--size", type=int, default=2048, help="largest width or height (default 2048)")
    parser.add_argument("--limit", type=int, default=400, help="most memory the textures may take, in MB (default 400)")
    parser.add_argument("--sheet", help="also write before-and-after pictures, named after this .png")
    args = parser.parse_args()
    done = build(args.folder, args.out, skip_list(args.skip), args.size, args.limit << 20, sheet=args.sheet)
    print(f"{args.out}: {done['in']} textures, {done['bytes'] >> 20} MB of memory")
    if done["reduced"]:
        print(f"{done['reduced']} made smaller to stay within {args.limit} MB")
    for reason, count in done["left out"].items():
        print(f"{count} left out: {reason}")


if __name__ == "__main__":
    sys.exit(main())
