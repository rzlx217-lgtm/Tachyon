"""Bake the item icons, emblem and block art for Quantum Voyages.

Run with Pillow. No resource pack, game assets or installed fonts are read.
Blocks live in quantum_blocks.py.
"""

from math import cos, sin, sqrt
from pathlib import Path

from PIL import Image, ImageDraw

import quantum_blocks

PACK = Path(__file__).resolve().parents[1] / "content/_create_addons/create_quantum"
OUT = PACK / "assets/create_quantum/textures"
DARK = (23, 26, 29)
STEEL = (115, 122, 126)
PALE = (202, 201, 193)
WHITE = (240, 238, 228)
AMBER = (229, 167, 84)
CYAN = (92, 214, 232)


def tint(color, shift):
    return tuple(max(0, min(255, round(channel + shift))) for channel in color)


def store(im, path):
    out = OUT / (path + ".png")
    out.parent.mkdir(exist_ok=True, parents=True)
    im.save(out, optimize=True)


def instruments():
    for name, charged in (("quantum_cell", False), ("charged_cell", True)):
        im = Image.new("RGBA", (64, 64))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((16, 6, 48, 59), 6, DARK)
        d.rectangle((23, 2, 40, 8), STEEL, outline=DARK, width=2)
        d.line((26, 4, 36, 4), PALE, 2)
        for x in range(18, 47):
            d.line((x, 10, x, 54), tint((126, 129, 130), 82 * cos((x - 27) / 6)))
        for y in (8, 49):
            d.rectangle((15, y, 49, y + 7), DARK)
            d.line((18, y + 1, 46, y + 1), STEEL, 2)
            d.line((18, y + 4, 46, y + 4), tint(DARK, 24))
        d.rounded_rectangle((23, 17, 40, 47), 3, fill=DARK, outline=STEEL)
        for y in range(20, 45, 6):
            d.rectangle((27, y, 36, y + 3), fill=CYAN if charged else (65, 71, 75))
            d.line((28, y, 35, y), (228, 253, 255) if charged else STEEL)
        im = im.rotate(-26, resample=Image.Resampling.BICUBIC)
        store(im, "item/" + name)
    for moon in (True, False):
        im = Image.new("RGBA", (64, 64))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((3, 7, 60, 56), 5, fill=(96, 102, 105), outline=DARK, width=2)
        d.rounded_rectangle((5, 9, 58, 54), 4, outline=PALE)
        d.rectangle((9, 12, 53, 46), (10, 16, 20), outline=DARK)
        for x in range(14, 54, 6):
            d.line((x, 13, x, 45), (34, 44, 49))
        for y in range(17, 45, 6):
            d.line((10, y, 52, y), (34, 44, 49))
        if moon:
            for y in range(-13, 14):
                for x in range(-13, 14):
                    if x * x + y * y > 165:
                        continue
                    z = sqrt(165 - x * x - y * y)
                    b = max(0, (-0.8 * x + 0.46 * z - 0.36 * y) / 13)
                    im.putpixel((31 + x, 29 + y), tint((32, 36, 38), 175 * b**0.55 + 8 * sin(x * y)))
            d.arc((18, 16, 44, 42), 105, 302, WHITE, 2)
        else:
            for x, y, r in ((18, 35, 3), (26, 29, 5), (41, 22, 6), (32, 39, 2), (45, 33, 3), (18, 20, 2)):
                d.polygon(
                    [(x - r, y), (x - 2, y - r), (x + r, y - 1), (x + 2, y + r), (x - r, y + 2)],
                    STEEL,
                    outline=PALE,
                )
            d.arc((11, 15, 84, 62), 181, 235, AMBER, 2)
        d.line((11, 51, 26, 51), DARK, 2)
        d.line((43, 51, 51, 51), AMBER, 3)
        store(
            im.rotate(-10, resample=Image.Resampling.BICUBIC),
            "item/" + ("lunar_chart" if moon else "belt_chart"),
        )
    im = Image.new("RGBA", (64, 64))
    d = ImageDraw.Draw(im)
    d.polygon([(4, 31), (35, 10), (54, 15), (61, 31), (26, 54), (2, 46)], (85, 79, 68), outline=DARK, width=2)
    d.polygon([(6, 31), (36, 12), (53, 16), (24, 37)], (214, 200, 173), outline=WHITE, width=2)
    d.polygon([(24, 38), (53, 18), (58, 30), (26, 51)], (152, 139, 116))
    d.line((27, 38, 55, 19), WHITE, 2)
    for x in (15, 21, 27):
        d.line((x, 29, x + 16, 18), tint(PALE, -26), 1)
    store(im, "item/stellar_ingot")


def crystal():
    im = Image.new("RGBA", (64, 64))
    d = ImageDraw.Draw(im)
    d.ellipse((5, 5, 58, 58), outline=(30, 105, 136), width=2)
    d.arc((1, 18, 62, 45), 170, 338, (107, 248, 255), 2)
    d.polygon([(37, 2), (53, 22), (43, 48), (22, 62), (11, 39), (18, 16)], (21, 68, 106), WHITE)
    d.polygon([(37, 4), (38, 25), (14, 39), (20, 17)], (98, 240, 248))
    d.polygon([(38, 25), (51, 22), (23, 59)], (38, 156, 202))
    d.line((20, 17, 37, 5, 38, 25, 15, 39), WHITE, 2)
    d.arc((1, 18, 62, 45), 350, 170, AMBER, 2)
    store(im, "item/accelerated_crystal")


def emblem():
    im = Image.new("RGB", (128, 128), DARK)
    d = ImageDraw.Draw(im)
    d.ellipse((12, 12, 115, 115), outline=STEEL, width=2)
    d.arc((12, 12, 115, 115), 202, 338, PALE, width=3)
    d.polygon([(64, 17), (87, 89), (64, 76), (41, 89)], PALE)
    d.polygon([(64, 17), (64, 76), (87, 89)], STEEL)
    d.ellipse((58, 42, 70, 54), DARK)
    d.polygon([(56, 84), (72, 84), (64, 107)], AMBER)
    d.arc((2, 42, 126, 94), 15, 165, WHITE, width=4)
    im.save(PACK / "icon.png", optimize=True)


if __name__ == "__main__":
    instruments()
    crystal()
    emblem()
    quantum_blocks.bake()
