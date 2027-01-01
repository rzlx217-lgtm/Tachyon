"""The quest book's pictures, drawn from nothing but the shapes below.

    python tachyon/art/quest_book.py [<out folder>]

The book is an engineer's drawing board. A quest that cannot be started yet is a drawing on
blueprint paper; once it opens it is built, in andesite, then copper while it is worked on, then
brass. Round and six-sided quests are hubs with a cogwheel that turns behind them.

Writes `nodes.png`, `cogs.png`, `cogs_large.png`, `chevrons.png`, `glow.png` and `parts.png` in the book's GUI textures. Their
cells are read by `crates/horizon-quests/src/hq_book.rs` (`node_cell`, `chevron_cell`) and `hq_look.rs` (`cog_cell`, `glow_cell`,
`Part`): change both together. Nothing here comes from the Create mod: only its materials are alike.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

OUT = Path(__file__).resolve().parents[1] / "content/horizon_quests/assets/horizon_quests/textures/gui"
CELL = 64
# Samples across one pixel.
FINE = 4

# Rows of nodes.png. How far inside its edge a shape's face starts, in units of a 32-unit cell:
# `face_share` in hq_book.rs says the same.
SHAPES = {"square": 3.2, "circle": 3.0, "diamond": 2.7, "hexagon": 3.0}
# The materials, in the order of the columns of nodes.png after the blueprint's.
ANDESITE, COPPER, BRASS = (150, 155, 146), (201, 112, 76), (228, 178, 84)
METALS = [ANDESITE, COPPER, BRASS]
EDGE = np.array((18, 14, 16), float)
# The blueprint: its paper inside a drawing, and its ink.
PAPER, INK = np.array((30, 66, 116), float), np.array((178, 214, 255), float)
FACE_TOP, FACE_BOTTOM = np.array((88, 77, 73), float), np.array((52, 44, 45), float)

# Columns of glow.png, for a round and for a square node.
GLOWS = [
    ((6, 12, 26), 0.62),  # shadow
    ((206, 226, 255), 0.34),  # available
    ((255, 140, 84), 0.50),  # in progress
    ((255, 210, 96), 0.85),  # rewards to claim
    ((214, 240, 255), 0.80),  # under the pointer
    ((255, 196, 92), 0.26),  # done
]
# The third row: wide hazes behind the canvas.
HAZES = [((120, 176, 255), 0.17), ((8, 18, 44), 0.34)]

# A cogwheel's teeth, small (round quests) and large (six-sided ones), and how many pictures
# carry it on by one tooth.
TEETH = [8, 16]
TURNS = 16
# The game leaves out a GUI picture over 1024 by 512, without a word: ten wheels of 96 to a row fit.
COG, COG_ROW = 96, 10


def grid(width, height):
    """The middles of an image's samples, in pixels."""
    x = (np.arange(width * FINE) + 0.5) / FINE
    y = (np.arange(height * FINE) + 0.5) / FINE
    return np.meshgrid(x, y)


def settle(rgb, alpha):
    """Samples (colour 0 to 255, alpha 0 to 1) to an 8-bit picture, each pixel their mean."""
    h, w = alpha.shape[0] // FINE, alpha.shape[1] // FINE

    def mean(a):
        return a.reshape(h, FINE, w, FINE).mean(axis=(1, 3))

    a = mean(alpha)
    safe = np.where(a > 0, a, 1)
    out = [np.clip(mean(rgb[..., i] * alpha) / safe, 0, 255) * (a > 0) for i in range(3)]
    return Image.fromarray(np.rint(np.dstack([*out, a * 255])).astype(np.uint8), "RGBA")


def mix(a, b, t):
    t = np.clip(t, 0, 1)[..., None]
    return np.asarray(a, float) + (np.asarray(b, float) - np.asarray(a, float)) * t


def inside(shape, x, y):
    """How far (x, y) from the centre is inside the shape's edge; 16 is the cell's side."""
    x, y = np.abs(x), np.abs(y)
    if shape == "square":
        corner = 2.0
        dx, dy = np.maximum(x - 16 + corner, 0), np.maximum(y - 16 + corner, 0)
        return np.where((dx > 0) & (dy > 0), corner - np.hypot(dx, dy), 16 - np.maximum(x, y))
    if shape == "circle":
        return 16 - np.hypot(x, y)
    if shape == "diamond":
        return (16 - x - y) / np.sqrt(2)
    return 16 * np.sqrt(3) / 2 - np.maximum(y, x * np.sqrt(3) / 2 + y / 2)


