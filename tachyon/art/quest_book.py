"""The quest book's node frames and glows, drawn from nothing but the shapes below.

    python tachyon/art/quest_book.py

Writes `nodes.png` and `glow.png` in the book's GUI textures. Their cells are read by
`crates/horizon-quests/src/hq_book.rs` (`node_cell`, `glow_cell`): change both together.
"""
import math
from pathlib import Path

from PIL import Image

OUT = Path(__file__).resolve().parents[1] / "content/horizon_quests/assets/horizon_quests/textures/gui"
CELL = 64
# Samples across one pixel.
FINE = 4

# Rows of nodes.png. How far inside its edge a shape's face starts, in units of a 32-unit cell:
# `face_share` in hq_book.rs says the same.
SHAPES = {"square": 1.75, "circle": 2.3, "diamond": 1.65, "hexagon": 2.075}
# Columns: the frame's metal, and the light its face takes from it.
STATES = [
    ((92, 98, 116), 0.0),  # locked
    ((196, 222, 255), 0.10),  # available
    ((240, 178, 72), 0.12),  # in progress
    ((78, 200, 116), 0.16),  # done
]
EDGE = (9, 11, 18)
FACE_TOP, FACE_BOTTOM = (52, 60, 82), (25, 29, 42)

# Columns of glow.png, for a round and for a square node.
GLOWS = [
    ((0, 0, 0), 0.60),  # shadow
    ((96, 168, 255), 0.42),  # available
    ((255, 176, 56), 0.50),  # in progress
    ((255, 214, 92), 0.80),  # rewards to claim
    ((88, 214, 255), 0.75),  # under the pointer
    ((72, 220, 120), 0.30),  # done
]
# The third row: wide hazes behind the canvas.
HAZES = [((64, 112, 214), 0.20), ((214, 142, 58), 0.15)]


def inside(shape, x, y):
    """How far (x, y) from the centre is inside the shape's edge; 16 is the cell's side."""
    x, y = abs(x), abs(y)
    if shape == "square":
        corner = 3.0
        dx, dy = max(x - 16 + corner, 0), max(y - 16 + corner, 0)
        return corner - math.hypot(dx, dy) if dx and dy else 16 - max(x, y)
    if shape == "circle":
        return 16 - math.hypot(x, y)
    if shape == "diamond":
        return (16 - x - y) / math.sqrt(2)
    return 16 * math.sqrt(3) / 2 - max(y, x * math.sqrt(3) / 2 + y / 2)


def mix(a, b, t):
    t = min(1, max(0, t))
    return tuple(p + (q - p) * t for p, q in zip(a, b))


def frame(shape, metal, lit, x, y):
    """The colour (0 to 255, alpha 0 to 1) of a node's frame at (x, y)."""
    depth, ring = inside(shape, x, y), SHAPES[shape]
    if depth <= 0:
        return None
    if depth < 0.45:
        return (*EDGE, 0.9)
    if depth < ring:
        # Light from above, a little from the left; a bright line along the ring's middle.
        light = 0.80 - 0.34 * (y * 0.85 + x * 0.35) / 16
        across = (depth - 0.45) / (ring - 0.45)
        light += 0.22 * (1 - abs(across * 2 - 0.8))
        return (*(min(255, c * light) for c in metal), 1.0)
    face = mix(FACE_TOP, FACE_BOTTOM, (y + 13) / 26)
    face = mix(face, metal, lit * (1.25 - (y + 13) / 26))
    # The ring's shadow on the face, and a thin light where the face begins.
    shade = min(1, (depth - ring) / 1.6)
    return (*(c * (0.62 + 0.38 * shade) for c in face), 1.0)


def glow(square, strength, x, y):
    r = (max(abs(x), abs(y)) ** 6 + min(abs(x), abs(y)) ** 6) ** (1 / 6) if square else math.hypot(x, y)
    t = min(1, max(0, (16 - r) / 9))
    return strength * t * t * (3 - 2 * t)


def paint(size, colour_at):
    """An image whose pixels are the mean of `colour_at(px, py)` (r, g, b, alpha) over each."""
    image = Image.new("RGBA", size)
    put = image.load()
    for py in range(size[1]):
        for px in range(size[0]):
            total = [0.0] * 4
            for k in range(FINE * FINE):
                found = colour_at(px + (k % FINE + 0.5) / FINE, py + (k // FINE + 0.5) / FINE)
                if found:
                    for i in range(3):
                        total[i] += found[i] * found[3]
                    total[3] += found[3]
            if total[3] > 0:
                rgb = (round(min(255, c / total[3])) for c in total[:3])
                put[px, py] = (*rgb, round(total[3] / FINE**2 * 255))
    return image


def sheet(columns, rows, cell_colour):
    def at(px, py):
        column, row = int(px // CELL), int(py // CELL)
        x, y = (px % CELL) / CELL * 32 - 16, (py % CELL) / CELL * 32 - 16
        return cell_colour(column, row, x, y)

    return paint((columns * CELL, rows * CELL), at)


def nodes(column, row, x, y):
    return frame(list(SHAPES)[row], *STATES[column], x, y)


def glows(column, row, x, y):
    if row < 2:
        colour, strength = GLOWS[column]
        return (*colour, glow(row == 1, strength, x, y))
    if column >= len(HAZES):
        return None
    colour, strength = HAZES[column]
    far = math.hypot(x, y) / 16
    return (*colour, strength * max(0, 1 - far * far) ** 2)


def main():
    sheet(len(STATES), len(SHAPES), nodes).save(OUT / "nodes.png", optimize=True)
    sheet(len(GLOWS), 3, glows).save(OUT / "glow.png", optimize=True)


if __name__ == "__main__":
    main()
