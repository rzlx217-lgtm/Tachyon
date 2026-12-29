"""Draw the original Quantum Voyages sprites and package icon with Pillow."""
from math import cos, sin, tau
from pathlib import Path
from random import Random

from PIL import Image, ImageDraw

PACK = Path(__file__).resolve().parents[1] / "content/_create_addons/create_quantum"
OUT = PACK / "assets/create_quantum/textures"
INK, SHADOW, PANEL, EDGE, SILVER = "#0e1125", "#18243c", "#324760", "#63899f", "#bbdfe0"
RUST, BRASS, GOLD, GLINT = "#703628", "#ba672f", "#f6b64f", "#ffecaa"
CYAN = ("#125773", "#148bad", "#33efea", "#d2fffa")
LILAC = ("#493278", "#8445bf", "#e28bff", "#fff0fe")


def canvas():
    im = Image.new("RGBA", (16, 16))
    return im, ImageDraw.Draw(im)


def store(im, path):
    target = OUT / (path + ".png")
    target.parent.mkdir(exist_ok=True, parents=True)
    im.save(target)


def bevel(d, rect, colors):
    x, y, u, v = rect
    dark, mid, light = colors
    d.rectangle(rect, mid)
    d.line([(x, v), (x, y), (u, y)], light)
    d.line([(x, v), (u, v), (u, y)], dark)


def plate():
    im, d = canvas()
    bevel(d, (0, 0, 15, 15), (INK, PANEL, EDGE))
    bevel(d, (1, 1, 14, 14), (RUST, BRASS, GOLD))
    d.rectangle((2, 2, 13, 13), SHADOW, INK)
    for x in (1, 13):
        for y in (1, 13):
            bevel(d, (x, y, x + 1, y + 1), (RUST, BRASS, GLINT))
    return im, d


def machines():
    im, d = plate()
    for i, col in enumerate([INK, EDGE, PANEL, INK, RUST, GOLD, BRASS, INK]):
        d.ellipse((i, i, 15-i, 15-i), col)
    bevel(d, (5, 5, 10, 10), (SHADOW, SILVER, "#e4f7f4"))
    bevel(d, (6, 6, 9, 9), (INK, PANEL, EDGE))
    store(im, "block/coupling")
    for machine, colors in [("quantum_drive", CYAN), ("quantum_motor", LILAC)]:
        for lit, stage in enumerate(("empty", "one", "two", "three", "full")):
            im, d = plate()
            dark, mid, light, shine = colors
            for x in (3, 11):
                for y in (4, 6, 8):
                    d.line((x, y, x+1, y), EDGE)
                    d.line((x, y+1, x+1, y+1), INK)
            if machine == "quantum_drive":
                d.polygon([(7, 2), (8, 2), (11, 6), (8, 10), (7, 10), (4, 6)], BRASS, GOLD)
                d.polygon([(7, 3), (8, 3), (10, 6), (8, 9), (7, 9), (5, 6)], mid, dark)
                d.line((7, 4, 6, 6), light)
                d.point((7, 5), shine)
                d.point((8, 6), light if lit else mid)
            else:
                d.ellipse((4, 3, 11, 10), INK, GOLD)
                for x, y in ((7, 2), (7, 10), (3, 6), (11, 6)):
                    d.rectangle((x, y, x+1, y+1), BRASS)
                d.ellipse((5, 4, 10, 9), dark, mid)
                d.polygon([(8, 4), (6, 7), (8, 7), (7, 9), (9, 6), (7, 6)], shine if lit else light)
            d.rectangle((2, 11, 13, 13), INK)
            for i in range(4):
                x = 2 + 3*i
                d.rectangle((x, 11, x+1, 12), light if i < lit else PANEL)
                d.point((x, 11), shine if i < lit else EDGE)
            store(im, f"block/{machine}_{stage}")
    im, d = plate()
    d.ellipse((3, 3, 12, 12), INK, CYAN[1])
    d.polygon([(3, 8), (7, 4), (8, 4), (12, 8), (10, 8), (10, 11), (5, 11), (5, 8)], CYAN[2])
    d.rectangle((7, 9, 8, 11), INK)
    d.line((5, 6, 7, 4), CYAN[3])
    store(im, "block/return_relay")
    im, d = canvas()
    bevel(d, (0, 0, 15, 15), (INK, PANEL, EDGE))
    bevel(d, (2, 2, 13, 13), (SHADOW, PANEL, EDGE))
    for x, y in ((1, 1), (13, 1), (1, 13), (13, 13)):
        bevel(d, (x, y, x+1, y+1), (RUST, BRASS, GLINT))
    for i in (4, 7, 10):
        d.line((i, 4, i+1, 4), SHADOW)
        d.line((i, 5, i+1, 5), EDGE)
        d.line((i, 10, i+1, 10), SHADOW)
        d.line((i, 11, i+1, 11), EDGE)
    d.line((4, 7, 11, 7), RUST)
    d.line((4, 8, 11, 8), GOLD)
    store(im, "block/landing_tile")


