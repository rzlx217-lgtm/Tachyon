"""Block models and textures for Quantum Voyages. Called by quantum_voyages.py.

Every face is painted at the same density and packed into one atlas per model, so a
thin strut and a full panel share the same pixel size. Round parts are true octagons
made from four bars, two of them turned by 45 degrees. Colour carries meaning:

    hull      the rocket's skin           copper    fuel
    graphite  structure and seals         cyan      quantum energy
    steel     moving and machined parts   orange    controls and hazards
"""

import json
import zlib
from math import atan2, cos, hypot, pi, sin, tau
from pathlib import Path
from random import Random

from PIL import Image

PACK = Path(__file__).resolve().parents[1] / "content/_create_addons/create_quantum"
ASSET = PACK / "assets/create_quantum"
TEXTURES = ASSET / "textures/block"
MODELS = ASSET / "models/block"
DENSITY = 2  # painted pixels per model unit
OCTAGON = 0.41421356  # side length of a regular octagon of width 1

RAMPS = {  # dark to light
    "hull": ("#8b8880", "#b4b1a8", "#d0cdc4", "#e3e0d8", "#f6f4ee"),
    "graphite": ("#14181d", "#1f252c", "#2d343d", "#3c4651", "#566271"),
    "steel": ("#3b434a", "#59636b", "#7b868f", "#9fa9b1", "#cdd5da"),
    "copper": ("#552c1e", "#82452c", "#b0653f", "#d28a5c", "#f2bd90"),
    "orange": ("#7a380c", "#b4540f", "#e67a1f", "#fb9d46", "#ffcd92"),
    "cyan": ("#0f4560", "#1a7f9f", "#37bdd8", "#86ecf6", "#e4fdff"),
    "glass": ("#0a1017", "#111b26", "#1a2a39", "#2a475b", "#78a9bf"),
    "seat": ("#10161f", "#182230", "#223044", "#2f415a", "#4a6180"),
    "lamp": ("#8a7f66", "#c9bb96", "#efe3c2", "#fff6de", "#ffffff"),
}
RAMPS = {k: [tuple(int(c[i:i + 2], 16) for i in (1, 3, 5)) for c in v] for k, v in RAMPS.items()}
BASE = {"hull": 3, "graphite": 2, "steel": 2, "copper": 2, "orange": 2, "cyan": 3.2, "glass": 1, "seat": 2, "lamp": 3}
GRAIN = {"hull": 1.6, "graphite": 1.8, "steel": 2.2, "copper": 2.4, "seat": 1.6}
GLOWS = {"cyan", "lamp"}


def ink(name, step):
    """A colour between two steps of a ramp."""
    ramp = RAMPS[name]
    step = max(0, min(len(ramp) - 1, step))
    low = int(step)
    high = min(len(ramp) - 1, low + 1)
    t = step - low
    return tuple(a + (b - a) * t for a, b in zip(ramp[low], ramp[high]))


class Patch:
    """One painted face. Coordinates are model units from the top left corner."""

    def __init__(self, w, h, density=DENSITY):
        self.w, self.h, self.d = w, h, density
        self.pw, self.ph = max(1, round(w * density)), max(1, round(h * density))
        self.px = [[(0, 0, 0)] * self.pw for _ in range(self.ph)]

    def rect(self, x, y, w, h, colour):
        d = self.d
        x0, y0 = round(x * d), round(y * d)
        x1, y1 = max(x0 + 1, round((x + w) * d)), max(y0 + 1, round((y + h) * d))
        for j in range(max(0, y0), min(self.ph, y1)):
            for i in range(max(0, x0), min(self.pw, x1)):
                self.px[j][i] = colour

    def shade(self, test):
        """Set every pixel for which `test(x, y)` returns a colour."""
        for j in range(self.ph):
            for i in range(self.pw):
                colour = test((i + 0.5) / self.d, (j + 0.5) / self.d)
                if colour is not None:
                    self.px[j][i] = colour

    def frame(self, x, y, w, h, ramp, light, dark):
        """A one pixel bevel. Swap the steps to press it in instead."""
        t = 1 / self.d
        self.rect(x, y + h - t, w, t, ink(ramp, dark))
        self.rect(x + w - t, y, t, h, ink(ramp, dark))
        self.rect(x, y, w, t, ink(ramp, light))
        self.rect(x, y, t, h, ink(ramp, light))

    def inset(self, x, y, w, h, ramp, step):
        self.rect(x, y, w, h, ink(ramp, step))
        self.frame(x, y, w, h, ramp, step - 1, step + 1)

    def raised(self, x, y, w, h, ramp, step):
        self.rect(x, y, w, h, ink(ramp, step))
        self.frame(x, y, w, h, ramp, step + 1, step - 1)

    def rivets(self, inset=1.0, ramp="graphite", step=3.0):
        t = 1 / self.d
        for x in (inset, self.w - inset - t):
            for y in (inset, self.h - inset - t):
                self.rect(x, y, t, t, ink(ramp, step))

    def vents(self, x, y, w, rows, pitch=1.5, ramp="graphite"):
        t = 1 / self.d
        for n in range(rows):
            self.rect(x, y + n * pitch, w, t, ink(ramp, 0))
            self.rect(x, y + n * pitch + t, w, t, ink(ramp, 4))

    def hazard(self, x, y, w, h, pitch=4.0):
        dark, light = ink("graphite", 1), ink("orange", 2.3)
        self.shade(lambda u, v: (light if (u + v) % pitch < pitch / 2 else dark)
                   if x <= u < x + w and y <= v < y + h else None)

    def disc(self, cx, cy, r, colour):
        self.shade(lambda u, v: colour if hypot(u - cx, v - cy) <= r else None)


class Skin:
    """Material plus optional detailing. `place` keeps the face's position in the block."""

    def __init__(self, mat, art=None, *, edge=True, step=None, place=False, name=""):
        self.mat, self.art, self.edge, self.step, self.place = mat, art, edge, step, place
        self.key = (mat, name or (id(art) if art else ""), edge, step)

    def paint(self, w, h):
        p = Patch(w, h)
        step = BASE[self.mat] if self.step is None else self.step
        rnd = Random(zlib.crc32(f"{self.mat}{p.pw}x{p.ph}".encode()))
        grain = GRAIN.get(self.mat, 0)
        base = ink(self.mat, step)
        for j in range(p.ph):
            # A soft fall-off towards the floor, and one value per brushed pair.
            fall = (0.5 - (j + 0.5) / p.ph) * min(9, p.ph * 0.5) if grain else 0
            value = 0
            for i in range(p.pw):
                if i % 2 == 0:
                    value = rnd.gauss(0, grain)
                p.px[j][i] = tuple(c + fall + value for c in base)
        if self.edge and p.pw >= 4 and p.ph >= 3:
            p.frame(0, 0, w, h, self.mat, step + 0.75, step - 1)
        elif self.edge and p.ph >= 2:
            p.rect(0, 0, w, 1 / p.d, ink(self.mat, step + 0.6))
        if self.art:
            self.art(p)
        return p