def rivets(shape):
    """Where a frame's rivets sit."""
    if shape == "square":
        return [(sx * 13.9, sy * 13.9) for sx in (-1, 1) for sy in (-1, 1)]
    if shape == "diamond":
        return [(0, -13.4), (0, 13.4), (-13.4, 0), (13.4, 0)]
    if shape == "hexagon":
        return [(13.9 * np.cos(a), 13.9 * np.sin(a)) for a in np.arange(6) * np.pi / 3]
    return []


def built(shape, metal, x, y):
    """A node's frame in `metal` round its dark face."""
    depth, ring = inside(shape, x, y), SHAPES[shape]
    # Light from above, a little from the left; the ring is bevelled: lit outside, dark inside.
    light = 0.86 - 0.26 * (y * 0.85 + x * 0.35) / 16
    across = (depth - 0.8) / (ring - 0.8)
    light = light + np.where(across < 0.34, 0.26, np.where(across > 0.72, -0.24, 0.0))
    rgb = np.clip(np.asarray(metal, float) * light[..., None], 0, 255)
    for rx, ry in rivets(shape):
        r = np.hypot(x - rx, y - ry)
        rgb = np.where((r < 1.15)[..., None], np.asarray(metal) * 0.52, rgb)
        r = np.hypot(x - rx + 0.25, y - ry + 0.3)
        rgb = np.where((r < 0.7)[..., None], np.minimum(np.asarray(metal) * 1.3, 255), rgb)
    # The face: dark iron, woven, with the ring's shadow along its top.
    face = mix(FACE_TOP, FACE_BOTTOM, (y + 13) / 26)
    weave = ((np.floor(x) + np.floor(y)) % 2) * 5.0 - 2.5
    shade = np.clip((depth - ring) / 2.2, 0, 1)
    face = (face + weave[..., None]) * (0.55 + 0.45 * shade)[..., None]
    rgb = np.where((depth > ring)[..., None], face, rgb)
    seam = (depth < 0.8) | ((depth > ring - 0.45) & (depth < ring + 0.25))
    rgb = np.where(seam[..., None], EDGE, rgb)
    return rgb, (depth > 0).astype(float)


def drawn(shape, x, y):
    """A node on the blueprint: an inked outline, a dashed one inside it, a light wash."""
    depth, ring = inside(shape, x, y), SHAPES[shape]
    turn = np.arctan2(y, x) / (2 * np.pi)
    dash = (turn * 28) % 1 < 0.58
    line = ((depth > 0.25) & (depth < 1.25)) | ((depth > ring) & (depth < ring + 0.55) & dash)
    hatch = ((x + y) % 4 < 0.55) & (depth > 1.25) & (depth < ring)
    rgb = np.where(line[..., None], INK, np.where(hatch[..., None], mix(PAPER, INK, x * 0 + 0.45), PAPER))
    alpha = np.where(line, 0.92, np.where(depth > 0.25, 0.80, 0.0))
    return rgb, alpha


def sheet(width, height, cells):
    """A sheet of square cells: `cells` yields (column, row, side, picture)."""
    out = Image.new("RGBA", (width, height))
    for column, row, side, picture in cells:
        out.paste(picture, (column * side, row * side))
    return out


def nodes():
    px, py = grid(CELL, CELL)
    x, y = px / CELL * 32 - 16, py / CELL * 32 - 16
    for row, shape in enumerate(SHAPES):
        yield 0, row, CELL, settle(*drawn(shape, x, y))
        for column, metal in enumerate(METALS, 1):
            yield column, row, CELL, settle(*built(shape, metal, x, y))


def tooth(teeth, r, angle):
    """How far inside a cogwheel's rim a point is; the wheel's teeth reach 1."""
    root, top = (0.80, 0.985) if teeth == 8 else (0.865, 0.985)
    # 0 in a tooth's middle, 0.5 between two.
    t = np.abs(((angle / (2 * np.pi) * teeth) + 0.5) % 1 - 0.5)
    # A tooth narrows to its tip.
    half = 0.29 - 0.07 * np.clip((r - root) / (top - root), 0, 1)
    sideways = (half - t) * 2 * np.pi / teeth * r
    return np.maximum(root - r, np.minimum(top - r, sideways))


