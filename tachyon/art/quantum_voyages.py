"""Bake the 64 px metalwork, geology, equipment and block models for Quantum Voyages.

Run with Pillow. No resource pack, game assets or installed fonts are read.
"""

import json
from math import cos, exp, sin, sqrt, tau
from pathlib import Path
from random import Random

from PIL import Image, ImageDraw

PACK = Path(__file__).resolve().parents[1] / "content/_create_addons/create_quantum"
ASSET = PACK / "assets/create_quantum"
OUT = ASSET / "textures"
DARK = (23, 26, 29)
STEEL = (115, 122, 126)
PALE = (202, 201, 193)
WHITE = (240, 238, 228)
AMBER = (229, 167, 84)
STAGES = ("empty", "one", "two", "three", "full")


def tint(color, shift):
    return tuple(max(0, min(255, round(channel + shift))) for channel in color)


def store(im, path):
    out = OUT / (path + ".png")
    out.parent.mkdir(exist_ok=True, parents=True)
    im.save(out, optimize=True)


def metal(base, *, rolled=False, seed=23):
    """Anodised or ceramic stock. Long tool marks follow the rolling direction."""
    im = Image.new("RGB", (64, 64))
    rnd = Random(seed)
    for y in range(64):
        tool = rnd.gauss(0, 1.7)
        for x in range(64):
            light = -0.16 * y + 4 * sin(0.12 * x + y * 0.03)
            if rolled:
                light += 21 * cos((x - 23) / 15) - 42 * ((x - 32) / 32) ** 6
                light += 12 * exp(-(((x - 18) / 5) ** 2))
            im.putpixel((x, y), tint(base, light + tool + rnd.gauss(0, 3.2)))
    return im, ImageDraw.Draw(im)


def trim(d, box, base, depth=1):
    x, y, u, v = box
    d.line([(x, v), (x, y), (u, y)], tint(base, 46 * depth))
    d.line([(x, v), (u, v), (u, y)], tint(base, -55 * depth))


def bolt(d, x, y, size=2):
    d.ellipse((x - size, y - size, x + size, y + size + 1), fill=WHITE)
    d.ellipse((x - size, y - size, x + size, y + size), fill=DARK)
    if size > 1:
        d.ellipse((x - 1, y - 1, x + 1, y + 1), fill=STEEL)
        d.line((x - 1, y + 1, x + 1, y - 1), fill=tint(DARK, 16))


def screws(d, xy=(5, 58), size=2):
    for x in xy:
        for y in xy:
            bolt(d, x, y, size)


def grille(d, x, y, width, rows, pitch=4):
    for row in range(rows):
        top = y + row * pitch
        d.line((x, top, x + width, top), (11, 13, 14), width=2)
        d.line((x + 1, top + 2, x + width - 1, top + 2), (136, 143, 145))


def plate(d, x, y, pale=False):
    """Laser-etched serial plate and registration bars."""
    fg, bg = (DARK, PALE) if pale else (PALE, DARK)
    d.rounded_rectangle((x, y, x + 17, y + 7), 1, bg)
    for col in (2, 4, 5, 8, 10, 12, 13, 15):
        d.line((x + col, y + 1, x + col, y + 4), fg)
    d.line((x + 2, y + 6, x + 7, y + 6), fg)
    d.line((x + 11, y + 6, x + 14, y + 6), fg)


def flange(d, x, y, radius, fan=False):
    for r, col in [
        (radius, DARK),
        (radius - 1, (179, 182, 180)),
        (radius - 2, STEEL),
        (radius - 3, (69, 74, 77)),
        (radius - 5, DARK),
        (radius - 6, (7, 10, 13)),
    ]:
        d.ellipse((x - r, y - r, x + r, y + r), fill=col)
    for i in range(8):
        a = tau * (i + 0.5) / 8
        bolt(d, x + round((radius - 3) * cos(a)), y + round((radius - 3) * sin(a)), 1)
    if fan:
        for i in range(11):
            a = i * tau / 11

            def line(r, t):
                return (round(x + r * cos(a + t)), round(y + r * sin(a + t)))

            d.polygon(
                [line(4, 0), line(radius - 7, 0.18), line(radius - 8, 0.54), line(4, 0.28)], fill=(71, 80, 83)
            )
            d.line([line(4, 0), line(radius - 7, 0.18)], fill=STEEL)
        d.ellipse((x - 5, y - 5, x + 5, y + 5), STEEL, DARK)
        d.ellipse((x - 3, y - 3, x + 3, y + 3), DARK)
    else:
        d.rectangle((x - 11, y - 11, x + 11, y + 11), (68, 73, 76))
        trim(d, (x - 11, y - 11, x + 11, y + 11), STEEL)
        d.rectangle((x - 8, y - 8, x + 8, y + 8), DARK)
        trim(d, (x - 9, y - 9, x + 9, y + 9), STEEL, -1)