def skin(value):
    return value if isinstance(value, Skin) else Skin(value)


AXES = "xyz"
FACE = {"west": (0, 0), "east": (0, 1), "down": (1, 0), "up": (1, 1), "north": (2, 0), "south": (2, 1)}
SHORT = {"w": "west", "e": "east", "d": "down", "u": "up", "n": "north", "s": "south"}
PLANE = {0: (2, 1), 1: (0, 2), 2: (0, 1)}  # texture u and v axes for each face normal


class Model:
    def __init__(self, particle="hull", occlusion=True):
        self.elements, self.patches, self.particle, self.occlusion = [], {}, particle, occlusion

    def patch(self, style, w, h):
        key = (*style.key, round(w * DENSITY), round(h * DENSITY))
        if key not in self.patches:
            self.patches[key] = style.paint(w, h)
        return key

    def face(self, name, low, high, style, crop=None):
        """Record a face with its patch. Atlas coordinates are resolved on save."""
        axis, side = FACE[name]
        u, v = PLANE[axis]
        w, h = high[u] - low[u], high[v] - low[v]
        if crop:
            total, x, y = crop
            return {"patch": self.patch(style, total, total), "crop": (x, y, w, h)}
        if style.place:
            x = {"south": low[0], "north": 16 - high[0], "west": low[2], "east": 16 - high[2],
                 "up": low[0], "down": low[0]}[name]
            y = {"up": low[2], "down": 16 - high[2]}.get(name, 16 - high[1])
            return {"patch": self.patch(style, 16, 16), "crop": (x, y, w, h)}
        return {"patch": self.patch(style, w, h), "crop": None}

    def box(self, low, high, mat, *, faces=None, hide="", turn=None, glow=None, crops=None):
        """A cuboid. `faces` maps groups of face letters to other skins."""
        styles = {name: skin(mat) for name in FACE}
        for letters, style in (faces or {}).items():
            for letter in letters:
                styles[SHORT[letter]] = skin(style)
        out = {}
        for name, (axis, side) in FACE.items():
            if name[0] in hide or styles[name].mat == "none":
                continue
            record = self.face(name, low, high, styles[name], (crops or {}).get(name[0]))
            edge = high[axis] if side else 16 - low[axis]
            if abs(edge - 16) < 0.05 and (not turn or turn[0] == AXES[axis]):
                record["cullface"] = name
            out[name] = record
        part = {"from": [round(c, 4) for c in low], "to": [round(c, 4) for c in high]}
        if turn:
            axis, angle, origin = turn
            part["rotation"] = {"origin": list(origin), "axis": axis, "angle": angle}
        if glow is None:
            glow = 15 if skin(mat).mat in GLOWS else 0
        if glow:
            part["light_emission"] = glow
        part["faces"] = out
        self.elements.append(part)

    def octagon(self, low, high, width, mat, *, axis="y", cap=None, base=None, diagonal=None, glow=None,
                centre=(8, 8)):
        """A regular octagonal prism. Cap art must be symmetric about its centre."""
        k = AXES.index(axis)
        i, j = PLANE[k]
        half, side = width / 2, width * OCTAGON / 2
        letters = {n[0]: FACE[n] for n in FACE}
        ends = {letter: s for letter, (a, s) in letters.items() if a == k}
        origin = [0, 0, 0]
        origin[i], origin[j], origin[k] = centre[0], centre[1], 8
        for turned in (False, True):
            for main, cross in ((i, j), (j, i)):
                a, b = [0, 0, 0], [0, 0, 0]
                # The turned bars sit a hair lower so coplanar caps cannot flicker.
                gap = 0.02 if turned else 0
                a[k], b[k] = low + gap, high - gap
                a[main], b[main] = origin[main] - half, origin[main] + half
                a[cross], b[cross] = origin[cross] - side, origin[cross] + side
                hide = "".join(n for n, (axis_, _) in letters.items() if axis_ == cross)
                faces, crops = {}, {}
                for letter, top in ends.items():
                    style = cap if top else base
                    if style is None:
                        hide += letter
                        continue
                    faces[letter] = style
                    x = 0 if main == i else half - side
                    crops[letter] = (width, x, half - side if main == i else 0)
                self.box(a, b, diagonal or mat if turned else mat, faces=faces, hide=hide, glow=glow, crops=crops,
                         turn=(axis, 45, origin) if turned else None)

    def save(self, name):
        size = 16
        while (spots := self.pack(size)) is None:
            size *= 2
        im = Image.new("RGB", (size, size))
        for key, (x, y) in spots.items():
            p = self.patches[key]
            for j, row in enumerate(p.px):
                for i, colour in enumerate(row):
                    im.putpixel((x + i, y + j), tuple(max(0, min(255, round(c))) for c in colour))
        im.save(TEXTURES / f"{name}.png", optimize=True)
        scale = 16 / size
        for part in self.elements:
            for face in part["faces"].values():
                key, crop = face.pop("patch"), face.pop("crop")
                p = self.patches[key]
                x, y = spots[key]
                a, b, c, d = (0, 0, p.pw, p.ph) if crop is None else (
                    crop[0] * p.d, crop[1] * p.d, (crop[0] + crop[2]) * p.d, (crop[1] + crop[3]) * p.d)
                face["uv"] = [round(n * scale, 4) for n in (x + a, y + b, x + min(c, p.pw), y + min(d, p.ph))]
                face["texture"] = "#" + name
                cull = face.pop("cullface", None)
                if cull:
                    face["cullface"] = cull
        # Smooth light samples the block's faces. On a ramp it shades every block like a saw tooth.
        flat = {} if self.occlusion else {"ambientocclusion": False}
        body = {"parent": "minecraft:block/block", **flat,
                "textures": {name: f"create_quantum:block/{name}", "particle": f"create_quantum:block/{self.particle}"},
                "elements": self.elements}
        text = json.dumps(body, separators=(",", ":"))
        text = text.replace(',"elements":[', ',\n"elements":[\n  ').replace('},{"from":', '},\n  {"from":')
        (MODELS / f"{name}.json").write_text(text + "\n", encoding="utf-8", newline="\n")

    def pack(self, size):
        """Shelf packing, tallest first. None when the atlas is too small."""
        spots, x, y, shelf = {}, 0, 0, 0
        for key, p in sorted(self.patches.items(), key=lambda kv: (-kv[1].ph, -kv[1].pw, str(kv[0]))):
            if x + p.pw > size:
                x, y, shelf = 0, y + shelf, 0
            if p.pw > size or y + p.ph > size:
                return None
            spots[key] = (x, y)
            x, shelf = x + p.pw, max(shelf, p.ph)
        return spots