def cog(teeth, metal, step, x, y):
    """A cogwheel turned by `step` of TURNS towards the next tooth; `metal` None: on the blueprint."""
    r = np.hypot(x, y)
    angle = np.arctan2(y, x) - step / TURNS * 2 * np.pi / teeth
    depth = tooth(teeth, r, angle)
    if metal is None:
        line = (depth > 0.0) & (depth < 0.045)
        rgb = np.where(line[..., None], INK, PAPER)
        return rgb, np.where(line, 0.62, np.where(depth > 0, 0.34, 0.0))
    light = 0.80 - 0.22 * (y * 0.85 + x * 0.35)
    light = light + np.where((depth > 0.045) & (depth < 0.085), 0.20, 0.0)
    # Spokes show the turning where the hub leaves room: one a tooth, so that a turn by one tooth
    # ends where it began.
    spoke = np.abs(((angle / (2 * np.pi) * teeth) + 0.5) % 1 - 0.5) < 0.2
    light = light - np.where((r < 0.79) & ~spoke, 0.20, 0.0)
    rgb = np.clip(np.asarray(metal, float) * light[..., None], 0, 255)
    rgb = np.where((depth < 0.045)[..., None], EDGE, rgb)
    return rgb, (depth > 0).astype(float)


def cogs(teeth):
    """A sheet for one size of wheel: every turn of each metal, in turn, then the drawn one, which
    does not turn."""
    px, py = grid(COG, COG)
    x, y = px / COG * 2 - 1, py / COG * 2 - 1
    pictures = [(metal, step) for metal in METALS for step in range(TURNS)] + [(None, 0)]
    for k, (metal, step) in enumerate(pictures):
        yield k % COG_ROW, k // COG_ROW, COG, settle(*cog(teeth, metal, step, x, y))


# The marks a belt carries, in the order of `LINE_COLOURS` in hq_book.rs: resting, both quests done,
# what the quest pointed at needs, what it opens, and a belt that is only drawn.
MARKS = [(196, 192, 182), (255, 214, 120), (96, 214, 240), (255, 222, 84), (150, 190, 236)]
MARK, WAYS, ACROSS = 32, 32, 16


def chevrons():
    """Two rows a colour: a chevron pointing each of 32 ways, clockwise from the right. Then the beads."""
    px, py = grid(MARK, MARK)
    x, y = px / MARK * 2 - 1, py / MARK * 2 - 1

    def cell(colour, depth, alpha):
        rgb = np.where((depth < 0.13)[..., None], EDGE, np.array(colour, float))
        return settle(rgb, np.where(depth > 0, alpha, 0.0))

    for k, colour in enumerate(MARKS):
        alpha = 0.55 if k == 4 else 1.0
        for way in range(WAYS):
            turn = way / WAYS * 2 * np.pi
            along, off = x * np.cos(turn) + y * np.sin(turn), np.abs(y * np.cos(turn) - x * np.sin(turn))
            # Inside: between two slanted lines, and not too far to the side.
            depth = np.minimum(0.34 - np.abs(along + off * 0.9 - 0.22), 0.80 - off)
            yield way % ACROSS, k * 2 + way // ACROSS, MARK, cell(colour, depth, alpha)
        yield k, len(MARKS) * 2, MARK, cell(colour, 0.9 - np.hypot(x, y), alpha)


def glows():
    px, py = grid(CELL, CELL)
    x, y = px / CELL * 32 - 16, py / CELL * 32 - 16

    def cell(colour, alpha):
        return settle(np.broadcast_to(np.array(colour, float), (*alpha.shape, 3)), alpha)

    for row in range(2):
        r = (np.abs(x) ** 6 + np.abs(y) ** 6) ** (1 / 6) if row else np.hypot(x, y)
        t = np.clip((16 - r) / 9, 0, 1)
        for column, (colour, strength) in enumerate(GLOWS):
            yield column, row, CELL, cell(colour, strength * t * t * (3 - 2 * t))
    far = np.hypot(x, y) / 16
    for column, (colour, strength) in enumerate(HAZES):
        yield column, 2, CELL, cell(colour, strength * np.maximum(0, 1 - far * far) ** 2)


# parts.png: plates and papers the book's windows are put together from, in cells of 32 GUI pixels.
# A GUI pixel is four of the picture's, so that edges stay sharp however the book is scaled.
PART, DOT = 32, 4


class Plate:
    """A small picture painted in GUI pixels."""

    def __init__(self):
        self.at = np.zeros((PART, PART, 4))

    def fill(self, x, y, w, h, colour, alpha=1.0):
        self.at[y:y + h, x:x + w] = (*colour, alpha)
        return self

    def dot(self, x, y, colour, alpha=1.0):
        return self.fill(x, y, 1, 1, colour, alpha)

    def clear(self, *points):
        for x, y in points:
            self.at[y, x] = 0
        return self

    def picture(self):
        rgba = self.at.copy()
        rgba[..., 3] *= 255
        small = Image.fromarray(np.rint(np.clip(rgba, 0, 255)).astype(np.uint8), "RGBA")
        return small.resize((PART * DOT, PART * DOT), Image.Resampling.NEAREST)