def machines():
    im, d = metal(STEEL)
    trim(d, (0, 0, 63, 63), STEEL)
    flange(d, 32, 32, 26)
    screws(d)
    store(im, "block/coupling")
    for machine in ("quantum_drive", "quantum_motor"):
        drive = machine == "quantum_drive"
        for n, stage in enumerate(STAGES):
            im, d = metal(PALE if drive else (77, 82, 85))
            trim(d, (0, 0, 63, 63), STEEL)
            screws(d)
            d.rectangle((8, 10, 54, 53), fill=tint(DARK, 9), outline=DARK)
            trim(d, (8, 10, 54, 53), STEEL, -1)
            if drive:
                # Parallel heat exchanger tubes behind a recessed inspection cover.
                for row in range(5):
                    y = 14 + row * 6
                    d.rounded_rectangle((12, y, 42, y + 4), 2, (72, 79, 82))
                    d.line((14, y + 1, 40, y + 1), (158, 165, 165))
                    d.line((14, y + 2, 40, y + 2), (104, 112, 114))
                for x in (16, 36):
                    d.rectangle((x, 12, x + 2, 44), (74, 80, 84))
                    trim(d, (x, 12, x + 2, 44), STEEL)
                grille(d, 13, 46, 29, 2, 3)
            else:
                flange(d, 28, 31, 19, fan=True)
            # Four backlit segments remain legible on either side of a shaft.
            d.rectangle((46, 13, 52, 50), fill=(11, 14, 15))
            for i in range(4):
                y = 43 - i * 9
                d.rectangle((47, y, 51, y + 5), fill=AMBER if i < n else (59, 65, 70))
                d.line((47, y, 51, y), WHITE if i < n else STEEL)
            plate(d, 12, 1, not drive)
            for x in (35, 39, 43, 47):
                d.line((x, 59, x + 2, 55), DARK, 2)
            store(im, f"block/{machine}_{stage}")


def deck():
    for name, shade in [("graphite", (58, 63, 68)), ("aluminium", (163, 169, 170)), ("ceramic", PALE)]:
        im, d = metal(shade)
        trim(d, (0, 0, 63, 63), shade)
        store(im, "block/" + name)
    im, d = metal((90, 96, 99))
    trim(d, (0, 0, 63, 63), STEEL)
    trim(d, (2, 2, 61, 61), STEEL, -1)
    for y in (10, 29, 48):
        for x in (7, 26, 45):
            d.line((x, y, x + 10, y), tint(DARK, 26), 2)
            d.line((x, y + 2, x + 10, y + 2), STEEL)
    screws(d, (5, 58), 1)
    store(im, "block/landing_tile")

    im, d = metal((70, 77, 81))
    trim(d, (0, 0, 63, 63), STEEL)
    for j in range(-12, 65, 14):
        d.polygon([(j, 1), (j + 5, 1), (j + 11, 7), (j + 6, 7)], (188, 144, 81))
        d.polygon([(j, 56), (j + 5, 56), (j + 11, 62), (j + 6, 62)], (188, 144, 81))
    for x in (2, 54):
        grille(d, x, 10, 7, 11)
    flange(d, 32, 32, 22, True)
    screws(d, (12, 51))
    store(im, "block/launch_pad")

    im, d = metal((89, 95, 98))
    trim(d, (0, 0, 63, 63), STEEL)
    grille(d, 5, 12, 54, 7, 6)
    d.rectangle((24, 8, 38, 54), fill=tint(DARK, 12), outline=STEEL)
    for y in (15, 27, 39):
        d.rectangle((27, y, 35, y + 4), fill=WHITE)
    screws(d)
    store(im, "block/beacon_post")

    im, d = metal((55, 62, 65))
    trim(d, (0, 0, 63, 63), STEEL)
    d.rounded_rectangle((5, 6, 58, 57), 6, fill=DARK)
    for y in range(10, 55, 8):
        d.rounded_rectangle((10, y, 53, y + 4), 1, fill=WHITE)
        d.line((12, y + 1, 51, y + 1), (255, 255, 253))
    for x in (18, 44):
        d.rectangle((x, 4, x + 2, 59), fill=STEEL)
    screws(d, (4, 59), 1)
    store(im, "block/apron_light")

    im, d = metal(PALE)
    trim(d, (0, 0, 63, 63), STEEL)
    d.rounded_rectangle((9, 6, 54, 46), 3, fill=(25, 32, 36), outline=STEEL, width=2)
    for r in (9, 16):
        d.arc((32 - r, 26 - r, 32 + r, 26 + r), 205, 514, fill=(132, 143, 148), width=1)
    d.line([(23, 26), (32, 16), (41, 26)], AMBER, 3)
    d.line((32, 18, 32, 36), AMBER, 3)
    grille(d, 14, 49, 35, 3)
    screws(d)
    store(im, "block/return_relay")


