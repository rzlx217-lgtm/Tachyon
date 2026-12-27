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

    def targeted():
        target = host("status").get("target") or {}
        return target.get("pos") == list(pos)

    try:
        wait_for(targeted)
    except TimeoutError as exc:
        raise AssertionError((pos, host("status").get("target"))) from exc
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


def check_full_mat(host, observer):
    host("setblock 3 104 0 minecraft:stone")
    host("setblock 3 104 1 minecraft:stone")
    host("setblock 3 105 0 minecraft:snow[layers=1]")
    host("setblock 3 105 1 minecraft:snow[layers=2]")
    # Aim through the top face of the snow at the centre of the foot cell.
    host("command tp @s 3.5 105 -3.5 0 20.5")
    host("look 0 20.5")
    equip(host, "farmersdelight:full_tatami_mat", 2)

    # A second snow layer blocks placement. Wait for a subsequent server
    # update so the guest cannot pass by reading the pre-click snapshot.
    expect(observer, (3, 105, 0), "minecraft:snow", "layers=1")
    expect(observer, (3, 105, 1), "minecraft:snow", "layers=2")
    click(host, (3, 105, 0))
    host("wait 6")
    host("setblock 4 105 1 minecraft:stone")
    expect(observer, (4, 105, 1), "minecraft:stone")
    expect(observer, (3, 105, 0), "minecraft:snow", "layers=1")
    expect(observer, (3, 105, 1), "minecraft:snow", "layers=2")
    print("PASS two layers at the head block placement without changing either cell", flush=True)

    host("setblock 3 105 1 minecraft:snow[layers=1]")
    expect(observer, (3, 105, 1), "minecraft:snow", "layers=1")
    click(host, (3, 105, 0))
    expect(observer, (3, 105, 0), "farmersdelight:full_tatami_mat", "part=foot", "facing=south")
    expect(observer, (3, 105, 1), "farmersdelight:full_tatami_mat", "part=head", "facing=south")
    host("setblock 3 105 1 minecraft:air")
    expect(observer, (3, 105, 0), "minecraft:air")
    expect(observer, (3, 105, 1), "minecraft:air")
    print("PASS full mat replaces snow at both ends and removes its paired half", flush=True)


def check_rugs(host, observer):
    rug = "farmersdelight:canvas_rug"
    half = "farmersdelight:half_tatami_mat"
    full = "farmersdelight:full_tatami_mat"
    # Carpet-shaped canvas inherits plain Block survival. Half mats do not.
    host(f"setblock -3 105 0 {rug}")
    host(f"setblock -2 105 0 {half}")
    expect(observer, (-3, 105, 0), rug)
    expect(observer, (-2, 105, 0), half)
    host("fill -3 104 0 -2 104 0 minecraft:air")
    expect(observer, (-3, 104, 0), "minecraft:air")
    expect(observer, (-2, 105, 0), "minecraft:air")
    expect(observer, (-3, 105, 0), rug)
    print("PASS removing the floor preserves canvas and breaks the half mat", flush=True)

    # An extended piston occupies the original mat cell. The next cell
    # distinguishes a broken mat from one merely pushed along the floor.
    host("setblock -3 105 3 minecraft:piston[facing=east]")
    host(f"setblock -2 105 3 {half}")
    expect(observer, (-2, 105, 3), half)
    host("setblock -4 105 3 minecraft:redstone_block")
    expect(observer, (-2, 105, 3), "minecraft:piston_head")
    expect(observer, (-1, 105, 3), "minecraft:air")
    print("PASS piston breaks the half mat", flush=True)

    # A command may rotate just the head. The foot checks the adjacent
    # part, then breaks when a second foot replaces that head.
    host(f"setblock 3 105 0 {full}[part=foot,facing=south]")
    host(f"setblock 3 105 1 {full}[part=head,facing=east]")
    expect(observer, (3, 105, 1), full, "part=head", "facing=east")
    expect(observer, (3, 105, 0), full, "part=foot", "facing=south")
    host(f"setblock 3 105 1 {full}[part=foot,facing=east]")
    expect(observer, (3, 105, 1), full, "part=foot", "facing=east")
    expect(observer, (3, 105, 0), "minecraft:air")
    print("PASS mat checks the opposite part independently of its facing", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Check states on a second loopback client")
    parser.add_argument("--headless", action="store_true", help="Run placement checks without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 111 5 minecraft:air")
        with observe(args, host) as observer:
            if args.lan:
                # Keep the observer out of the ray aimed at the snow.
                host("command tp PantryGuest 4.5 105 -2.5 45 20")
            check_blocks(host, observer)
            check_full_mat(host, observer)
            check_rugs(host, observer)


if __name__ == "__main__":
    main()