def terrain():
    for name, palette in [
        ("regolith", ["#63657f", "#83869a", "#a5a8ba", "#b6baca", "#d4d8e1"]),
        ("meteorite", ["#1a1529", "#282337", "#3b354b", "#524559", "#735761"]),
    ]:
        im, d = canvas()
        rng = Random(name)
        d.rectangle((0, 0, 15, 15), palette[2])
        for _ in range(83):
            x, y = rng.randrange(16), rng.randrange(16)
            i = rng.choice((1, 1, 2, 2, 3, 3))
            d.line((x, y, x+rng.randrange(4), y), palette[i])
            if i == 1:
                d.point((x, y+1), palette[3])
        for x, y in ((1, 3), (10, 8), (4, 12)):
            d.ellipse((x, y, x+3, y+2), palette[1])
            d.line((x+1, y, x+2, y), palette[0])
            d.line((x+1, y+2, x+2, y+2), palette[4])
        store(im, "block/"+name)
        if name == "meteorite":
            for x, y in ((2, 2), (10, 2), (6, 6), (1, 10), (10, 10), (6, 13)):
                d.polygon([(x-1, y+1), (x+1, y-1), (x+4, y), (x+2, y+3), (x, y+3)], LILAC[0])
                d.polygon([(x, y+1), (x+1, y), (x+3, y), (x+1, y+2)], LILAC[1])
                d.line((x, y+1, x+2, y), LILAC[2])
                d.point((x+1, y), GLINT)
            store(im, "block/stellar_ore")
    im, d = canvas()
    d.rectangle((0, 0, 15, 15), CYAN[0])
    for x, y in ((0, 0), (8, 0), (16, 0), (4, 8), (12, 8), (0, 16), (8, 16), (16, 16)):
        d.polygon([(x-5,y),(x,y-7),(x+5,y),(x,y+7)], CYAN[1], "#1d4e78")
        d.polygon([(x-4,y),(x,y-5),(x,y+4)], CYAN[2])
        d.line((x-2, y-1, x, y-4), CYAN[3])
        d.line((x+1, y+3, x+3, y), "#58bbde")
    store(im, "block/lunar_prism")