def propulsion():
    for i, name in enumerate(("empty", "partial", "full")):
        im, d = metal(PALE, rolled=True)
        for y in (3, 57):
            d.rectangle((0, y, 63, y + 3), fill=(72, 77, 79))
            d.line((0, y + 1, 63, y + 1), WHITE)
            for x in (3, 11, 51, 59):
                bolt(d, x, y + 2, 1)
        for x in (5, 58):
            d.line((x, 7, x, 56), (138, 140, 134))
            d.line((x + 1, 7, x + 1, 56), (226, 226, 216))
        d.rectangle((23, 13, 40, 50), fill=tint(STEEL, -10))
        trim(d, (23, 13, 40, 50), STEEL, -1)
        d.rectangle((25, 15, 38, 48), fill=DARK)
        d.rectangle((27, 17, 32, 46), fill=tint(DARK, 26))
        for n in range(8):
            y = 44 - n * 3.5
            d.line((34, y, 36, y), PALE)
        if i:
            d.rectangle((27, 46 - i * 14, 32, 46), fill=AMBER)
            d.line((28, 46 - i * 14, 28, 45), WHITE)
        plate(d, 39, 10)
        grille(d, 9, 40, 10, 4)
        store(im, "block/rocket_tank_" + name)

    # Forged nozzle, dark throat and thermal protection bands.
    im, d = metal((87, 89, 89), rolled=True)
    for x in range(2, 64, 5):
        d.line((x, 0, x, 63), tint(DARK, 17))
        d.line((x + 1, 0, x + 1, 63), STEEL)
    for y in (1, 55):
        d.rectangle((0, y, 63, y + 5), fill=(79, 80, 78))
        d.line((0, y, 63, y), tint(PALE, -36))
        d.line((0, y + 5, 63, y + 5), DARK)
    store(im, "block/heat_shield")
    im, d = metal(DARK)
    for i in range(31):
        d.ellipse((i, i, 63 - i, 63 - i), fill=tint((8, 9, 10), max(0, 16 - i) * 3))
    for i in range(3, 21, 3):
        d.ellipse((i, i, 63 - i, 63 - i), outline=tint(STEEL, -3 * i))
    store(im, "block/throat")

    im, d = metal((139, 144, 145), rolled=True)
    for y in (3, 58):
        d.line((0, y, 63, y), DARK, 3)
        d.line((0, y + 2, 63, y + 2), PALE, 1)
    grille(d, 4, 15, 15, 8, 5)
    grille(d, 44, 15, 15, 8, 5)
    d.rectangle((23, 8, 40, 55), DARK)
    for i in range(4):
        d.rectangle((26, 12 + i * 11, 37, 17 + i * 11), tint(STEEL, -14))
    store(im, "block/engine_mount")

    # Smoked canopy glazing with a soft horizon reflection, laminated seals
    # and individually riveted pressure frames.
    im, d = metal(PALE, rolled=True)
    for y in range(10, 54):
        for x in range(4, 60):
            if max(0, x - 52, 11 - x) + max(0, y - 46, 17 - y) > 7:
                continue
            r = x + 0.6 * y
            fog = 40 * exp(-(((y - 23 - 0.04 * x) / 13) ** 2))
            streak = 20 * exp(-(((r - 31) / 4) ** 2)) + 13 * exp(-(((r - 39) / 2) ** 2))
            im.putpixel((x, y), tint((13, 20, 25), fog + streak - 0.15 * y))
    d.rounded_rectangle((4, 9, 59, 54), 7, outline=DARK, width=3)
    d.rounded_rectangle((7, 12, 56, 51), 5, outline=(104, 120, 128))
    d.line((11, 14, 51, 14), tint(PALE, -17), 1)
    for x in (16, 31, 46):
        bolt(d, x, 4, 1)
        bolt(d, x, 59, 1)
    store(im, "block/canopy")

    im, d = metal((157, 161, 161))
    trim(d, (0, 0, 63, 63), DARK)
    d.rounded_rectangle((6, 6, 57, 57), 4, outline=DARK, width=3)
    for y in (13, 24, 35, 46):
        d.rounded_rectangle((13, y, 50, y + 6), radius=2, fill=tint(STEEL, -13))
        d.line((14, y, 49, y), DARK)
        d.line((14, y + 7, 49, y + 7), PALE)
    for x in (4, 53):
        for y in (12, 41):
            d.rectangle((x, y, x + 6, y + 11), fill=DARK, outline=STEEL)
            d.line((x + 2, y + 4, x + 4, y + 4), AMBER, 3)
    plate(d, 22, 3)
    screws(d, (3, 60), 1)
    store(im, "block/cargo_module")

    im, d = metal(PALE)
    for x in (1, 53, 60):
        d.line((x, 0, x, 63), STEEL, 2)
    d.line((0, 54, 63, 54), DARK, 5)
    d.line((0, 57, 63, 57), AMBER, 1)
    for x in range(5, 60, 9):
        bolt(d, x, 61, 1)
    store(im, "block/fin")


