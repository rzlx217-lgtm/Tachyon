"""Check six-way Farmer's Delight basket collection and redstone control in Tachyon."""

import argparse
import re
from pathlib import Path

from board_test import expect, observe
from heat_test import instance, wait_for
from water_test import click

BASKET = "farmersdelight:wooden_basket"
MARKER = (5, 105, 5)


def block(send, x=0, y=105, z=0):
    return send(f"block {x} {y} {z}")


def expect_slot(host, observer, slot, item, basket=(0, 105, 0)):
    x, y, z = MARKER
    bx, by, bz = basket
    host(f"setblock {x} {y} {z} minecraft:stone")
    wait_for(lambda: block(observer, x, y, z)["block"] == "minecraft:stone")
    condition = "if" if item else "unless"

    def matches():
        host(f"command execute {condition} items block {bx} {by} {bz} container.{slot} {item or '*'} "
             f"run setblock {x} {y} {z} minecraft:gold_block")
        return block(observer, x, y, z)["block"] == "minecraft:gold_block"

    wait_for(matches, 12)


def item_present(observer, item):
    return any(e.get("item", {}).get("item") == item
               for e in observer("entities 20 minecraft:item")["entities"])


def check_faces(host, observer):
    host("fill -5 104 -6 14 104 6 minecraft:stone")
    host("fill -5 105 -6 14 111 6 minecraft:air")
    host("command tp @s 4.5 105 -4.5 45 20")
    host("command clear @s")
    host("hotbar 1")
    host("setblock 0 104 0 minecraft:air")
    positions = {
        "down": (0.5, 104.7, 0.5),
        "up": (0.5, 106.2, 0.5),
        "north": (0.5, 105.2, -0.5),
        "south": (0.5, 105.2, 1.5),
        "west": (-0.5, 105.2, 0.5),
        "east": (1.5, 105.2, 0.5),
    }
    items = ("minecraft:apple", "minecraft:bread", "minecraft:carrot",
             "minecraft:potato", "minecraft:egg", "minecraft:beetroot")
    # Each setblock replaces the inventory. Test the first slot of each new
    # basket and leave the last collected item in place for the menu check.
    for face, item in zip(positions, items, strict=True):
        host(f"setblock 0 105 0 {BASKET}[facing={face},enabled=true,waterlogged=false]")
        try:
            wait_for(lambda: f"facing={face}" in block(observer).get("state", ""), 8)
        except TimeoutError as exc:
            raise AssertionError((face, block(observer))) from exc
        x, y, z = positions[face]
        host(f'command summon minecraft:item {x} {y} {z} '
             f'{{Item:{{id:"{item}",count:1}}}}')
        try:
            expect_slot(host, observer, 0, item)
            wait_for(lambda: not item_present(observer, item), 4)
        except TimeoutError as exc:
            raise AssertionError((face, item, block(observer),
                                  observer("entities 20 minecraft:item"))) from exc
        print("PASS basket collects toward", face, flush=True)
        if face == "down":
            host("setblock 0 104 0 minecraft:stone")


def check_container(host, observer, *, headless):
    host("command item replace block 0 105 0 container.26 with minecraft:diamond")
    host("command tp @s 0.5 105 -2.5 0 20")
    host("look 0 20")
    try:
        wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])
        host("mouse right click")
        wait_for(lambda: host("status").get("screen") == "inventory")
    except TimeoutError as exc:
        raise AssertionError((host("status"), block(host))) from exc

    def contents():
        return {s["slot"]: s["stack"]["item"] for s in host("menu")["slots"]}

    # The control API only reports occupied slots. Verify the first and last
    # slots and move a collected item back to the player through the menu.
    wait_for(lambda: contents().get(326) == "minecraft:diamond")
    assert contents().get(300) == "minecraft:beetroot", host("menu")
    assert host("menu")["station"] == "minecraft:generic_9x3", host("menu")
    if headless:
        host("close")
        wait_for(lambda: host("status").get("screen") == "playing")
        expect_slot(host, observer, 0, "minecraft:beetroot")
        print("PASS basket opens three rows (Shift+click skipped without renderer)", flush=True)
        return
    host("click-slot 300 shift")

    def transferred():
        slots = contents()
        return 300 not in slots and any(i < 36 and v == "minecraft:beetroot" for i, v in slots.items())

    wait_for(transferred)
    host("close")
    wait_for(lambda: host("status").get("screen") == "playing")
    expect_slot(host, observer, 0, None)
    print("PASS basket opens three rows and transfers the collected beetroot", flush=True)