def inventory():
    for name, colors in [("lunar_chart", CYAN), ("belt_chart", LILAC)]:
        im, d = canvas()
        d.ellipse((1, 1, 14, 14), INK)
        d.ellipse((2, 2, 13, 13), BRASS, GOLD)
        d.ellipse((3, 3, 12, 12), SHADOW, RUST)
        for x, y in ((7, 0), (7, 13), (0, 7), (13, 7)):
            bevel(d, (x, y, x+2, y+2), (INK, GOLD, GLINT))
        if name == "lunar_chart":
            d.ellipse((4, 4, 10, 10), colors[2])
            d.ellipse((6, 3, 11, 8), SHADOW)
            d.line((5, 6, 5, 8), colors[3])
        else:
            d.ellipse((5, 5, 10, 10), colors[1])
            d.line((2, 11, 13, 4), colors[2], width=2)
            d.line((4, 10, 11, 5), colors[3])
            d.point((7, 5), colors[2])
        for p in ((5, 4), (10, 10), (9, 6)):
            d.point(p, GLINT)
        store(im, "item/"+name)
    for charged, name in enumerate(("quantum_cell", "charged_cell")):
        im, d = canvas()
        d.rectangle((5, 0, 10, 15), INK)
        d.rectangle((3, 2, 12, 13), INK)
        bevel(d, (4, 2, 11, 13), (SHADOW, PANEL, SILVER))
        for y in (1, 12):
            bevel(d, (4, y, 11, y+2), (RUST, BRASS, GOLD))
        colors = CYAN if charged else (INK, SHADOW, EDGE, SILVER)
        bevel(d, (5, 4, 10, 11), (colors[0], colors[1], colors[2]))
        d.line((6, 5, 6, 7), colors[3])
        d.polygon([(8, 5), (6, 8), (8, 8), (7, 10), (9, 7), (8, 7)], colors[2])
        store(im, "item/"+name)
    im, d = canvas()
    d.polygon([(0, 10), (3, 6), (10, 2), (15, 5), (15, 9), (6, 14), (0, 12)], LILAC[0], INK)
    d.polygon([(1, 10), (4, 6), (10, 3), (14, 5), (6, 11)], LILAC[2])
    d.polygon([(7, 11), (14, 6), (14, 9), (7, 13)], LILAC[1])
    d.line((3, 8, 10, 4), LILAC[3])
    d.line((6, 10, 13, 5), GLINT)
    store(im, "item/stellar_ingot")


def icon():
    im = Image.new("RGBA", (64, 64))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, 63, 63), 10, INK, PANEL, 2)
    d.arc((2, 2, 61, 61), 192, 261, EDGE)
    rng = Random(107)
    for _ in range(56):
        d.point((rng.randrange(5, 59), rng.randrange(5, 59)), rng.choice((PANEL, EDGE, LILAC[0])))

    def orbit(start, end, colour, width):
        points = []
        for t in range(start, end+1):
            a = tau * t / 180
            x, y = 32*cos(a), 8*sin(a)
            points.append((round(32 + 0.91*x + 0.41*y), round(31 - 0.41*x + 0.91*y)))
        d.line(points, colour, width)

    orbit(90, 180, LILAC[1], 2)
    teeth = []
    for i in range(12):
        for da, r in ((-0.3, 18), (-0.19, 23), (0.19, 23), (0.3, 18)):
            angle = tau * (i+da)/12
            teeth.append((round(31.5+r*cos(angle)), round(31.5+r*sin(angle))))
    for y, colour in ((3, RUST), (1, BRASS), (0, GOLD)):
        d.polygon([(a, b+y) for a, b in teeth], colour)
    for n, colour in ((14, GLINT), (15, BRASS), (16, RUST), (17, INK), (18, CYAN[0]), (19, SHADOW)):
        d.ellipse((n, n, 63-n, 63-n), colour)
    d.arc((14, 14, 49, 49), 160, 298, GLINT, 2)
    top, bottom, left, right = (32, 18), (32, 45), (22, 31), (41, 31)
    d.polygon([top, right, bottom, left], CYAN[1], INK)
    d.polygon([top, left, (32, 34)], CYAN[2])
    d.polygon([top, (32, 34), right], "#29cce8")
    d.polygon([right, bottom, (32, 34)], CYAN[0])
    d.line((25, 30, 31, 22, 29, 29), CYAN[3], 2)
    orbit(0, 90, INK, 5)
    orbit(0, 90, LILAC[1], 3)
    orbit(2, 88, LILAC[2], 2)
    orbit(15, 71, LILAC[3], 1)
    for x, y, n, tint in [(10, 10, 3, CYAN[2]), (54, 52, 2, GLINT), (55, 18, 4, LILAC[2])]:
        d.line((x-n, y, x+n, y), tint)
        d.line((x, y-n, x, y+n), tint)
        d.rectangle((x-1, y-1, x+1, y+1), "#ffffff")
    im.resize((128, 128), Image.Resampling.NEAREST).save(PACK / "icon.png")


if __name__ == "__main__":
    machines()
    terrain()
    inventory()
    icon()