def geology():
    """Seamless multi-scale granular relief, cracks and distinct mineral inclusions."""
    rnd = Random(9613)

    def field(n):
        lattice = [[rnd.uniform(-1, 1) for _ in range(n)] for _ in range(n)]

        def sample(x, y):
            u, v = (x % 64) * n / 64, (y % 64) * n / 64
            i, j = int(u), int(v)
            dx, dy = u - i, v - j

            def row(k):
                t = lattice[k % n]
                return t[i] * (1 - dx) + t[(i + 1) % n] * dx

            return row(j) * (1 - dy) + row(j + 1) * dy

        return sample

    for name, base, amount in (("regolith", (158, 155, 150), 14), ("meteorite", (65, 64, 63), 24)):
        layers = [field(n) for n in (4, 9, 21, 37)]

        def height(x, y):
            return sum(layer(x, y) * amp for layer, amp in zip(layers, (1.0, 0.95, 0.7, 0.48)))

        im = Image.new("RGB", (64, 64))
        d = ImageDraw.Draw(im)
        for y in range(64):
            for x in range(64):
                h = height(x, y)
                side = height(x + 1, y + 1) - height(x - 1, y - 1)
                gravel = rnd.gauss(0, 6) + 0.38 * h * amount + side * amount
                im.putpixel((x, y), tint(base, gravel))
        for _ in range(47):
            x, y = rnd.randrange(2, 60), rnd.randrange(2, 60)
            r = rnd.choice((1, 1, 1, 2, 3))
            d.arc((x, y, x + r + 1, y + r), 180, 330, tint(base, -31))
            d.arc((x, y + 1, x + r + 1, y + r + 1), 0, 160, tint(base, 28))
        store(im, "block/" + name)
        lunar = name == "regolith"
        for x, y, w, h in [
            (6, 20, 14, 8),
            (32, 6, 11, 13),
            (46, 15, 10, 15),
            (19, 27, 15, 18),
            (36, 41, 19, 11),
            (7, 46, 13, 10),
        ]:
            if lunar:
                # Pale quartz faces with blue-grey cleavage planes.
                d.polygon(
                    [(x, y + h), (x + 3, y + 1), (x + w - 2, y), (x + w, y + h - 3), (x + 6, y + h + 3)],
                    (92, 112, 121),
                )
                d.polygon(
                    [(x + 1, y + h - 1), (x + 4, y + 2), (x + w - 2, y + 1), (x + 5, y + h + 1)],
                    (192, 211, 218),
                )
                d.line([(x + 2, y + h - 1), (x + 4, y + 2), (x + w - 2, y + 1)], WHITE, width=2)
            else:
                for _ in range(9):
                    u, v = x + rnd.randrange(w), y + rnd.randrange(h)
                    d.polygon(
                        [(u - 1, v + 3), (u, v), (u + 4, v - 2), (u + 2, v + 2)],
                        tint((166, 142, 101), rnd.randint(-35, 38)),
                    )
                    d.line((u, v, u + 3, v - 2), tint(WHITE, -14))
        store(im, "block/" + ("lunar_prism" if lunar else "stellar_ore"))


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
            d.rectangle((27, y, 36, y + 3), fill=AMBER if charged else (65, 71, 75))
            d.line((28, y, 35, y), WHITE if charged else STEEL)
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