def check_comparator_and_full(host, observer):
    basket = (12, 105, 0)
    bx, by, bz = basket
    host(f"setblock {bx} {by} {bz} {BASKET}[facing=north,enabled=true,waterlogged=false]")
    # diode_input_signal reads the block in front of FACING (x=12).
    host("setblock 11 105 0 minecraft:comparator[facing=east]")
    host("setblock 10 105 0 minecraft:redstone_wire")

    def signal(expected):
        def current():
            state = block(observer, 10, 105, 0)["state"]
            match = re.search(r"power=(\d+)", state)
            return int(match[1]) if match else None

        try:
            wait_for(lambda: current() == expected, 12)
        except TimeoutError as exc:
            raise AssertionError((expected, [block(observer, x) for x in (10, 11, 12)])) from exc

    signal(0)
    for slot in range(27):
        host(f"command item replace block {bx} {by} {bz} container.{slot} with minecraft:stone 64")
    signal(15)

    item = "minecraft:golden_carrot"
    host(f'command summon minecraft:item {bx + 0.5} {by + 0.2} {bz - 0.5} '
         f'{{Item:{{id:"{item}",count:64}}}}')
    host("wait 12")
    assert item_present(observer, item), observer("entities 20 minecraft:item")
    host(f"setblock {bx} {by} {bz + 1} minecraft:redstone_block")
    expect(observer, bx, "enabled=false")
    host(f"command item replace block {bx} {by} {bz} container.0 with minecraft:air")
    signal(14)
    host(f"setblock {bx} {by} {bz + 1} minecraft:air")
    try:
        expect_slot(host, observer, 0, item, basket)
        wait_for(lambda: not item_present(observer, item), 4)
    except TimeoutError as exc:
        raise AssertionError(("basket did not collect into the opened slot", block(observer, bx, by, bz),
                              observer("entities 20 minecraft:item"))) from exc
    signal(15)
    print("PASS full basket holds items, resumes after space opens, and updates comparator", flush=True)


def check_bamboo(host, observer):
    basket = (8, 105, 0)
    bx, by, bz = basket
    item = "minecraft:beetroot"
    host(f"setblock {bx} {by} {bz} farmersdelight:bamboo_basket[facing=west,enabled=true,waterlogged=false]")
    host(f'command summon minecraft:item {bx - 0.5} {by + 0.2} {bz + 0.5} '
         f'{{Item:{{id:"{item}",count:1}}}}')
    try:
        expect_slot(host, observer, 0, item, basket)
        wait_for(lambda: not item_present(observer, item), 4)
    except TimeoutError as exc:
        raise AssertionError(("bamboo basket did not collect", block(observer, bx, by, bz),
                              observer("entities 20 minecraft:item"))) from exc
    print("PASS bamboo basket uses the same facing collector", flush=True)


def check_waterlogging(host, observer):
    host("fill -2 105 -1 2 105 1 minecraft:stone")
    for basket in (BASKET, "farmersdelight:bamboo_basket"):
        host("setblock 0 105 0 minecraft:water")
        expect(host, 0, "minecraft:water[level=0]")
        host("command tp @s 0.5 106 -0.25 0 69")
        host("look 0 69")
        click(host, basket, 104)
        expect(observer, 0, basket, "waterlogged=true", "facing=up")
        host("command item replace block 0 105 0 container.26 with minecraft:diamond")
        click(host, "minecraft:bucket", 105)
        expect(observer, 0, basket, "waterlogged=false", "facing=up")
        expect_slot(host, observer, 26, "minecraft:diamond")
        click(host, "minecraft:water_bucket", 105)
        expect(observer, 0, basket, "waterlogged=true", "facing=up")
        expect_slot(host, observer, 26, "minecraft:diamond")
        assert block(observer, 0, 106)["block"] == "minecraft:air"
        print("PASS source placement, draining, refill and inventory", basket, flush=True)


def check_redstone(host, observer):
    basket = (10, 105, 3)
    bx, by, bz = basket
    host(f"setblock {bx} {by} {bz} {BASKET}[facing=north,enabled=true,waterlogged=false]")
    host(f"setblock {bx} {by} {bz + 1} minecraft:redstone_block")
    try:
        wait_for(lambda: "enabled=false" in block(observer, bx, by, bz).get("state", ""), 8)
    except TimeoutError as exc:
        raise AssertionError(("basket did not disable", block(observer, bx, by, bz))) from exc
    item = "minecraft:golden_carrot"
    host(f'command summon minecraft:item {bx + 0.5} {by + 0.2} {bz - 0.5} '
         f'{{Item:{{id:"{item}",count:1}}}}')
    host("wait 12")
    expect_slot(host, observer, 0, None, basket)
    assert item_present(observer, item), observer("entities 20 minecraft:item")
    print("PASS powered basket holds item", flush=True)
    host(f"setblock {bx} {by} {bz + 1} minecraft:air")
    try:
        wait_for(lambda: "enabled=true" in block(observer, bx, by, bz).get("state", ""), 8)
        expect_slot(host, observer, 0, item, basket)
        wait_for(lambda: not item_present(observer, item), 4)
    except TimeoutError as exc:
        raise AssertionError(("basket did not resume", block(observer, bx, by, bz),
                              observer("entities 20 minecraft:item"))) from exc
    print("PASS basket resumes after redstone is removed", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("resources", type=Path)
    parser.add_argument("hmod", type=Path)
    parser.add_argument("--headless", action="store_true", help="Read menus without a renderer, skipping Shift+click")
    parser.add_argument("--lan", action="store_true",
                        help="read basket states and collected items through a loopback guest")
    args = parser.parse_args()
    with instance(args) as (host, _):
        with observe(args, host) as observer:
            check_faces(host, observer)
            check_container(host, observer, headless=args.headless)
            check_comparator_and_full(host, observer)
            check_redstone(host, observer)
            check_bamboo(host, observer)
            check_waterlogging(host, observer)


if __name__ == "__main__":
    main()
