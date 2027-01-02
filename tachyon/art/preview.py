"""Draw block models without the game. Needs Pillow and numpy.

python tachyon/art/preview.py OUT.png                 every block of the add-on
python tachyon/art/preview.py OUT.png rocket_engine   selected models, from above and below
"""

import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

ASSET = Path(__file__).resolve().parents[1] / "content/_create_addons/create_quantum/assets/create_quantum"
TURN = {"north": 0, "east": 90, "south": 180, "west": 270}
# Corners as the texture reads them: top left, top right, bottom left.
CORNERS = {
    "north": lambda a, b: ((b[0], b[1], a[2]), (a[0], b[1], a[2]), (b[0], a[1], a[2])),
    "south": lambda a, b: ((a[0], b[1], b[2]), (b[0], b[1], b[2]), (a[0], a[1], b[2])),
    "west": lambda a, b: ((a[0], b[1], a[2]), (a[0], b[1], b[2]), (a[0], a[1], a[2])),
    "east": lambda a, b: ((b[0], b[1], b[2]), (b[0], b[1], a[2]), (b[0], a[1], b[2])),
    "up": lambda a, b: ((a[0], b[1], a[2]), (b[0], b[1], a[2]), (a[0], b[1], b[2])),
    "down": lambda a, b: ((a[0], a[1], b[2]), (b[0], a[1], b[2]), (a[0], a[1], a[2])),
}
SHEETS = {}


def texture(name):
    if name not in SHEETS:
        path = ASSET / ("textures/" + name.split(":")[1] + ".png")
        SHEETS[name] = np.asarray(Image.open(path).convert("RGBA")).astype(float)
    return SHEETS[name]


def natural_uv(side, low, high):
    """Where the game puts a texture when a face names no rectangle."""
    x, y, z = low
    u, v, w = high
    return {"north": [16 - u, 16 - v, 16 - x, 16 - y], "south": [x, 16 - v, u, 16 - y], "up": [x, z, u, w],
            "east": [16 - w, 16 - v, 16 - z, 16 - y], "west": [z, 16 - v, w, 16 - y],
            "down": [x, 16 - w, u, 16 - z]}[side]


def spin(axis, degrees):
    c, s = np.cos(np.radians(degrees)), np.sin(np.radians(degrees))
    return np.array({"x": [[1, 0, 0], [0, c, -s], [0, s, c]], "y": [[c, 0, s], [0, 1, 0], [-s, 0, c]],
                     "z": [[c, -s, 0], [s, c, 0], [0, 0, 1]]}[axis])


def faces(name, offset=(0, 0, 0), facing="north"):
    """Textured quads of one model in world sixteenths."""
    model = json.loads((ASSET / f"models/block/{name}.json").read_text(encoding="utf-8"))
    elements = model.get("elements") or [
        {"from": [0] * 3, "to": [16] * 3, "faces": {f: {"texture": "#all", "uv": [0, 0, 16, 16]} for f in CORNERS}}]
    block = spin("y", -TURN[facing])
    for part in elements:
        low, high = np.array(part["from"], float), np.array(part["to"], float)
        turn, origin = np.eye(3), np.zeros(3)
        if "rotation" in part:
            r = part["rotation"]
            turn, origin = spin(r["axis"], r["angle"]), np.array(r["origin"], float)
        for side, face in part["faces"].items():
            points = [block @ (turn @ (np.array(p) - origin) + origin - 8) + 8 + 16 * np.array(offset)
                      for p in CORNERS[side](low, high)]
            yield points, face.get("uv") or natural_uv(side, low, high), model["textures"][face["texture"][1:]]


class View:
    """An orthographic camera. `place` maps a world point to picture pixels."""

    def __init__(self, width, height, zoom, centre=(8, 8, 8), yaw=35, pitch=26):
        y, p = np.radians(yaw), np.radians(pitch)
        self.size, self.zoom, self.centre = (width, height), zoom, np.array(centre, float)
        self.axes = np.array([[np.cos(y), 0, -np.sin(y)],
                              [-np.sin(y) * np.sin(p), np.cos(p), -np.cos(y) * np.sin(p)],
                              [np.sin(y) * np.cos(p), np.sin(p), np.cos(y) * np.cos(p)]])

    def place(self, point):
        x, y, z = self.axes @ (np.array(point, float) - self.centre)
        return self.size[0] / 2 + x * self.zoom, self.size[1] / 2 - y * self.zoom, z