class Model:
    """Box modelling in sixteenths. Preserve face UVs across stepped outer shells."""

    def __init__(self):
        self.parts = []
        self.textures = {}

    def box(self, bounds, side, cap=None, base=None, *, hide=(), crop=False):
        x, y, z, u, v, w = bounds
        names = {
            "north": side,
            "south": side,
            "east": side,
            "west": side,
            "up": cap or side,
            "down": base or cap or side,
        }
        faces = {}
        for face, tex in names.items():
            if face in hide:
                continue
            self.textures[tex] = "create_quantum:block/" + tex
            record = {"texture": "#" + tex}
            if not crop:
                record["uv"] = [0, 0, 16, 16]
            faces[face] = record
        self.parts.append({"from": [x, y, z], "to": [u, v, w], "faces": faces})

    def drum(self, y, top, width, tex, cap="aluminium", base=None):
        # Five sections. Keep the material on the narrower corner returns plain.
        x = (16 - width) / 2
        u = 16 - x
        c = round(width * 0.125, 3)
        for i, (z, w, inset) in enumerate(
            (
                (x, x + c, 2 * c),
                (x + c, x + c * 2, c),
                (x + 2 * c, u - 2 * c, 0),
                (u - 2 * c, u - c, c),
                (u - c, u, 2 * c),
            )
        ):
            hidden = ("south",) if i < 2 else ("north",) if i > 2 else ()
            self.box((x + inset, y, z, u - inset, top, w), tex, cap, base, hide=hidden)
            faces = self.parts[-1]["faces"]
            for face in ("up", "down"):
                faces[face]["uv"] = [x + inset, z, u - inset, w]
            for face in ("north", "south", "east", "west"):
                if face not in faces:
                    continue
                if (
                    (face == "north" and i == 0)
                    or (face == "south" and i == 4)
                    or (face in ("east", "west") and i == 2)
                ):
                    continue
                # Only the outer strip of this face is visible past the next tier.
                faces[face]["uv"] = [0, 0, 3, 16]

    def save(self, name):
        self.textures["particle"] = next(iter(self.textures.values()))
        obj = {"parent": "minecraft:block/block", "textures": self.textures, "elements": self.parts}
        # One line per component keeps model changes easy to compare.
        s = json.dumps(obj, separators=(",", ":"))
        s = s.replace(',"elements":[', ',\n"elements":[\n  ').replace('},{"from":', '},\n  {"from":')
        out = ASSET / f"models/block/{name}.json"
        out.write_text(s + "\n", encoding="utf-8", newline="\n")


def models():
    for name in ("quantum_drive", "quantum_motor"):
        for stage in STAGES:
            tex = name + "_" + stage
            m = Model()
            m.box((0.25, 0.5, 0.25, 15.75, 15.5, 15.75), tex, "graphite")
            for y in (0, 15.5):
                m.box((0, y, 0, 16, y + 0.5, 16), "aluminium", "coupling")
            for x in (0, 15):
                for z in (0, 15):
                    m.box((x, 0.5, z, x + 1, 15.5, z + 1), "graphite")
            m.save(tex)
    for stage in ("empty", "partial", "full"):
        m = Model()
        m.drum(0, 1, 16, "graphite")
        m.drum(1, 15, 15, "rocket_tank_" + stage, "ceramic")
        m.drum(15, 16, 16, "aluminium")
        for x in (1.9, 13.1):
            for z in (1.9, 13.1):
                m.box((x, 0.5, z, x + 1, 15.5, z + 1), "graphite", "aluminium")
        m.save("rocket_tank_" + stage)

    m = Model()
    m.drum(14, 16, 16, "graphite")
    m.drum(10, 14, 15, "engine_mount", "graphite")
    m.drum(8, 10, 9, "aluminium")
    for i, width in enumerate((14, 13, 12, 11, 10, 9, 8, 7)):
        m.drum(i, i + 1, width, "heat_shield", "graphite", "throat")
    for x in (1.7, 13.3):
        for z in (1.7, 13.3):
            m.box((x, 0, z, x + 1, 13, z + 1), "aluminium", "graphite")
            m.box((x - 0.6, 0, z - 0.6, x + 1.6, 1, z + 1.6), "graphite")
    m.save("rocket_engine")

    m = Model()
    m.drum(0, 2, 16, "graphite")
    m.drum(2, 5, 15.5, "ceramic", "ceramic")
    m.drum(5, 10, 14.5, "canopy", "graphite")
    m.drum(10, 11.5, 13.5, "aluminium", "ceramic")
    m.drum(11.5, 13, 12, "ceramic", "ceramic")
    m.drum(13, 14.5, 9.5, "ceramic", "ceramic")
    m.drum(14.5, 15.5, 7, "ceramic", "aluminium")
    m.drum(15.5, 16, 4, "graphite", "throat")
    m.save("rocket_cockpit")

    m = Model()
    m.box((0.5, 0.5, 0.5, 15.5, 15.5, 15.5), "cargo_module", "graphite")
    for y in (0, 15):
        m.box((0, y, 0, 16, y + 1, 16), "graphite", "aluminium")
    for x in (0, 14):
        for z in (0, 14):
            m.box((x, 1, z, x + 2, 15, z + 2), "aluminium", "graphite")
    m.save("cargo_module")

    m = Model()
    m.box((4, 0, 0, 12, 1.5, 6), "graphite", "aluminium")
    m.box((5.5, 1.5, 1, 10.5, 3, 5), "aluminium")
    m.box((5.5, 4, 13, 10.5, 16, 16), "engine_mount", "graphite")
    for i in range(7):
        m.box((6.5, 3, 1 + i * 2, 9.5, 5 + i * 1.8, 3 + i * 2), "fin", "graphite", crop=True)
    m.save("rocket_fin")

    m = Model()
    m.box((3, 0, 3, 13, 2, 13), "graphite")
    m.box((4, 2, 4, 12, 14, 12), "beacon_post", "graphite")
    m.box((3, 14, 3, 13, 16, 13), "graphite")
    m.save("beacon_post")
    for name in ("launch_pad", "apron_light"):
        m = Model()
        m.box((0, 0, 0, 16, 16, 16), "engine_mount" if name == "launch_pad" else name, name, "graphite")
        m.save(name)


