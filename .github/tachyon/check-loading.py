"""Detect blank loading frames and a missing HUD picture on the Pixel 6 emulator."""
from pathlib import Path
import sys

from PIL import Image


def flight(path):
    with Image.open(path) as image:
        sample = image.convert('RGB').resize((200, 90))
    # The light wordmark on the left, the copper envelope on the right and
    # a progress strip along the bottom. Allow for motion, scaling and gamma.
    light = sum(min(rgb) > 175 for rgb in sample.crop((8, 6, 94, 51)).getdata())
    copper = sum(r > 145 and r > g > b and r - b > 55
                 for r, g, b in sample.crop((100, 12, 174, 49)).getdata())
    cyan = max(sum(g > 88 and g - r > 28 and b - r > 28
                   for r, g, b in sample.crop((8, y, 192, y + 1)).getdata())
               for y in range(59, 87))
    main = sum(g > 175 and g - r > 65 and b - r > 55
               for r, g, b in sample.crop((18, 61, 84, 70)).getdata())
    print(path, 'light', light, 'copper', copper, 'progress', cyan)
    return light > 70 and copper > 80 and cyan > 5 and main < 200


if __name__ == '__main__':
    folder = Path(sys.argv[1])
    flight(folder / 'loading-first.png')
    frames = [flight(folder / name) for name in ('loading.png', 'loading-later.png')]
    if not all(frames):
        raise SystemExit('Missing flight artwork or progress on the game loading screen')