def cube(name, sides, top=None, bottom=None, particle="hull", glow=None):
    m = Model(particle)
    m.box((0, 0, 0), (16, 16, 16), sides, faces={"u": top or sides, "d": bottom or top or sides}, glow=glow or 0)
    m.save(name)


# --- shared detailing -----------------------------------------------------------------------------


def flange(ramp="steel", step=2.6, bore=0.0, bolts=8):
    """A turned plate: bright rim, bolt circle and an optional dark bore."""

    def art(p):
        c, r = p.w / 2, p.w / 2

        def test(u, v):
            q = max(abs(u - c), abs(v - c), (abs(u - c) + abs(v - c)) / 2**0.5) / r
            if q > 0.93:
                return ink(ramp, step + 1)
            if q > 0.86:
                return ink(ramp, step - 1)
            if bore and q < bore:
                return ink("graphite", 0.2 + 0.9 * q / bore)
            if bore and q < bore + 0.1:
                return ink(ramp, step + 0.9)
            return None

        p.shade(test)
        t = 1 / p.d
        for n in range(bolts):
            a = tau * (n + 0.5) / bolts
            x, y = c + cos(a) * r * 0.76, c + sin(a) * r * 0.76
            p.rect(x - t / 2, y - t / 2, t, t, ink("graphite", 1))

    return Skin(ramp, art, edge=False, step=step, name=f"flange{step}{bore}{bolts}")


def plate(ramp="graphite", step=2.6, bore=0.0):
    """A square cover with a pressed border, four screws and an optional round bore."""

    def art(p):
        p.raised(0, 0, p.w, p.h, ramp, step)
        k = min(2.0, p.w * 0.18)
        p.frame(k, k, p.w - 2 * k, p.h - 2 * k, ramp, step - 0.9, step + 0.7)
        p.rivets(k / 2, ramp, step - 1.8)
        if bore:
            c = p.w / 2
            p.disc(c, c, bore + 1, ink("steel", 3))
            p.disc(c, c, bore + 0.5, ink("steel", 1.6))
            p.disc(c, c, bore, ink("graphite", 0.2))

    return Skin(ramp, art, edge=False, step=step, name=f"plate{step}{bore}")


def throat(p):
    """Looking up a nozzle: a hot core inside a dark cooled wall."""
    c = p.w / 2

    def test(u, v):
        q = hypot(u - c, v - c) / c
        if q < 0.2:
            return ink("orange", 4)
        if q < 0.34:
            return ink("orange", 2.6)
        if q < 0.48:
            return ink("orange", 0.8)
        return ink("graphite", 0.1 + 1.6 * q * q + (0.35 if int(q * 14) % 2 else 0))

    p.shade(test)


THROAT = Skin("graphite", throat, edge=False, name="throat")


def socket(ramp):
    """The Create shaft coupling shared by the drive and the motor."""

    def art(p):
        c = p.w / 2
        p.frame(0, 0, p.w, p.h, ramp, BASE[ramp] + 0.8, BASE[ramp] - 1)
        p.rivets(1.25, ramp, 1)

        def test(u, v):
            a, b = abs(u - c), abs(v - c)
            q = max(a, b, (a + b) / 2**0.5)
            if max(a, b) < 2.5:
                return ink("graphite", 0)
            if max(a, b) < 3:
                return ink("steel", 4)
            if q < 4.6:
                return ink("steel", 2.4)
            if q < 5.1:
                return ink("steel", 3.6)
            if q < 5.6:
                return ink("graphite", 1)
            return None

        p.shade(test)

    return Skin(ramp, art, name="socket")


def bell(m, tiers, lip="steel"):
    """Cooled nozzle: octagonal rings that open towards the exhaust."""
    for n, (low, high, width) in enumerate(tiers):
        last = n == len(tiers) - 1
        m.octagon(low, high, width, lip if last else Skin("graphite", step=2.5 - 0.15 * n),
                  cap=Skin("steel" if last else "graphite", step=2.8 if last else 2.9 - 0.15 * n, edge=False),
                  base=THROAT if last else None)


# --- full blocks ----------------------------------------------------------------------------------


def skins():
    def panel(p):
        t = 1 / p.d
        p.rect(0, p.h - t, p.w, t, ink("hull", 1.5))
        p.rect(p.w - t, 0, t, p.h, ink("hull", 1.5))
        p.rect(0, 0, p.w - t, t, ink("hull", 3.7))
        p.rect(0, 0, t, p.h - t, ink("hull", 3.7))
        p.rivets(1.5, "hull", 1)

    cube("hull_panel", Skin("hull", panel, edge=False))

    def tiles(p):
        t = 1 / p.d
        for row in range(4):
            for col in range(-1, 3):
                x, y = col * 8 + (4 if row % 2 else 0), row * 4
                p.rect(x, y, 8, 4, ink("graphite", 0.8 + 0.25 * ((row * 5 + col * 3) % 3)))
                p.rect(x, y, 8, t, ink("graphite", 2))
                p.rect(x, y + 4 - t, 8, t, ink("graphite", 0))
                p.rect(x + 8 - t, y, t, 4, ink("graphite", 0))

    cube("heat_shield", Skin("graphite", tiles, edge=False), particle="graphite")

    def truss(p):
        # Quiet enough to ring a whole fuselage. Only the small feed port is bright.
        p.rect(0, 0, 16, 16, ink("graphite", 1.1))

        def brace(u, v):
            for a in (u - v, u + v - 16):
                a /= 2**0.5
                if abs(a) < 1.1:
                    return ink("graphite", 3.6 if a < -0.6 else 2 if a > 0.6 else 2.9)
            return None

        p.shade(brace)
        for x, y, w, h in ((0, 0, 16, 2), (0, 14, 16, 2), (0, 0, 2, 16), (14, 0, 2, 16)):
            p.raised(x, y, w, h, "graphite", 3.1)
        for x in (0, 14):
            for y in (0, 14):
                p.raised(x, y, 2, 2, "steel", 1.6)
        p.disc(8, 8, 2.6, ink("graphite", 3.3))
        p.disc(8, 8, 2.1, ink("graphite", 0.6))
        p.disc(8, 8, 1.6, ink("copper", 2.5))
        p.rect(7, 7, 1, 1, ink("copper", 3.6))

    cube("thrust_frame", Skin("graphite", truss, edge=False), particle="graphite")

    def pane(p):
        p.raised(0, 0, 16, 16, "hull", 3)
        p.rect(1.5, 1.5, 13, 13, ink("graphite", 1))

        def view(u, v):
            if not (2.5 <= u < 13.5 and 2.5 <= v < 13.5):
                return None
            s = u + v
            glint = 2.9 if 11 < s < 13.5 else 2.3 if 14.5 < s < 15.5 else 1.9 - 0.06 * v
            return ink("glass", glint)

        p.shade(view)
        p.rivets(0.5, "hull", 1)

    cube("cabin_glass", Skin("hull", pane, edge=False))

    def deck(p):
        p.raised(0, 0, 16, 16, "graphite", 2.7)
        p.rect(1, 1, 14, 14, ink("graphite", 2.8))
        p.rivets(1.5, "graphite", 1.4)

    cube("landing_tile", Skin("graphite", deck, edge=False), particle="graphite")

    def grate(p):
        p.rect(0, 0, 16, 16, ink("graphite", 2.2))
        p.hazard(0, 0, 16, 16)
        p.raised(1.5, 1.5, 13, 13, "graphite", 2.6)
        p.disc(8, 8, 5.6, ink("steel", 3))
        p.disc(8, 8, 5.1, ink("graphite", 0))
        for r, step in ((4.2, 1.4), (3.7, 0), (2.6, 1.8), (2.1, 0), (1.1, 2.6)):
            p.disc(8, 8, r, ink("steel" if step else "graphite", step))
        p.shade(lambda u, v: ink("steel", 1.6)
                if hypot(u - 8, v - 8) < 5.1 and min(abs(u - 8), abs(v - 8)) < 0.5 else None)

    def skirt(p):
        p.raised(0, 0, 16, 16, "graphite", 2)
        p.hazard(0, 0, 16, 2)
        p.inset(2, 4, 12, 8, "graphite", 1)
        p.vents(3, 5, 10, 5)
        p.raised(0, 13.5, 16, 2.5, "steel", 2)

    cube("launch_pad", Skin("graphite", skirt, edge=False), Skin("graphite", grate, edge=False, name="grate"),
         Skin("graphite"), particle="graphite")