def heavy_lift():
    """Tileable flight hardware. The panel seams are quiet at 30 m."""
    im, d = metal((207, 206, 198), seed=451)
    for x in (1, 62):
        d.line((x, 0, x, 63), (179, 178, 171))
    d.line((0, 0, 63, 0), (226, 223, 216))
    d.line((0, 63, 63, 63), (153, 154, 151))
    for x in (5, 58):
        for y in (5, 32, 59):
            d.point((x, y), (123, 123, 120))
            d.point((x, y + 1), WHITE)
    d.line((11, 4, 16, 4), (142, 142, 137))
    d.line((11, 6, 13, 6), (175, 173, 164))
    store(im, "block/hull_panel")

    im, d = metal((40, 42, 44), seed=555)
    # Stagger the rows so four seams cannot meet in one place.
    for y in range(0, 64, 16):
        for x in range(-32 + (y % 32), 64, 32):
            d.rectangle((x, y, x + 31, y + 15), outline=(19, 21, 23))
            d.line((x + 1, y + 1, x + 30, y + 1), (73, 75, 78))
            d.line((x + 1, y + 2, x + 1, y + 14), (53, 54, 56))
    store(im, "block/thermal_tile")

    im, d = metal((127, 131, 132), seed=937)
    for x in range(0, 64, 8):
        for i, col in enumerate([79, 100, 159, 186, 154, 137, 102, 74]):
            d.line((x + i, 0, x + i, 63), (col - 5, col, col + 2))
    for y in (0, 55):
        d.rectangle((0, y, 63, y + 8), (66, 71, 73))
        trim(d, (0, y, 63, y + 8), (89, 92, 93))
        for x in range(5, 64, 13):
            bolt(d, x, y + 4, 1)
    store(im, "block/thrust_frame")

    im, d = metal((34, 38, 42), seed=242)
    trim(d, (0, 0, 63, 63), (53, 57, 61))
    d.rounded_rectangle((4, 4, 59, 59), 8, fill=(6, 9, 11), outline=STEEL, width=2)
    for y in range(8, 56):
        s = 12 * exp(-(((y - 25) / 8) ** 2)) - 0.28 * y
        inset = 11 if y in (8, 55) else 9
        d.line((inset, y, 63 - inset, y), tint((35, 47, 55), s))
    d.polygon(((20, 8), (34, 8), (16, 40), (9, 43), (9, 31)), (55, 67, 74))
    d.line((37, 8, 16, 43), (60, 75, 83))
    d.line((11, 10, 53, 10), (121, 140, 148))
    d.line((12, 55, 51, 55), DARK)
    screws(d, (5, 58), 1)
    store(im, "block/cabin_glass")

    im, d = metal((167, 170, 168), seed=49)
    trim(d, (0, 0, 63, 63), STEEL)
    for k, col in [(4, DARK), (6, PALE), (8, (95, 99, 99)), (9, DARK), (11, PALE)]:
        d.rounded_rectangle((k, k, 63 - k, 63 - k), 10, fill=col)
    d.ellipse((17, 13, 46, 42), (62, 67, 70), WHITE, width=2)
    d.ellipse((20, 16, 43, 39), (12, 19, 25), DARK, width=2)
    d.arc((23, 19, 40, 36), 190, 302, (107, 122, 135), 2)
    for x in (24, 39):
        bolt(d, x, 47, 3)
    d.rectangle((23, 45, 40, 47), fill=DARK)
    d.rectangle((25, 45, 38, 46), fill=AMBER)
    for y in (17, 39):
        d.rectangle((4, y, 12, y + 6), fill=STEEL, outline=DARK)
        d.line((5, y + 1, 11, y + 1), WHITE)
    screws(d)
    store(im, "block/boarding_hatch")

    im, d = metal((57, 62, 67), seed=13)
    trim(d, (0, 0, 63, 63), (60, 66, 68))
    d.rectangle((5, 6, 58, 41), (11, 15, 18), (137, 143, 141), width=1)
    for x in range(10, 56, 7):
        d.line((x, 9, x, 37), (31, 40, 46))
    for y in range(10, 39, 7):
        d.line((9, y, 53, y), (31, 40, 46))
    d.ellipse((13, 17, 27, 31), (62, 72, 81))
    d.ellipse((10, 14, 30, 34), outline=(133, 162, 174))
    d.ellipse((9, 16, 37, 32), outline=AMBER)
    d.rectangle((34, 18, 36, 20), WHITE)
    for i, n in enumerate([10, 6, 8, 9, 3]):
        d.line((42, 14 + 4 * i, 42 + n, 14 + 4 * i), PALE if i < 4 else AMBER)
    for x in (10, 18, 26, 34):
        d.rectangle((x - 3, 46, x + 3, 54), DARK, STEEL)
        d.line((x - 1, 49, x + 1, 49), AMBER if x == 10 else WHITE)
    grille(d, 41, 46, 15, 3)
    screws(d, (3, 60), 1)
    store(im, "block/flight_computer")

    im, d = metal((100, 99, 94), rolled=True, seed=865)
    for y in range(4, 62, 6):
        d.line((0, y, 63, y), tint(STEEL, -46), 2)
        d.line((0, y - 1, 63, y - 1), (190, 187, 174))
    for x in (11, 51):
        d.rectangle((x - 2, 0, x + 2, 63), (73, 63, 54), outline=DARK)
        d.line((x - 1, 0, x - 1, 63), (191, 157, 114))
    plate(d, 22, 30)
    store(im, "block/pressure_chamber")

    im, d = metal((84, 90, 92), seed=709)
    trim(d, (0, 0, 63, 63), STEEL)
    d.rectangle((0, 16, 63, 47), fill=DARK)
    for x in range(-10, 68, 16):
        d.polygon(((x, 21), (x + 6, 21), (x + 16, 42), (x + 10, 42)), (185, 137, 71))
    for y in (8, 54):
        for x in range(8, 62, 12):
            bolt(d, x, y)
    store(im, "block/booster_clamp")

    for name, material in (("hull_panel", "hull_panel"), ("heat_shield", "thermal_tile"),
                           ("thrust_frame", "thrust_frame"), ("cabin_glass", "cabin_glass")):
        m = Model()
        m.box((0, 0, 0, 16, 16, 16), material, "aluminium" if name == "thrust_frame" else material)
        for side, face in m.parts[0]["faces"].items():
            face["cullface"] = side
        m.save(name)
    # The opening runs from floor to ceiling so two modules can be stacked.
    # Mirror the jambs and crop UVs on narrow returns, never tile a whole door.
    m = Model()
    for x, lip in ((0, 1.5), (14.5, 14)):
        m.box((x, 0, 1, x+1.5, 16, 15), "aluminium", crop=True)
        m.box((lip, 0, 3, lip+0.5, 16, 13), "graphite", crop=True)
        for z in (0, 15):
            m.box((x, 0, z, x+1.5, 16, z+1), "graphite", crop=True)
            for y in (1, 11):
                m.box((lip, y, z, lip+0.5, y+4, z+1), "apron_light", crop=True)
        for z in (1, 13):
            for y in (2, 12):
                m.box((lip, y, z, lip+0.5, y+2, z+2), "engine_mount", crop=True)
    m.save("boarding_hatch")
    m = Model()
    for z in range(0, 16, 2):
        m.box((0, 0, z, 16, z + 2, z + 2), "hull_panel", crop=True)
    m.save("rocket_fairing")

    m = Model()
    m.box((0.5, 0.5, 0.5, 15.5, 15.5, 15.5), "flight_computer", "graphite")
    for y in (0, 15):
        m.box((0, y, 0, 16, y + 1, 16), "aluminium", "graphite")
    m.save("flight_computer")

    m = Model()
    m.drum(0, 2, 16, "engine_mount")
    m.drum(2, 13, 13, "pressure_chamber")
    m.drum(13, 16, 16, "graphite", "coupling")
    for x in (1, 13):
        for z in (1, 13):
            m.box((x, 1.5, z, x + 2, 14, z + 2), "aluminium", "graphite")
    m.save("pressure_chamber")

    m = Model()
    m.box((4, 3, 4, 12, 13, 12), "graphite")
    for y in (0, 12):
        m.box((2, y, 2, 14, y + 4, 14), "aluminium", "graphite")
    m.box((0, 4, 0, 16, 12, 16), "booster_clamp", "graphite")
    m.save("booster_clamp")


