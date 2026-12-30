"""python -m unittest discover hd-textures (needs Pillow, not the upscaler)."""

import importlib.util
import io
import struct
import tempfile
import unittest
import zipfile
from pathlib import Path

from PIL import Image, ImageStat

spec = importlib.util.spec_from_file_location("upscale_pack", Path(__file__).with_name("upscale-pack.py"))
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


def plain_resize(source, target):
    for file in Path(source).glob("*.png"):
        with Image.open(file) as image:
            image.resize((image.width * 4, image.height * 4), Image.BICUBIC).save(Path(target) / file.name)


def darkening_resize(source, target):
    for file in Path(source).glob("*.png"):
        with Image.open(file) as image:
            image.point(lambda v: v * 7 // 10).resize((image.width * 4, image.height * 4)).save(Path(target) / file.name)


def noise(size=64):
    return Image.effect_noise((size, size), 80).convert("RGBA")


class Pack(unittest.TestCase):
    def build(self, textures, limit=1 << 30, skip=(), enlarge=plain_resize):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        folder = Path(work.name, "captured")
        folder.mkdir()
        for name, image in textures.items():
            # as captured: compressed, unless it came with no kind
            kind = image.info.get("kind", "DXT1")
            path = folder / f"{name}.dds"
            image.save(path, **({"pixel_format": kind} if kind else {}))
            # where capture records how many sizes the game has
            data = bytearray(path.read_bytes())
            struct.pack_into("<I", data, 32, image.info.get("levels", 0))
            path.write_bytes(data)
        target = Path(work.name, "packs", "a.zip")
        done = tool.build(folder, target, set(skip), 2048, limit, enlarge=enlarge)
        return done, zipfile.ZipFile(target)

    def test_a_pack_has_enlarged_textures_with_their_smaller_versions(self):
        done, pack = self.build({"0x00000001": noise(), "0x00000002": noise(8), "0x00000003": noise()},
                                skip={"00000003"})
        self.assertEqual(done["in"], 1)
        self.assertEqual(done["left out"], {"smaller than 32 pixels": 1, "listed to leave out": 1})
        self.assertEqual(pack.read("texmod.def"), b"0x00000001|0x00000001.dds\r\n")
        data = pack.read("0x00000001.dds")
        self.assertEqual(struct.unpack_from("<II", data, 12), (256, 256))
        self.assertEqual(struct.unpack_from("<I", data, 28)[0], 9)
        # DXT1: half a byte a pixel, and no level under one 4x4 block
        self.assertEqual(len(data), 128 + sum(max(1, s // 4) ** 2 * 8 for s in (256, 128, 64, 32, 16, 8, 4, 2, 1)))

    def test_no_version_is_smaller_than_the_games_own(self):
        for levels, expected in ((1, [256, 128, 64]), (2, [256, 128, 64, 32]), (7, [256, 128, 64, 32, 16, 8, 4, 2, 1])):
            texture = noise()
            texture.info["levels"] = levels
            _, pack = self.build({"0x00000001": texture})
            data = pack.read("0x00000001.dds")
            self.assertEqual(struct.unpack_from("<I", data, 28)[0], len(expected), levels)
            self.assertEqual(len(data), 128 + sum(max(1, s // 4) ** 2 * 8 for s in expected), levels)

    def test_see_through_parts_stay_see_through(self):
        fence = noise()
        fence.info["kind"] = "DXT3"
        fence.paste((0, 0, 0, 0), (0, 0, 32, 64))
        _, pack = self.build({"0x00000001": fence})
        with Image.open(io.BytesIO(pack.read("0x00000001.dds"))) as image:
            alpha = image.convert("RGBA").getchannel("A")
        self.assertEqual((alpha.getpixel((64, 128)), alpha.getpixel((192, 128))), (0, 255))

    def test_colour_under_see_through_pixels_is_kept_at_every_distance(self):
        wall = Image.new("RGBA", (64, 64), (200, 100, 40, 0))
        wall.paste((40, 100, 200, 0), (0, 0, 32, 64))
        wall.info["kind"] = "DXT3"
        _, pack = self.build({"0x00000001": wall})
        data = pack.read("0x00000001.dds")
        with Image.open(io.BytesIO(data)) as image:
            self.assertGreater(image.convert("RGBA").getpixel((200, 128))[0], 180)
        # the last level is one 4x4 block: swap it in as a whole 4x4 file
        header = bytearray(data[:128])
        struct.pack_into("<II", header, 12, 4, 4)
        struct.pack_into("<I", header, 28, 1)
        with Image.open(io.BytesIO(bytes(header) + data[-16:])) as last:
            self.assertGreater(sum(last.convert("RGB").getpixel((0, 0))), 150)

    def test_a_surface_shape_map_is_left_out(self):
        shape = Image.merge("RGBA", (Image.effect_noise((64, 64), 10), Image.effect_noise((64, 64), 10),
                                     Image.new("L", (64, 64), 250), Image.new("L", (64, 64), 255)))
        done, pack = self.build({"0x00000001": shape})
        self.assertEqual(done["left out"], {"surface shape": 1})
        self.assertEqual(pack.namelist(), ["texmod.def"])

    def test_brightness_is_kept_when_the_upscaler_darkens(self):
        wall = noise()
        _, pack = self.build({"0x00000001": wall}, enlarge=darkening_resize)
        with Image.open(io.BytesIO(pack.read("0x00000001.dds"))) as image:
            got = ImageStat.Stat(image.convert("L")).mean[0]
        self.assertAlmostEqual(got, ImageStat.Stat(wall.convert("L")).mean[0], delta=6)

    def test_a_known_lighting_texture_is_left_out(self):
        done, _ = self.build({"0x24CED59D": noise()})
        self.assertEqual(done["left out"], {"known to light the scene": 1})

    def test_only_artwork_is_enlarged(self):
        table, effect = noise(), noise()
        table.info["kind"], effect.info["kind"] = None, "DXT5"
        done, pack = self.build({"0x00000001": table, "0x00000002": effect})
        self.assertEqual(done["left out"], {"not artwork (lighting, effects, interface)": 2})

    def test_the_largest_are_made_smaller_to_fit(self):
        limit = 200_000
        done, pack = self.build({"0x00000001": noise(256), "0x00000002": noise(64)}, limit=limit)
        self.assertEqual((done["in"], done["reduced"]), (2, 1))
        self.assertLessEqual(done["bytes"], limit)
        self.assertEqual(struct.unpack_from("<II", pack.read("0x00000002.dds"), 12), (256, 256))


if __name__ == "__main__":
    unittest.main()