def draw(quads, view, samples=2):
    """Z-buffered picture with a transparent background, shaded like the game's faces."""
    width, height = (n * samples for n in view.size)
    picture, depth = np.zeros((height, width, 4)), np.full((height, width), -1e9)
    for points, uv, name in quads:
        across, down = points[1] - points[0], points[2] - points[0]
        normal = np.cross(down, across)
        length = np.linalg.norm(normal)
        if length < 1e-9 or (view.axes @ normal)[2] <= 1e-6:
            continue
        nx, ny, nz = normal / length
        light = nx * nx * 0.64 + nz * nz * 0.82 + ny * ny * (1 if ny > 0 else 0.5)
        (x0, y0, z0), (x1, y1, z1), (x2, y2, z2) = ((x * samples, y * samples, z) for x, y, z in map(view.place, points))
        ax, ay, bx, by = x1 - x0, y1 - y0, x2 - x0, y2 - y0
        det = ax * by - bx * ay
        if abs(det) < 1e-9:
            continue
        xs, ys = (x0, x1, x2, x1 + bx), (y0, y1, y2, y1 + by)
        left, right = max(0, int(min(xs))), min(width, int(max(xs)) + 2)
        top, bottom = max(0, int(min(ys))), min(height, int(max(ys)) + 2)
        if left >= right or top >= bottom:
            continue
        gx, gy = np.meshgrid(np.arange(left, right) + 0.5 - x0, np.arange(top, bottom) + 0.5 - y0)
        u, v = (gx * by - gy * bx) / det, (gy * ax - gx * ay) / det
        z = z0 + (z1 - z0) * u + (z2 - z0) * v
        window = depth[top:bottom, left:right]
        seen = (u >= 0) & (u <= 1) & (v >= 0) & (v <= 1) & (z > window + 1e-6)
        sheet = texture(name)
        h, w = sheet.shape[:2]
        tx = np.clip(((uv[0] + (uv[2] - uv[0]) * u) * w / 16).astype(int), 0, w - 1)
        ty = np.clip(((uv[1] + (uv[3] - uv[1]) * v) * h / 16).astype(int), 0, h - 1)
        colour = sheet[ty, tx]
        seen &= colour[..., 3] > 25
        window[seen] = z[seen]
        picture[top:bottom, left:right][seen] = np.concatenate(
            [colour[..., :3] * light, np.full((*colour.shape[:2], 1), 255.0)], axis=2)[seen]
    image = Image.fromarray(np.clip(picture, 0, 255).astype("uint8"), "RGBA")
    return image.resize(view.size, Image.Resampling.LANCZOS) if samples > 1 else image


def icon(name, size=200, **camera):
    return draw(faces(name), View(size, size, size / 27.5, **camera))


def sheet(names, out, size=260, below=False):
    views = [dict(yaw=35, pitch=26)] + ([dict(yaw=215, pitch=-18)] if below else [])
    columns = len(names) if below else 7
    rows = len(views) if below else -(-len(names) // columns)
    page = Image.new("RGB", (columns * size, rows * size), (88, 104, 122))
    pen = ImageDraw.Draw(page)
    for i, name in enumerate(names):
        for j, camera in enumerate(views):
            at = (i * size, j * size) if below else (i % columns * size, i // columns * size)
            tile = icon(name, size, **camera)
            page.paste(tile, at, tile)
            pen.text((at[0] + 8, at[1] + 6), name, (255, 255, 255))
    page.save(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path)
    parser.add_argument("models", nargs="*")
    args = parser.parse_args()
    names = args.models or sorted(p.stem for p in (ASSET / "models/block").glob("*.json"))
    sheet(names, args.out, size=400 if args.models else 260, below=bool(args.models))


if __name__ == "__main__":
    main()