def stack_hardware():
    im, d = metal((138, 145, 146), rolled=True, seed=148)
    for y in (0, 45):
        d.rectangle((0, y, 63, y + 18), fill=(166, 170, 168), outline=DARK)
        d.line((0, y+2, 63, y+2), WHITE, 2)
        for x in range(5, 64, 13):
            bolt(d, x, y+10, 2)
    d.rectangle((0, 18, 63, 45), fill=(29, 34, 38))
    for x in (7, 25, 43):
        d.rectangle((x, 16, x+12, 47), (54, 61, 68), DARK)
        d.line((x+1, 18, x+1, 45), PALE)
        d.rectangle((x+3, 22, x+9, 40), (138, 123, 102), DARK)
    d.line((0, 30, 63, 30), DARK, 4)
    d.line((0, 33, 63, 33), AMBER)
    store(im, "block/interstage")
    im, d = metal((72, 78, 82), seed=96)
    trim(d, (0, 0, 63, 63), (92, 99, 104))
    for x in (5, 43):
        d.rectangle((x, 5, x+15, 58), fill=(18, 21, 23), outline=STEEL)
        for y in range(8, 58, 7):
            d.rectangle((x+3, y, x+12, y+3), fill=(114, 118, 120))
            d.line((x+3, y, x+12, y), PALE)
    for y in (8, 45):
        d.rectangle((24, y, 39, y+9), STEEL, DARK)
        d.line((27, y+4, 36, y+4), AMBER, 2)
    d.polygon(((25, 35), (31, 25), (38, 35)), PALE)
    store(im, "block/payload_rack")
    m = Model()
    m.drum(0, 2.5, 16, "aluminium", "coupling")
    m.drum(2.5, 13.5, 15, "interstage", "graphite")
    m.drum(13.5, 16, 16, "aluminium", "coupling")
    for x in (1, 13):
        for z in (1, 13):
            m.box((x, 2, z, x+2, 14, z+2), "graphite", "engine_mount")
    m.save("interstage")
    m = Model()
    m.box((0, 0, 0, 16, 3, 16), "engine_mount", "graphite")
    m.box((1, 3, 1, 15, 13, 15), "graphite")
    for x in (0, 12):
        for z in (0, 12):
            m.box((x, 3, z, x+4, 13, z+4), "aluminium")
    m.box((0, 13, 0, 16, 16, 16), "graphite", "payload_rack")
    for x in (0, 15):
        m.box((x, 4, 4, x+1, 12, 12), "payload_rack")
    for z in (0, 15):
        m.box((4, 4, z, 12, 12, z+1), "payload_rack")
    m.save("payload_rack")


