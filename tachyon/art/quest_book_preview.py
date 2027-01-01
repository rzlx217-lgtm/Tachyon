"""Paints what `cargo run -p horizon-quests --example book_preview` wrote, one PNG per scene.

    python tachyon/art/quest_book_preview.py <scenes.json> <out folder> --jar <26.3.jar> [--jar <mod.jar>...]

Font and item pictures come from the player's own jars and stay in <out folder>: never commit them.
Blocks are drawn as a plain cube of their texture, so icons are only near what the game shows.
"""
import argparse
import io
import json
import zipfile
from pathlib import Path

from PIL import Image, ImageDraw

GUI = Path(__file__).resolve().parents[1] / "content/horizon_quests/assets/horizon_quests/textures"
WIDTHS = {**dict.fromkeys("i!',.:;|", 2), **dict.fromkeys("l`", 3), **dict.fromkeys('tI ()[]{}*"', 4),
          **dict.fromkeys("fk<>", 5), **dict.fromkeys("@~", 7)}


def rgba(colour, text=False):
    alpha = 255 if text and not colour >> 24 else colour >> 24
    return (colour >> 16 & 255, colour >> 8 & 255, colour & 255, alpha)


class Painter:
    def __init__(self, jars, scale):
        self.jars = [zipfile.ZipFile(jar) for jar in jars]
        self.scale = scale
        self.sheets, self.icons, self.glyphs = {}, {}, {}
        self.font = self.picture("minecraft", "font/ascii")

    def read(self, name):
        for jar in self.jars:
            try:
                return jar.read(name)
            except KeyError:
                pass
        return None

    def picture(self, namespace, path):
        data = self.read(f"assets/{namespace}/textures/{path}.png")
        if data is None:
            return None
        picture = Image.open(io.BytesIO(data)).convert("RGBA")
        # An animated texture: its first frame.
        return picture.crop((0, 0, picture.width, picture.width)) if picture.height > picture.width else picture

    def model(self, name, depth=0):
        """The textures a model and its parents name."""
        namespace, _, path = name.rpartition(":")
        data = self.read(f"assets/{namespace or 'minecraft'}/models/{path}.json")
        if data is None or depth > 6:
            return {}
        model = json.loads(data)
        found = self.model(model["parent"], depth + 1) if "parent" in model else {}
        return {**found, **model.get("textures", {})}

    def icon(self, item):
        if item not in self.icons:
            namespace, _, path = item.lstrip("#").rpartition(":")
            namespace = namespace or "minecraft"
            flat = self.picture(namespace, f"item/{path}")
            if flat is None:
                textures = self.model(f"{namespace}:item/{path}") or self.model(f"{namespace}:block/{path}")
                names = [v["sprite"] if isinstance(v, dict) else v for v in textures.values()]
                names = [name for name in names if not name.startswith("#")] + [f"{namespace}:block/{path}"]
                faces = [self.picture(n.rpartition(":")[0] or "minecraft", n.rpartition(":")[2]) for n in names]
                face = next((face for face in faces if face), None)
                flat = cube(face) if face else None
            self.icons[item] = flat
        return self.icons[item]

    def sheet(self, name):
        if name not in self.sheets:
            file = GUI / f"{name.partition(':')[2]}.png"
            self.sheets[name] = Image.open(file).convert("RGBA") if file.is_file() else None
        return self.sheets[name]

    def paste(self, image, picture, at, size, smooth):
        size = (max(1, round(size[0] * self.scale)), max(1, round(size[1] * self.scale)))
        picture = picture.resize(size, Image.Resampling.BILINEAR if smooth else Image.Resampling.NEAREST)
        self.over(image, picture, (round(at[0] * self.scale), round(at[1] * self.scale)))

    @staticmethod
    def over(image, picture, at):
        x0, y0 = max(0, -at[0]), max(0, -at[1])
        x1, y1 = min(picture.width, image.width - at[0]), min(picture.height, image.height - at[1])
        if x1 > x0 and y1 > y0:
            image.alpha_composite(picture.crop((x0, y0, x1, y1)), (at[0] + x0, at[1] + y0))

    def text(self, image, text, at, colour):
        x = at[0]
        for letter in text:
            if 32 < ord(letter) < 127:
                key = (letter, colour)
                if key not in self.glyphs:
                    left, top = ord(letter) % 16 * 8, ord(letter) // 16 * 8
                    ink = self.font.crop((left, top, left + 8, top + 8)).getchannel("A")
                    glyph = Image.new("RGBA", (8, 8), colour)
                    glyph.putalpha(ink.point(lambda a: colour[3] if a else 0))
                    self.glyphs[key] = glyph
                self.paste(image, self.glyphs[key], (x, at[1]), (8, 8), False)
            x += WIDTHS.get(letter, 6)

    def draw(self, image, one):
        k = self.scale
        if "fill" in one:
            x, y, w, h = one["fill"]
            box = [round(x * k), round(y * k), round((x + w) * k), round((y + h) * k)]
            box = [max(0, box[0]), max(0, box[1]), min(image.width, box[2]), min(image.height, box[3])]
            if box[2] > box[0] and box[3] > box[1]:
                size = (box[2] - box[0], box[3] - box[1])
                image.alpha_composite(Image.new("RGBA", size, rgba(one["c"])), (box[0], box[1]))
        elif "quad" in one:
            points = [(x * k, y * k) for x, y in one["quad"]]
            left, top = int(min(p[0] for p in points)) - 1, int(min(p[1] for p in points)) - 1
            size = (int(max(p[0] for p in points)) - left + 2, int(max(p[1] for p in points)) - top + 2)
            layer = Image.new("RGBA", size, (0, 0, 0, 0))
            ImageDraw.Draw(layer).polygon([(x - left, y - top) for x, y in points], fill=rgba(one["c"]))
            self.over(image, layer, (left, top))
        elif "text" in one:
            r, g, b, a = rgba(one["c"], True)
            if one["shadow"]:
                self.text(image, one["text"], [v + 1 for v in one["at"]], (r // 4, g // 4, b // 4, a))
            self.text(image, one["text"], one["at"], (r, g, b, a))
        elif "item" in one:
            icon = self.icon(one["item"])
            if icon:
                self.paste(image, icon, one["at"], (one["size"],) * 2, icon.width > 16)
        else:
            sheet = self.sheet(one["sprite"])
            if sheet:
                x, y, w, h = one["src"]
                # Cells may end inside a pixel: the last tile of a panel does.
                left, top = int(x), int(y)
                cell = sheet.crop((left, top, max(left + 1, round(x + w)), max(top + 1, round(y + h))))
                self.paste(image, cell, one["dst"][:2], one["dst"][2:], True)


def cube(face):
    """A block's icon: three sides of a cube wearing `face`."""
    face = face.resize((64, 64), Image.Resampling.NEAREST)
    out = Image.new("RGBA", (128, 128))
    shades = {"top": 1.0, "left": 0.8, "right": 0.6}
    pixels, put = face.load(), out.load()
    for y in range(128):
        for x in range(128):
            u, v = (x - 8) / 112, (y - 4) / 120
            if not 0 <= u <= 1:
                continue
            across = u * 2
            roof = abs(u - 0.5) * 0.5
            if roof <= v <= 0.5 - roof:
                a, b = (u - 0.5) + v * 2, v * 2 - (u - 0.5)
                side, s, t = "top", a, b
            elif u < 0.5 and 0.25 + u * 0.5 <= v <= 0.75 + u * 0.5:
                side, s, t = "left", across, (v - 0.25 - u * 0.5) * 2
            elif u >= 0.5 and 0.75 - u * 0.5 <= v <= 1.25 - u * 0.5:
                side, s, t = "right", across - 1, (v - 0.75 + u * 0.5) * 2
            else:
                continue
            r, g, b, a = pixels[min(63, max(0, int(s * 64))), min(63, max(0, int(t * 64)))]
            light = shades[side]
            put[x, y] = (int(r * light), int(g * light), int(b * light), a)
    return out


def world(size):
    """Something to see through the book: a sky over a field."""
    image = Image.new("RGBA", size)
    pen = ImageDraw.Draw(image)
    for y in range(size[1]):
        t = y / size[1]
        sky = (120 + int(60 * t), 167 + int(40 * t), 255)
        pen.line([(0, y), (size[0], y)], fill=(*sky, 255) if t < 0.55 else (86, 125 - int(40 * (t - 0.55)), 56, 255))
    return image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scenes", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--jar", action="append", default=[], type=Path)
    parser.add_argument("--scale", type=int, default=3)
    parser.add_argument("--only", nargs="*")
    args = parser.parse_args()
    data = json.loads(args.scenes.read_text(encoding="utf-8"))
    painter = Painter(args.jar, args.scale)
    args.out.mkdir(parents=True, exist_ok=True)
    size = tuple(round(side * args.scale) for side in data["size"])
    for name, draws in data["scenes"].items():
        if args.only and name not in args.only:
            continue
        image = world(size)
        for one in draws:
            painter.draw(image, one)
        image.convert("RGB").save(args.out / f"{name}.png")
        print(name, len(draws), "draws")


if __name__ == "__main__":
    main()