def lights():
    def lens(p):
        p.raised(0, 0, p.w, p.h, "graphite", 2.2)
        p.rivets(0.5, "graphite", 4)

    m = Model("graphite")
    m.box((0, 0, 0), (16, 16, 16), Skin("graphite", lens, edge=False))

    def glow(p):
        p.shade(lambda u, v: ink("lamp", 3.9 - 1.6 * (max(abs(u - p.w / 2), abs(v - p.h / 2)) / (p.w / 2)) ** 3))
        for n in (1, 2):
            p.rect(p.w * n / 3 - 0.25, 0, 0.5, p.h, ink("lamp", 1))

    lit = Skin("lamp", glow, edge=False)
    for low, high, show in (((-0.02, 2, 2), (16.02, 14, 14), "we"), ((2, -0.02, 2), (14, 16.02, 14), "ud"),
                            ((2, 2, -0.02), (14, 14, 16.02), "ns")):
        m.box(low, high, lit, hide="".join(set("nsewud") - set(show)))
    m.save("apron_light")

    m = Model("graphite")
    m.octagon(0, 2, 11, "graphite", cap=Skin("graphite", step=3), base="graphite")
    m.octagon(2, 13, 5, "hull")
    for x, z in ((8, 5.4), (8, 10.6), (5.4, 8), (10.6, 8)):
        m.box((x - 0.5, 4, z - 0.5), (x + 0.5, 11, z + 0.5), "cyan", hide="ud")
    m.octagon(13, 14, 7, "graphite", cap=Skin("graphite", step=3), base="graphite")
    m.octagon(14, 16, 8, "hull", cap=flange("hull", 3, 0.4), base="hull")
    m.save("beacon_post")

    def relay(p):
        p.raised(0, 0, 16, 16, "hull", 3)
        p.rivets(1, "hull", 1)
        p.inset(2.5, 2, 11, 10, "graphite", 1)
        p.raised(4, 13, 8, 1.5, "graphite", 2)

    def arrow(p):
        p.rect(0, 0, p.w, p.h, ink("graphite", 0.9))
        for v in range(1, int(p.h)):
            p.rect(0, v, p.w, 0.5, ink("graphite", 1.3))
        c = p.w / 2

        def test(u, v):
            a = abs(u - c)
            if 0.6 + v <= 5 and a < v - 0.5 and a > v - 2.6 and v < 5:
                return ink("orange", 3.2)
            if a < 0.9 and 1.4 < v < 8:
                return ink("orange", 2.7)
            return None

        p.shade(test)

    def pad(p):
        p.raised(0, 0, 16, 16, "hull", 3)
        p.rivets(1, "hull", 1)
        for r, name, step in ((6, "graphite", 1), (5.5, "graphite", 2.4), (4.4, "cyan", 2), (3.4, "graphite", 1.4),
                              (1.6, "cyan", 3.4)):
            p.disc(8, 8, r, ink(name, step))

    m = Model("hull")
    m.box((0, 0, 0), (16, 16, 16), Skin("hull", relay, edge=False),
          faces={"u": Skin("hull", pad, edge=False, name="pad"), "d": "graphite"})
    screen = Skin("graphite", arrow, edge=False, name="arrow")
    m.box((3.5, 4.5, -0.02), (12.5, 13.5, 16.02), screen, hide="ewud", glow=12)
    m.box((-0.02, 4.5, 3.5), (16.02, 13.5, 12.5), screen, hide="nsud", glow=12)
    m.save("return_relay")


# --- machines -------------------------------------------------------------------------------------


