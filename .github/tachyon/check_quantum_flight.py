'''Check the rendered instruments and orbital surface from quantum.py's fixed camera.'''
from pathlib import Path
import sys

from PIL import Image


def frame(path):
    with Image.open(path) as image:
        if image.size != (960, 540):
            raise ValueError(f'{path}: expected the 960x540 flight fixture, got {image.size}')
        return image.convert('RGB')


def earth(path):
    # F1 hides the instruments. Avoid the limb and the hull in the centre.
    pixels = frame(path).load()
    colors = set()
    flat = 0
    for x0 in (100, 590):
        for y in range(230, 510):
            for x in range(x0, x0 + 270):
                rgb = pixels[x, y]
                colors.add(rgb)
                flat += rgb == pixels[x + 1, y]
    fraction = flat / (2 * 280 * 270)
    print(f'{path.name}: {len(colors)} colors, {fraction:.1%} identical neighbours')
    # The old flat-shaded mesh repeated over 99% of neighbours. Allow for
    # different orbital longitudes and the darker side of the planet.
    return len(colors) > 1000 and fraction < 0.85


def coordinates(path, light=False):
    pixels = frame(path).load()
    # Find the card's bottom hairline in the actual frame. The light
    # capsule has room for XYZ and facing to its left at this resolution.
    border = pixels[320, 8]
    bottom = max((y for y in range(60, 180)
                  if all(pixels[x, y] == border for x in range(320, 641, 20))), default=-1)
    if bottom < 0 or max(border) < 50:
        print(f'{path.name}: missing flight panel')
        return False
    # The hint line sits between the card and the coordinates: 16 GUI pixels at scale 2.
    top = 0 if light else bottom + 1 + 32
    # Both white text lines must extend past the left edge of the crew panel.
    # Require ink on both ends, not just a bright background or an XYZ prefix.
    lines = []
    for y0 in (top + 6, top + 28):
        lines.append([sum(min(pixels[x, y]) >= 248 for x in range(left, right)
                          for y in range(y0, y0 + 18)) for left, right in ((6, 70), (150, 250))])
    print(f'{path.name}: panel ends at {bottom}, coordinate ink {lines}')
    return all(25 < count < 600 for line in lines for count in line)


def check(folder, flight):
    if flight == 'expedition':
        return coordinates(folder / 'instruments.png', light=True)
    phases = ['armed', 'countdown', 'separation', 'orbit', 'transfer', 'orbit-home', 'approach']
    if flight == 'modular-rocket':
        phases.extend(['interstage', 'lower-release'])
    checks = [earth(folder / 'earth.png'), earth(folder / 'climb.png')]
    checks.extend(coordinates(folder / f'{name}.png') for name in phases)
    return all(checks)


if __name__ == '__main__':
    if not check(Path(sys.argv[1]), sys.argv[2]):
        raise SystemExit('Missing orbital detail or obscured coordinates in the flight report')