def tint(colour, by):
    return tuple(min(255, max(0, c * by)) for c in colour)


def grain(plate, x, y, w, h, colour, seed, depth=0.05):
    """Fills a box with `colour` and a faint, fixed grain."""
    noise = np.random.default_rng(seed).random((h, w))
    for j in range(h):
        for i in range(w):
            plate.dot(x + i, y + j, tint(colour, 1 - depth + 2 * depth * noise[j, i]))


def metal_plate(metal, seed):
    """A bevelled bar with a dark outline: stretched from its middle."""
    p = Plate().fill(0, 0, PART, PART, EDGE)
    grain(p, 1, 1, PART - 2, PART - 2, metal, seed, 0.03)
    p.fill(1, 1, PART - 2, 1, tint(metal, 1.28)).fill(1, 1, 1, PART - 2, tint(metal, 1.14))
    p.fill(1, PART - 2, PART - 2, 1, tint(metal, 0.66)).fill(PART - 2, 2, 1, PART - 3, tint(metal, 0.78))
    return p.clear((0, 0), (PART - 1, 0), (0, PART - 1), (PART - 1, PART - 1))


def woven(colour):
    """A tile of woven panel: what fills a window."""
    p = Plate()
    for y in range(PART):
        for x in range(PART):
            k = 1.0 + (0.07 if (x + y) % 2 else -0.03) + (0.05 if y % 4 == 0 else 0)
            p.dot(x, y, tint(colour, k))
    return p


def parchment(seed):
    """A sheet of paper with worn edges: stretched from its middle."""
    rng = np.random.default_rng(seed)
    paper, worn, line = (242, 230, 200), (214, 190, 146), (120, 88, 54)
    p = Plate()
    grain(p, 0, 0, PART, PART, paper, seed, 0.012)
    for k in range(PART):
        for depth, colour in [(0, line), (1, worn), (2, tint(paper, 0.95))]:
            for x, y in [(k, depth), (k, PART - 1 - depth), (depth, k), (PART - 1 - depth, k)]:
                if min(k, PART - 1 - k) >= depth:
                    p.dot(x, y, colour)
        if rng.random() < 0.3:
            p.dot(k, 2, worn).dot(k, PART - 3, worn)
    return p.clear((0, 0), (PART - 1, 0), (0, PART - 1), (PART - 1, PART - 1))


def paper_tag():
    """A parcel tag 16 high: its point with the hole on the left, its body stretched, its end."""
    paper, edge, shade = (244, 232, 204), (70, 48, 34), (214, 192, 152)
    p = Plate()
    for y in range(16):
        cut = max(0, abs(y - 7.5) - 2.5)
        left = int(np.ceil(cut))
        p.fill(left, y, PART - left, 1, paper)
        p.dot(left, y, edge).dot(PART - 1, y, edge)
    p.fill(5, 0, PART - 5, 1, edge).fill(5, 15, PART - 5, 1, edge)
    p.fill(5, 14, PART - 6, 1, shade)
    # The eyelet.
    p.fill(4, 6, 3, 4, (196, 140, 60)).fill(5, 7, 1, 2, (46, 30, 24))
    return p


def girder():
    """A tile of the girder the book's two edges are made of, 18 wide."""
    p = Plate()
    grain(p, 0, 0, 18, PART, (74, 64, 62), 11, 0.05)
    p.fill(0, 0, 1, PART, EDGE).fill(17, 0, 1, PART, EDGE)
    p.fill(1, 0, 1, PART, (112, 98, 92)).fill(16, 0, 1, PART, (48, 40, 40))
    for y in (3, 19):
        for x in (2, 14):
            p.fill(x, y, 2, 2, (40, 33, 33)).dot(x, y, (150, 134, 122))
    return p


def crate(edge):
    """A slot of a wooden crate, 18 by 18, its rim in `edge`."""
    p = Plate().fill(0, 0, 18, 18, EDGE).fill(1, 1, 16, 16, (58, 42, 36))
    grain(p, 2, 2, 14, 14, (74, 55, 46), 5, 0.05)
    p.fill(1, 1, 16, 1, tint(edge, 0.80)).fill(1, 1, 1, 16, tint(edge, 0.86))
    p.fill(1, 16, 16, 1, tint(edge, 1.16)).fill(16, 1, 1, 16, edge)
    return p.clear((0, 0), (17, 0), (0, 17), (17, 17))