def machines():
    for stage, name in enumerate(("empty", "one", "two", "three", "full")):
        m = Model("hull")
        for low, high in ((0, 3), (13, 16)):
            m.box((0, low, 0), (16, high, 16), "hull", faces={"ud": socket("hull")})
        for x in (0.5, 12.5):
            for z in (0.5, 12.5):
                m.box((x, 3, z), (x + 3, 13, z + 3), "graphite", hide="ud")
        m.octagon(3, 13, 7.5, Skin("glass", step=1.5))
        # The charge rises through the glass core and is readable from every side.
        if stage:
            m.octagon(3.02, 3 + 2.5 * stage, 7.8, Skin("cyan", step=3.2, edge=False), cap=Skin("cyan", step=4, edge=False))
        for n in range(1, 4):
            m.octagon(2.75 + 2.5 * n, 3.25 + 2.5 * n, 8.6, "steel", cap="steel", base="steel")
        m.save(f"quantum_drive_{name}")

        m = Model("graphite")
        for low, high in ((0, 2.5), (13.5, 16)):
            m.box((0, low, 0), (16, high, 16), "graphite", faces={"ud": socket("graphite")})
        for x in (0.5, 13):
            for z in (0.5, 13):
                m.box((x, 2.5, z), (x + 2.5, 13.5, z + 2.5), "steel", hide="ud")
        m.octagon(2.5, 13.5, 8, Skin("graphite", step=1))
        for n in range(4):
            y = 3.9 + 2.5 * n
            m.octagon(y - 0.5, y + 0.5, 11, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
            lit = n < stage
            m.octagon(y + 0.5, y + 2, 10, Skin("cyan", step=3.2, edge=False) if lit else Skin("glass", step=1.8),
                      glow=15 if lit else 0)
        m.octagon(12.4, 13.4, 11, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
        m.save(f"quantum_motor_{name}")

    m = Model("graphite")
    for low, high in ((0, 2), (14, 16)):
        m.box((0, low, 0), (16, high, 16), "graphite", faces={"ud": plate(bore=2.5)})
    for x in (0.5, 13):
        for z in (0.5, 13):
            m.box((x, 2, z), (x + 2.5, 14, z + 2.5), "hull", hide="ud")
    m.octagon(2, 14, 5, Skin("cyan", step=3.2, edge=False))
    for n in range(4):
        y = 2.75 + 2.9 * n
        m.octagon(y, y + 1.7, 11.5, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
    m.save("accelerator_coil")


# --- rocket ---------------------------------------------------------------------------------------


def tanks():
    def slot(p):
        """The gauge well. The level itself is a separate lit strip."""
        c = p.w / 2
        p.inset(c - 1.25, 2, 2.5, p.h - 4, "graphite", 1)
        for n in range(1, 4):
            p.rect(c + 1.5, 2 + (p.h - 4) * n / 4, 0.75, 0.5, ink("hull", 1))

    for level, name in enumerate(("empty", "partial", "full")):
        m = Model("hull")
        for low, high in ((0, 1.5), (14.5, 16)):
            m.octagon(low, high, 16, "graphite", cap=flange("graphite", 2.6, 0.3), base=flange("graphite", 2.6, 0.3))
        m.octagon(1.5, 14.5, 15, Skin("hull", slot), diagonal=Skin("hull", lambda p: p.rivets(0.75, "hull", 1), name="d"))
        for y in (2.25, 12.75):
            m.octagon(y, y + 1, 15.4, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
        if level:
            top = 3.75 + 4.25 * level
            m.box((0.45, 3.9, 7.25), (15.55, top, 8.75), Skin("cyan", edge=False), hide="nsud")
            m.box((7.25, 3.9, 0.45), (8.75, top, 15.55), Skin("cyan", edge=False), hide="ewud")
        m.save(f"rocket_tank_{name}")


def engines():
    m = Model("steel")
    m.octagon(14, 16, 15, "graphite", cap=flange("steel", 2.4, 0.45), base=Skin("graphite", step=1))
    m.octagon(9.5, 14, 7.5, "steel")
    m.octagon(11.5, 12.75, 9.5, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
    bell(m, [(8.25, 9.5, 6.5), (6.75, 8.25, 8.5), (5, 6.75, 10.5), (3, 5, 12.25), (1, 3, 13.5), (0, 1, 14.5)])
    for sign in (-1, 1):
        for axis, lean, x, z in (("z", -sign, 8 + 5.9 * sign, 8), ("x", sign, 8, 8 + 5.9 * sign)):
            turn = (axis, 9 * lean, (x, 10, z))
            m.box((x - 0.5, 6.25, z - 0.5), (x + 0.5, 10.5, z + 0.5), Skin("steel", step=3.3), turn=turn, hide="u")
            m.box((x - 0.8, 10, z - 0.8), (x + 0.8, 14.1, z + 0.8), "graphite", turn=turn, hide="u")
    m.save("rocket_engine")

    def crown(p):
        p.raised(0, 0, 16, 16, "graphite", 2.5)
        for x in (0.5, 12.5):
            for y in (0.5, 12.5):
                p.rect(x, y, 3, 3, ink("orange", 2.3))
                p.rect(x + 1, y + 1, 1, 1, ink("graphite", 1))
        for r, name, step in ((6.2, "steel", 3.4), (5.7, "steel", 2), (3.6, "steel", 3.2), (3.1, "graphite", 0.4)):
            p.disc(8, 8, r, ink(name, step))

    m = Model("graphite")
    m.box((0, 13, 0), (16, 16, 16), "graphite", faces={"u": Skin("graphite", crown, edge=False)})
    m.octagon(9, 13, 10, "steel")
    m.octagon(11.25, 12.25, 10.6, Skin("cyan", edge=False))
    # Four copper feeds run out to the outboard nozzles.
    for axis in "xz":
        low, high = ([0, 8.75, 6], [16, 11, 10]) if axis == "x" else ([6, 8.75, 0], [10, 11, 16])
        m.box(low, high, "copper")
    bell(m, [(7.75, 9, 9), (6.25, 7.75, 11), (4.5, 6.25, 12.75), (2.5, 4.5, 14.25), (0.9, 2.5, 15.25), (0, 0.9, 16)])
    m.save("heavy_thruster")

    m = Model("hull")
    m.octagon(13, 16, 13, "hull", cap=flange("hull", 3, 0.4), base=Skin("hull", step=1.5))
    m.octagon(10.9, 13, 8, "steel")
    for low, high in (([0, 8.75, 6.5], [16, 11, 9.5]), ([6.5, 8.75, 0], [9.5, 11, 16])):
        m.box(low, high, "copper")
    m.octagon(8.5, 11.25, 9.5, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
    bell(m, [(7, 8.5, 7.5), (5, 7, 9), (2.75, 5, 10.5), (0.9, 2.75, 11.75), (0, 0.9, 12.75)])
    m.save("engine_bell")

    m = Model("steel")
    for low, high in ((0, 2), (14, 16)):
        m.octagon(low, high, 16, "graphite", cap=flange("graphite", 2.6, 0.36), base=flange("graphite", 2.6, 0.36))
    m.octagon(2, 14, 10, "steel")
    m.octagon(3.5, 12.5, 12.5, "steel", cap=Skin("steel", step=3), base=Skin("steel", step=1.2))
    for y in (4.5, 7.25, 10):
        m.octagon(y, y + 1.5, 13.5, "copper", cap=Skin("copper", step=3), base=Skin("copper", step=1))
    for x in (1.9, 12.7):
        for z in (1.9, 12.7):
            m.box((x, 2, z), (x + 1.4, 14, z + 1.4), "graphite", hide="ud")
    m.save("pressure_chamber")


def cabin():
    def window(p):
        p.raised(0, 0, p.w, p.h, "hull", 3)
        x, y, w, h = 0.75, 0.75, p.w - 1.5, p.h - 1.5
        p.rect(x, y, w, h, ink("graphite", 1))
        p.shade(lambda u, v: ink("glass", 3 if 2.6 < u + v < 4 else 2 - 0.1 * v)
                if x + 0.5 <= u < x + w - 0.5 and y + 0.5 <= v < y + h - 0.5 else None)

    m = Model("hull")
    m.octagon(0, 1.5, 16, "graphite", cap=Skin("graphite", step=3), base=flange("graphite", 2.6, 0.5))
    m.octagon(1.5, 4.5, 15.4, "hull", cap=Skin("hull", step=4))
    m.octagon(2.5, 3.25, 15.6, "orange", cap="orange", base="orange")
    m.octagon(4.5, 9, 14.6, Skin("hull", window), cap=Skin("hull", step=4))
    for low, high, width in ((9, 10.25, 14.2), (10.25, 11.5, 12.8), (11.5, 12.6, 10.8), (12.6, 13.6, 8.4)):
        m.octagon(low, high, width, "hull", cap=Skin("hull", step=3.6))
    m.octagon(13.6, 14.6, 5.6, "graphite", cap=Skin("graphite", step=3))
    m.octagon(14.6, 16, 2, "orange", cap=Skin("orange", step=3.4), glow=8)
    m.save("rocket_cockpit")

    def shell(p):
        p.raised(0, 0, 16, 16, "hull", 3)
        p.rivets(1, "hull", 1)
        p.rect(0, 11.5, 16, 1, ink("orange", 2.2))

    def lining(p):
        p.raised(0, 0, 16, 16, "hull", 3.4)
        p.rect(0, 0, 2, 16, ink("graphite", 1.6))
        p.rect(14, 0, 2, 16, ink("graphite", 1.6))
        p.raised(5, 1, 6, 14, "hull", 2.7)
        p.raised(6.5, 7, 3, 1, "orange", 2.4)

    m = Model("hull")
    for x, hidden in ((0, "w"), (14.5, "e")):
        outer, inner = Skin("hull", shell, edge=False), Skin("hull", lining, edge=False)
        m.box((x, 0, 0), (x + 1.5, 16, 16), "graphite", faces={hidden: outer, "ew".replace(hidden, ""): inner})
        # Two full-height light strips guide the crew through the opening.
        lip = 1.5 if x == 0 else 14.3
        for z in (2.6, 12.9):
            m.box((lip, 0, z), (lip + 0.2, 16, z + 0.5), Skin("cyan", edge=False), hide="ud")
    m.save("boarding_hatch")

    # Pedestal, bucket and a reclined back with a four point harness.
    def harness(p):
        for x in (p.w * 0.24, p.w * 0.76 - 1):
            p.rect(x, 0, 1, p.h, ink("orange", 2.3))
            p.rect(x, 0, 0.5, p.h, ink("orange", 3))
        p.rect(p.w / 2 - 1, p.h - 2, 2, 1.5, ink("steel", 3.4))

    def quilt(p):
        for n in range(1, 3):
            p.rect(0.5, p.h * n / 3, p.w - 1, 0.5, ink("seat", 1))

    m = Model("graphite")
    m.octagon(0, 1, 9, "graphite", cap=Skin("graphite", step=3), base="graphite")
    m.octagon(1, 3, 4, "steel")
    m.box((2.5, 3, 2.5), (13.5, 4, 13), "hull")
    m.box((3, 4, 2.5), (13, 6, 12), "seat", faces={"u": Skin("seat", quilt)})
    back = ("x", -8, (8, 5, 12))
    m.box((3, 4.5, 11.5), (13, 14, 13), "seat", faces={"n": Skin("seat", harness)}, turn=back)
    m.box((2.5, 4, 13), (13.5, 14.25, 13.8), "hull", turn=back)
    m.box((5, 13, 11.2), (11, 15.6, 13.3), "seat", turn=back)
    for x in (2, 12.5):
        m.box((x, 4, 9), (x + 1.5, 8, 10.5), "steel", hide="d")
        m.box((x, 8, 4.5), (x + 1.5, 9, 11.5), "graphite")
        m.box((x + 0.25, 9, 5), (x + 1.25, 9.1, 6.5), Skin("cyan", edge=False), hide="d")
    m.save("crew_seat")


def slope(m, style, x0, x1, z0, y0, run, steps, trim=None, lift=0.0):
    """A solid 45 degree ramp rising towards +z. Steps stay hidden behind the face."""
    size = run / steps
    side = Skin(style.mat, style.art, edge=False, place=True, name="side")
    for n in range(steps):
        z = z0 + n * size
        m.box((x0 + 0.02, y0, z), (x1 - 0.02, y0 + (n + 1) * size - size, z + size) if n else
              (x1 - 0.02, y0 + 0.05, z + size), side, hide="uns")
    for n in range(1, 8):
        # Fine steps close the tips, which the strip below cannot reach.
        fine = size / 8
        for start in (0, run - size):
            z = start + n * fine
            m.box((x0, y0 + max(0, start - size), z0 + z), (x1, y0 + z + fine / 2, z0 + z + fine), side, hide="unsd")
    m.box((x0, y0, z0 + run), (x1, y0 + run, z0 + run), Skin(style.mat, style.art, edge=False, name="back"),
          hide="newud")
    long, cy, cz = run * 2**0.5, y0 + run / 2, z0 + run / 2
    thick = size / 2**0.5 + 0.05
    turn = ("x", -45, (8, cy, cz))
    # A core strip closes the notches, then one unbroken sheet covers the ramp.
    m.box((x0, cy - thick, cz - long / 2 + thick), (x1, cy, cz + long / 2 - thick),
          Skin(style.mat, edge=False, step=BASE[style.mat] - 0.15), hide="ud", turn=turn)
    m.box((x0, cy + lift, cz - long / 2), (x1, cy + lift, cz + long / 2), trim or Skin(style.mat),
          hide="nsewd", turn=turn)


def panels():
    m = Model("hull", occlusion=False)
    slope(m, Skin("hull"), 0, 16, 0, 0, 16, 8,
          trim=Skin("hull", lambda p: p.rivets(1.5, "hull", 1), name="ramp"))
    m.save("rocket_fairing")

    m = Model("hull")
    m.box((4, 0, 0), (12, 1, 6), "graphite")
    m.box((6, 1, 1), (10, 2.5, 5), "steel", hide="d")
    slope(m, Skin("hull"), 7, 9, 1, 2.5, 13, 7)
    long = 13 * 2**0.5
    m.box((6.6, 8.4, 7.5 - long / 2 + 0.6), (9.4, 9.3, 7.5 + long / 2 - 0.3), "orange", turn=("x", -45, (8, 9, 7.5)))
    m.box((5.5, 2, 14), (10.5, 16, 16), "graphite")
    m.box((6.5, 1.5, 4), (9.5, 2.5, 14), "graphite")
    m.save("rocket_fin")


def structure():
    def jaw(p):
        p.raised(0, 0, p.w, p.h, "graphite", 2)
        for x in (0.75, p.w - 2.75):
            for y in (0.75, p.h - 2.75):
                p.raised(x, y, 2, 2, "orange", 2.3)

    m = Model("graphite")
    m.box((3, 3, 3), (13, 13, 13), Skin("graphite", jaw, edge=False))
    for axis in range(3):
        low, high = [5.5] * 3, [10.5] * 3
        for a, b in ((0, 3), (13, 16)):
            low[axis], high[axis] = a, b
            m.box(low, high, "steel")
        low, high = [3.75] * 3, [12.25] * 3
        for a, b in ((0, 1.25), (14.75, 16)):
            low[axis], high[axis] = a, b
            m.box(low, high, plate())
    m.save("booster_clamp")

    def bolts(p):
        c = p.w / 2
        p.raised(c - 1, 0.5, 2, p.h - 1, "steel", 2.6)

    m = Model("graphite")
    for low, high in ((0, 3), (13, 16)):
        m.octagon(low, high, 16, "graphite", cap=flange("graphite", 2.6, 0.5), base=flange("graphite", 2.6, 0.5))
    m.octagon(3, 13, 14.4, Skin("hull", bolts), diagonal=Skin("hull", bolts, name="bolts"))
    m.octagon(7.25, 8.75, 15, "orange", cap="orange", base=Skin("orange", step=1))
    m.save("interstage")

    def deck(p):
        p.raised(0, 0, 16, 16, "graphite", 2.5)
        p.hazard(1, 1, 14, 14)
        p.raised(2.5, 2.5, 11, 11, "hull", 3)
        p.rect(7.5, 4, 1, 8, ink("graphite", 2))
        p.rect(4, 7.5, 8, 1, ink("graphite", 2))
        p.disc(8, 8, 2, ink("graphite", 2))
        p.disc(8, 8, 1.3, ink("orange", 2.4))

    m = Model("graphite")
    m.box((0, 0, 0), (16, 2.5, 16), "graphite")
    m.octagon(2.5, 12, 6, "steel")
    m.octagon(5, 9.5, 7.5, "hull", cap=Skin("hull", step=4), base=Skin("hull", step=1.5))
    for x in (0.5, 13):
        for z in (0.5, 13):
            m.box((x, 2.5, z), (x + 2.5, 12, z + 2.5), "steel", hide="ud")
    m.box((0, 12, 0), (16, 15, 16), "graphite", faces={"u": Skin("graphite", deck, edge=False)})
    for x in (0, 13.5):
        for z in (0, 13.5):
            m.box((x, 15, z), (x + 2.5, 16, z + 2.5), "orange", hide="d")
    m.save("payload_rack")

    def door(p):
        p.raised(0, 0, p.w, p.h, "hull", 3)
        for n in range(3):
            p.raised(1 + n * (p.w - 2) / 3, 1, (p.w - 2) / 3, p.h - 2, "hull", 2.8)

    def lid(p):
        p.raised(0, 0, 16, 16, "graphite", 2.5)
        p.raised(2.5, 2.5, 11, 11, "hull", 3)
        p.raised(6, 6, 4, 4, "graphite", 2)
        p.rect(7, 7.5, 2, 1, ink("orange", 2.4))

    m = Model("hull")
    top = Skin("graphite", lid, edge=False)
    for low, high in ((0, 2), (14, 16)):
        m.box((0, low, 0), (16, high, 16), "graphite", faces={"ud": top})
    m.box((1, 2, 1), (15, 14, 15), Skin("hull", door, edge=False), hide="ud")
    for x in (0, 13.5):
        for z in (0, 13.5):
            m.box((x, 2, z), (x + 2.5, 14, z + 2.5), "graphite", hide="ud")
    m.box((5.5, 7.25, 0.4), (10.5, 8.75, 15.6), "orange", hide="ew")
    m.box((0.4, 7.25, 5.5), (15.6, 8.75, 10.5), "orange", hide="ns")
    m.save("cargo_module")


def avionics():
    def console(p):
        p.raised(0, 0, p.w, p.h, "hull", 3)
        p.inset(1, 0.75, p.w - 2, 8.5, "graphite", 0.8)
        for n in range(5):
            p.raised(1.5 + n * 2.5, 10.25, 1.75, 1.25, "orange" if n == 0 else "graphite", 2.5)

    def display(p):
        """Orbit plot on the left, telemetry bars on the right."""
        p.rect(0, 0, p.w, p.h, ink("glass", 0.6))
        for u in range(1, int(p.w), 2):
            p.rect(u, 0, 0.5, p.h, ink("glass", 1.3))
        for v in range(1, int(p.h), 2):
            p.rect(0, v, p.w, 0.5, ink("glass", 1.3))

        def plot(u, v):
            q = hypot(u - 3.6, v - 3.5)
            if q < 1.4:
                return ink("cyan", 1.6 + (1.4 if u + v < 7 else 0))
            if 2.4 < q < 2.95:
                return ink("cyan", 3)
            return None

        p.shade(plot)
        p.rect(5.4, 1.6, 1, 1, ink("orange", 3))
        for n, w in enumerate((3.5, 2, 3, 1.5)):
            p.rect(7.5, 1 + n * 1.5, w, 0.5, ink("orange" if n == 3 else "cyan", 3))

    def lid(p):
        p.raised(0, 0, p.w, p.h, "graphite", 2.6)
        p.inset(3, 3, p.w - 6, p.h - 6, "graphite", 1.2)
        p.vents(4, 4, p.w - 8, 5)

    m = Model("hull")
    m.box((0, 0, 0), (16, 1.5, 16), "graphite")
    m.box((0.75, 1.5, 0.75), (15.25, 14, 15.25), Skin("hull", console, edge=False), hide="ud")
    m.box((0, 14, 0), (16, 16, 16), "graphite", faces={"u": Skin("graphite", lid, edge=False)})
    screen = Skin("glass", display, edge=False)
    m.box((2.25, 5.25, 0.7), (13.75, 12.75, 15.3), screen, hide="ewud", glow=12)
    m.box((0.7, 5.25, 2.25), (15.3, 12.75, 13.75), screen, hide="nsud", glow=12)
    m.save("flight_computer")

    m = Model("copper")
    for axis in "xyz":
        m.octagon(3.25, 12.75, 8, "copper", axis=axis, cap=Skin("copper", step=2.6), base=Skin("copper", step=1.6))
        m.octagon(0, 16, 5.5, Skin("copper", step=2.4), axis=axis)
        for low, high in ((0, 1.25), (14.75, 16)):
            m.octagon(low, high, 8, "steel", axis=axis, cap=flange("steel", 2.6, 0.45), base=flange("steel", 2.6, 0.45))
    m.save("fuel_manifold")

    def mount(p):
        p.raised(0, 0, p.w, p.h, "graphite", 2.2)
        p.rivets(0.5, "steel", 3)

    def casing(p):
        p.raised(0, 0, p.w, p.h, "hull", 3)
        p.rect(0, p.h - 2, p.w, 0.75, ink("orange", 2.3))

    m = Model("hull")
    for low, high in ((0, 1.5), (14.5, 16)):
        m.box((1, low, 1), (15, high, 15), "graphite", faces={"ud": plate()})
    m.box((2, 1.5, 2), (14, 14.5, 14), Skin("hull", casing, edge=False), hide="ud")
    pod = Skin("graphite", mount, edge=False)
    m.box((4, 3.5, 1.2), (12, 12.5, 14.8), pod, hide="ew")
    m.box((1.2, 3.5, 4), (14.8, 12.5, 12), pod, hide="ns")
    for axis in "xz":
        m.octagon(0, 16, 4, "steel", axis=axis, cap=THROAT, base=THROAT)
        for y in (4, 10):
            low, high = [6.75, y, 6.75], [9.25, y + 2, 9.25]
            low[AXES.index(axis)], high[AXES.index(axis)] = 0.4, 15.6
            m.box(low, high, "steel", faces={"ud": THROAT})
    m.save("reaction_control_unit")


def exterior():
    m = Model("graphite")
    m.octagon(0, 1.25, 14, "graphite", cap=Skin("graphite", step=3), base=flange("graphite", 2.4))
    m.octagon(1.25, 2.5, 8, "steel", cap=Skin("steel", step=3))
    m.octagon(2.5, 9, 3.6, Skin("steel", step=3.4))
    m.octagon(7.5, 14, 6.4, "hull", base=Skin("hull", step=1.5))
    m.octagon(8.5, 9.5, 6.8, "orange", cap="orange", base=Skin("orange", step=1))
    m.box((1, 14, 1), (15, 16, 15), "graphite", faces={"u": plate(bore=2)})
    # Folding braces from the collar out to the corners of the mount plate.
    for sign in (-1, 1):
        x = 8 + 4.2 * sign
        m.box((x - 0.6, 8, 7.4), (x + 0.6, 15, 8.6), "steel", hide="ud", turn=("z", -35 * sign, (x, 11.5, 8)))
        m.box((7.4, 8, x - 0.6), (8.6, 15, x + 0.6), "steel", hide="ud", turn=("x", 35 * sign, (8, 11.5, x)))
    m.save("landing_leg")

    def ribs(p):
        if p.w > 4:
            for y in (1.5, 5.5, 9.5):
                p.inset(1.5, y, p.w - 3, 2.5, "hull", 2.2)

    m = Model("hull")
    for low, high in ((0, 1.5), (14.5, 16)):
        m.box((0, low, 0), (16, high, 16), "graphite", faces={"ud": plate()})
    for n in range(5):
        x = 1.5 + 3 * n
        m.box((x, 1.5, 1.25), (x + 1, 14.5, 14.75), Skin("hull", ribs), hide="ud")
    for y in (3.25, 7.25, 11.25):
        for z in (0.5, 14):
            m.box((0.75, y, z), (15.25, y + 1.5, z + 1.5), "copper")
    m.save("thermal_radiator")

    def lens(p):
        p.shade(lambda u, v: ink("orange", 3.9 - 1.5 * abs(v / p.h * 2 - 1) - (0.5 if int(v * 2) % 3 == 0 else 0)))

    m = Model("graphite")
    m.octagon(0, 2, 14, "graphite", cap=Skin("graphite", step=3), base="graphite")
    m.octagon(2, 3.5, 11, "steel", cap=Skin("steel", step=3))
    m.octagon(3.5, 11, 7.5, Skin("orange", lens, edge=False), glow=15)
    for x in (3.4, 11.6):
        for z in (3.4, 11.6):
            m.box((x, 3.5, z), (x + 1, 11, z + 1), "graphite", hide="ud")
    m.octagon(11, 12.5, 11, "graphite", cap=Skin("graphite", step=3), base=Skin("graphite", step=1))
    m.octagon(12.5, 13.75, 7, "graphite", cap=Skin("graphite", step=3))
    m.octagon(13.75, 16, 2, "steel", cap=Skin("steel", step=3))
    m.save("navigation_beacon")


# --- geology --------------------------------------------------------------------------------------


def geology():
    """Sixteen pixel stone in the game's own style: a few flat tones, no gradients."""
    stone = {
        "regolith": [(128, 125, 121), (143, 140, 135), (156, 153, 147), (168, 165, 159), (181, 178, 171)],
        "meteorite": [(38, 36, 40), (50, 47, 51), (61, 57, 60), (73, 68, 69), (88, 81, 79)],
    }
    crystal = {
        "regolith": ("lunar_prism", [(74, 98, 116), (122, 155, 174), (176, 207, 220), (222, 240, 246), (255, 255, 255)]),
        "meteorite": ("stellar_ore", [(104, 66, 24), (160, 108, 44), (214, 160, 78), (246, 207, 128), (255, 242, 200)]),
    }
    shard = [".34.", ".243", "1231", "121."]
    flake = [".34", "243", "121"]
    for name, tones in stone.items():
        rnd = Random(zlib.crc32(name.encode()))
        grid = [[2] * 16 for _ in range(16)]
        for tone, count, length in ((1, 15, 4), (3, 15, 4), (0, 6, 3), (4, 6, 2)):
            for _ in range(count):
                x, y = rnd.randrange(16), rnd.randrange(16)
                for n in range(rnd.randint(2, length)):
                    grid[(y + (n == length - 1)) % 16][(x + n) % 16] = tone
        im = Image.new("RGB", (16, 16))
        for y in range(16):
            for x in range(16):
                im.putpixel((x, y), tones[grid[y][x]])
        im.save(TEXTURES / f"{name}.png", optimize=True)
        ore, gems = crystal[name]
        stamp = shard if name == "regolith" else flake
        spots = ((2, 1), (10, 3), (5, 7), (12, 10), (1, 11)) if name == "regolith" else \
                ((3, 1), (11, 2), (7, 6), (1, 8), (12, 10), (5, 12))
        for sx, sy in spots:
            for j, row in enumerate(stamp):
                for i, c in enumerate(row):
                    if c == ".":
                        continue
                    im.putpixel(((sx + i) % 16, (sy + j) % 16), gems[int(c)])
            # A dark lower edge seats each crystal in the rock.
            im.putpixel(((sx + 1) % 16, (sy + len(stamp)) % 16), tones[0])
            im.putpixel(((sx + 2) % 16, (sy + len(stamp)) % 16), tones[0])
        im.save(TEXTURES / f"{ore}.png", optimize=True)


def particles():
    """Plain material swatches for break particles and the Hangar's far view."""
    for name in ("hull", "graphite", "steel", "copper"):
        p = Skin(name, edge=False).paint(8, 8)
        im = Image.new("RGB", (p.pw, p.ph))
        for j, row in enumerate(p.px):
            for i, c in enumerate(row):
                im.putpixel((i, j), tuple(max(0, min(255, round(n))) for n in c))
        im.save(TEXTURES / f"{name}.png", optimize=True)


def bake():
    TEXTURES.mkdir(parents=True, exist_ok=True)
    for step in (particles, skins, lights, machines, tanks, engines, cabin, panels, structure, avionics, exterior,
                 geology):
        step()


if __name__ == "__main__":
    bake()
