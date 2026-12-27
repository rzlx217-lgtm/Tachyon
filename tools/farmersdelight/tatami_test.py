"""Exercise TatamiBlock placement and neighbour updates in a temporary world."""

import argparse
from pathlib import Path

from board_test import equip, observe
from heat_test import instance, wait_for

TATAMI = "farmersdelight:tatami"


def expect(send, pos, name, *properties):
    x, y, z = pos

    def read():
        return send(f"block {x} {y} {z}")

    def matches():
        cell = read()
        return cell["block"] == name and all(prop in cell["state"] for prop in properties)

    try:
        wait_for(matches, 12)
    except TimeoutError as exc:
        raise AssertionError((pos, name, properties, read())) from exc


def click(host, pos):
    host("wait 6")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == list(pos))
    host("mouse right click")


def check_blocks(host, observer):
    host("command tp @s 0.5 105 -3.5 0 18")
    host("look 0 18")
    host("hotbar 1")
    equip(host, TATAMI, 8)
    anchor, north, third = (0, 105, 0), (0, 105, -1), (0, 105, -2)
    host("setblock 0 105 0 " + TATAMI)
    expect(observer, anchor, TATAMI, "facing=down", "paired=false")

    # Placing beyond a completed pair leaves it intact. The immediate
    # neighbour is already paired, so setPlacedBy must not turn it again.
    click(host, anchor)
    expect(observer, north, TATAMI, "facing=south", "paired=true")
    expect(observer, anchor, TATAMI, "facing=north", "paired=true")
    click(host, north)
    expect(observer, third, TATAMI, "facing=south", "paired=false")
    host("setblock 0 105 -2 minecraft:air")
    expect(observer, third, "minecraft:air")
    expect(observer, north, TATAMI, "facing=south", "paired=true")
    host("setblock 0 105 -1 minecraft:stone")
    expect(observer, anchor, TATAMI, "facing=north", "paired=false")
    print("PASS horizontal pair, third block and partner replacement", flush=True)

    host("setblock 0 105 -1 minecraft:air")
    host("key shift down")
    try:
        wait_for(lambda: host("state")["player"]["sneaking"])
        click(host, anchor)
        expect(observer, north, TATAMI, "facing=south", "paired=false")
        expect(observer, anchor, TATAMI, "facing=north", "paired=false")
    finally:
        host("key shift up")
    wait_for(lambda: not host("state")["player"]["sneaking"])
    print("PASS sneaking leaves both blocks single", flush=True)

    # Aim at the centre of the top face from the floor, clear of the upper block.
    host("command tp @s 1.5 105 -1.5 0 17")
    host("look 0 17")
    host("setblock 1 105 0 " + TATAMI)
    lower, upper = (1, 105, 0), (1, 106, 0)
    click(host, lower)
    expect(observer, lower, TATAMI, "facing=up", "paired=true")
    expect(observer, upper, TATAMI, "facing=down", "paired=true")
    host("setblock 1 105 0 minecraft:air")
    expect(observer, upper, TATAMI, "facing=down", "paired=false")
    print("PASS vertical pair and removal of lower partner", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Check states on a second loopback client")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 111 5 minecraft:air")
        with observe(args, host) as observer:
            check_blocks(host, observer)


if __name__ == "__main__":
    main()