def dial():
    """A gauge's face, 24 by 24, painted fine: its needle is drawn by the book."""
    side = PART * DOT
    px, py = grid(side, side)
    x, y = px / DOT - 12, py / DOT - 12
    r, turn = np.hypot(x, y), np.degrees(np.arctan2(y, x))
    rgb = np.broadcast_to(np.array((240, 229, 203), float), (*r.shape, 3)).copy()
    # The scale runs over the top, from lower left (0) to lower right (1).
    share = ((turn - 150) % 360) / 240
    on = share <= 1
    band = on & (r > 7.0) & (r < 8.6)
    for low, high, colour in [(0, 0.5, (148, 154, 144)), (0.5, 0.85, COPPER), (0.85, 1.01, BRASS)]:
        rgb[band & (share >= low) & (share < high)] = colour
    tick = on & (np.abs((share * 8 + 0.5) % 1 - 0.5) < 0.07) & (r > 6.0) & (r < 8.8)
    rgb[tick] = (52, 38, 32)
    ring = r > 9.0
    light = (0.88 - 0.30 * (y * 0.85 + x * 0.35) / 12)[..., None]
    rgb = np.where(ring[..., None], np.array(BRASS) * light, rgb)
    rgb[(r > 8.8) & (r < 9.3)] = EDGE
    rgb[r > 11.1] = EDGE
    return settle(np.clip(rgb, 0, 255), (r < 11.8).astype(float))


def sight_glass(k):
    """The tank beside the canvas, 10 wide: its top, a tile of its middle, its bottom."""
    p = Plate()
    copper, glass = COPPER, (40, 52, 60)
    p.fill(1, 0, 8, PART, EDGE).fill(2, 0, 6, PART, glass)
    p.fill(2, 0, 1, PART, tint(glass, 1.7))
    if k == 1:
        p.fill(6, 6, 2, 1, (150, 176, 184)).fill(6, 14, 1, 1, (120, 146, 156))
        p.fill(6, 22, 2, 1, (150, 176, 184)).fill(6, 30, 1, 1, (120, 146, 156))
        return p
    top = 0 if k == 0 else PART - 7
    p.fill(0, top, 10, 7, EDGE).fill(1, top + 1, 8, 5, copper)
    p.fill(1, top + 1, 8, 1, tint(copper, 1.3)).fill(1, top + 5, 8, 1, tint(copper, 0.66))
    p.dot(2, top + 3, tint(copper, 0.5)).dot(7, top + 3, tint(copper, 0.5))
    if k == 0:
        p.fill(0, 0, 10, 0, EDGE)
    return p


def rivet():
    p = Plate().fill(1, 0, 2, 4, EDGE).fill(0, 1, 4, 2, EDGE)
    return p.fill(1, 1, 2, 2, (122, 108, 96)).dot(1, 1, (232, 214, 186))


# The cells of parts.png, in the order of `Part` in hq_look.rs, eight to a row.
def parts():
    steel = (150, 176, 208)
    pictures = [
        metal_plate(tint(steel, 0.72), 1), metal_plate(ANDESITE, 2), metal_plate(COPPER, 3), metal_plate(BRASS, 4),
        woven((58, 48, 48)), woven((96, 60, 48)), parchment(7), paper_tag(),
        girder(), crate((150, 108, 74)), crate((255, 226, 160)), crate((118, 178, 84)),
        crate((240, 184, 72)), dial(), sight_glass(0), sight_glass(1),
        sight_glass(2), rivet(),
    ]
    for k, one in enumerate(pictures):
        yield k % 8, k // 8, PART * DOT, one if isinstance(one, Image.Image) else one.picture()


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else OUT
    out.mkdir(parents=True, exist_ok=True)
    for name, size, cells in [
        ("nodes", (CELL * 4, CELL * 4), nodes()),
        ("cogs", (COG * COG_ROW, COG * 5), cogs(TEETH[0])),
        ("cogs_large", (COG * COG_ROW, COG * 5), cogs(TEETH[1])),
        ("chevrons", (MARK * ACROSS, MARK * (len(MARKS) * 2 + 1)), chevrons()),
        ("glow", (CELL * len(GLOWS), CELL * 3), glows()),
        ("parts", (PART * DOT * 8, PART * DOT * 3), parts()),
    ]:
        sheet(*size, cells).save(out / f"{name}.png", optimize=True)


if __name__ == "__main__":
    main()