def expansion():
    # Copper winding, enamel insulation and channel lighting.
    im, d = metal((132, 65, 37), rolled=True, seed=72)
    for y in range(0, 64, 4):
        d.line((0, y, 63, y), (66, 34, 22))
        d.line((0, y+1, 63, y+1), (236, 154, 86))
    store(im, "block/winding")
    im, d = metal((22, 129, 166), seed=73)
    for y in range(64):
        d.line((0, y, 63, y), tint((48, 179, 220), 64*cos(y*tau/16)))
    store(im, "block/ion")
    im, d = metal((36, 52, 63), seed=74)
    for x in (6, 55):
        d.line((x, 0, x, 63), (174, 98, 43), 4)
        d.line((x+1, 0, x+1, 63), AMBER)
    for y in range(8, 64, 9):
        d.line((12, y, 51, y), DARK, 2)
        d.line((13, y+1, 50, y+1), (72, 86, 99))
    store(im, "block/seat_padding")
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

    m = Model()
    m.box((2, 0, 2, 14, 2, 14), "graphite")
    m.box((3, 2, 3, 13, 4, 13), "aluminium")
    m.box((2, 4, 2, 14, 6, 13), "seat_padding")
    m.box((2, 6, 12, 14, 14, 15), "seat_padding", "graphite")
    m.box((4, 14, 12, 12, 16, 15), "graphite")
    for x in (1, 13):
        m.box((x, 4, 5, x+2, 8, 11), "graphite", crop=True)
        m.box((x, 8, 4, x+2, 9, 12), "winding", "aluminium")
        m.box((x, 9, 4, x+2, 9.5, 6), "ion")
    m.save("crew_seat")

    for name, width in (("heavy_thruster", 16), ("engine_bell", 14)):
        m = Model()
        m.box((0, 13, 0, 16, 16, 16), "engine_mount", "thrust_frame")
        m.drum(10, 13, 10, "winding")
        m.drum(8, 10, 8, "ion", "graphite")
        for y, radius in ((6, width-6), (4, width-4), (2, width-2), (0, width)):
            m.drum(y, y+2, radius, "graphite" if y else "aluminium", "graphite", "throat")
        for x in (1, 13):
            for z in (1, 13):
                m.box((x, 7, z, x+2, 13, z+2), "winding", "aluminium", crop=True)
        m.save(name)

    m = Model()
    for y in (0, 14):
        m.box((0, y, 0, 16, y+2, 16), "graphite", "engine_mount")
    m.drum(2, 14, 12, "ion")
    for y in (3, 6, 9, 12):
        m.drum(y, y+1.5, 15, "winding", "graphite")
    for x in (0, 13):
        for z in (0, 13):
            m.box((x, 2, z, x+3, 14, z+3), "aluminium", crop=True)
    m.save("accelerator_coil")


if __name__ == "__main__":
    machines()
    deck()
    propulsion()
    geology()
    instruments()
    emblem()
    models()
    heavy_lift()
    stack_hardware()
    expansion()
