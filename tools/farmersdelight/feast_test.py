"""Check Farmer's Delight pie and feast behaviour in a temporary world."""

import argparse
from pathlib import Path
import re

from board_test import equip, observe
from heat_test import count, instance, wait_for


def block(send, x=0):
    return send(f"block {x} 106 0")


def expect_property(send, x, property_text, seconds=12):
    try:
        wait_for(lambda: property_text in block(send, x).get("state", ""), seconds)
    except TimeoutError as exc:
        raise AssertionError((x, property_text, block(send, x))) from exc


def expect_block(send, x, name, seconds=12):
    try:
        wait_for(lambda: block(send, x).get("block") == name, seconds)
    except TimeoutError as exc:
        raise AssertionError((x, name, block(send, x))) from exc


def comparator(send, observer, x, expected):
    pos = x + 2

    def power():
        match = re.search(r"power=(\d+)", block(observer, pos).get("state", ""))
        return int(match[1]) if match else None

    try:
        wait_for(lambda: power() == expected, 12)
    except TimeoutError as exc:
        raise AssertionError((x, expected, block(send, x + 1), block(observer, pos))) from exc
    print("PASS comparator", expected, flush=True)


def block_light(send, x):
    sample = send(f"light {x} 106 0 {x} 106 0")
    return int(sample["block"], 16)


def click(send, x=0, *, host=None):
    # Aim at the tray floor, including an empty tray, from outside pickup range.
    if host is None:
        send(f"command tp @s {x + 0.5} 105 -2.5 0 10.5")
    else:
        host(f"command tp PantryGuest {x + 0.5} 105 -2.5 0 10.5")
    send("look 0 10.5")
    send("wait 6")
    try:
        wait_for(lambda: (send("status").get("target") or {}).get("pos") == [x, 106, 0])
    except TimeoutError as exc:
        raise AssertionError((x, send("status").get("target"))) from exc
    send("mouse right click")


def prepare_comparator(send):
    send("fill 0 105 0 6 105 0 minecraft:stone")
    send("setblock 0 106 0 farmersdelight:apple_pie[facing=north,bites=0]")
    send("setblock 1 106 0 minecraft:comparator[facing=west]")
    send("setblock 2 106 0 minecraft:redstone_wire")
    expect_property(send, 0, "bites=0")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lan", action="store_true", help="read comparator outputs from a loopback guest")
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("fill -5 104 -5 12 104 5 minecraft:stone")
        host("fill -5 105 -5 12 112 5 minecraft:air")
        host("command gamemode creative @s")
        host("command clear @s")
        with observe(args, host) as observer:
            prepare_comparator(host)
            comparator(host, observer, 0, 4)

            equip(host, "farmersdelight:iron_knife")
            click(host)
            expect_property(host, 0, "bites=1")
            comparator(host, observer, 0, 3)

            def slices():
                dropped = sum(e["item"]["count"] for e in host("entities 12 minecraft:item")["entities"]
                              if e["item"]["item"] == "farmersdelight:apple_pie_slice")
                return dropped + count(host, "farmersdelight:apple_pie_slice")

            wait_for(lambda: slices() == 1)
            print("PASS knife removes one pie slice", flush=True)

            host("setblock 0 106 0 farmersdelight:apple_pie[facing=north,bites=0]")
            equip(host, "minecraft:air")
            click(host)
            expect_property(host, 0, "bites=1")
            comparator(host, observer, 0, 3)
            print("PASS creative player eats a pie bite", flush=True)

            host("setblock 0 105 0 minecraft:air")
            expect_block(host, 0, "minecraft:air")
            print("PASS unsupported pie is removed", flush=True)

            host("setblock 0 105 0 minecraft:stone")
            host("command gamemode survival @s")
            host("setblock 0 106 0 farmersdelight:roast_chicken_block[facing=north,servings=4]")
            comparator(host, observer, 0, 4)
            equip(host, "minecraft:stick")
            host("command title @s clear")
            click(host)
            expect_property(host, 0, "servings=4")
            wait_for(lambda: host("messages").get("actionbar") == "You need a Bowl to eat this.")
            assert count(host, "minecraft:stick") == 1
            print("PASS feast asks for its bowl without changing servings", flush=True)
            equip(host, "minecraft:bowl", 2)
            click(host)
            expect_property(host, 0, "servings=3")
            comparator(host, observer, 0, 3)
            wait_for(lambda: count(host, "farmersdelight:roast_chicken") == 1)
            assert count(host, "minecraft:bowl") == 1
            print("PASS feast needs and consumes a bowl", flush=True)

            host("command gamemode creative @s")
            host("setblock 3 106 0 farmersdelight:rice_roll_medley_block[facing=north,servings=8]")
            host("setblock 4 106 0 minecraft:comparator[facing=west]")
            host("setblock 5 106 0 minecraft:redstone_wire")
            comparator(host, observer, 3, 8)
            # The loopback guest stands in front of the medley. Have that player
            # take the rolls so the host stays out of the guest's line of sight.
            host("command clear PantryGuest" if args.lan else "command clear @s")
            remaining = 8
            for roll, amount in (("kelp_roll_slice", 3), ("salmon_roll", 3), ("cod_roll", 2)):
                for taken in range(1, amount + 1):
                    click(observer, 3, host=host if args.lan else None)
                    remaining -= 1
                    expect_property(host, 3, f"servings={remaining}")
                    comparator(host, observer, 3, remaining)
                    wait_for(lambda: count(observer, f"farmersdelight:{roll}") == taken)
                if args.lan:
                    assert count(host, f"farmersdelight:{roll}") == 0
                print("PASS rice-roll servings", roll, amount, flush=True)

            host("setblock 0 106 0 farmersdelight:stuffed_pumpkin_block[facing=north,servings=1]")
            comparator(host, observer, 0, 1)
            equip(host, "minecraft:bowl")
            click(host)
            expect_block(observer, 0, "minecraft:air")
            wait_for(lambda: count(host, "farmersdelight:stuffed_pumpkin") == 1)
            assert count(host, "minecraft:bowl") == 1
            print("PASS final pumpkin portion clears the block and creative retains the bowl", flush=True)

            host("setblock 0 106 0 farmersdelight:roast_chicken_block[facing=north,servings=0]")
            equip(host, "minecraft:stick")
            click(host)
            expect_block(host, 0, "minecraft:air")
            print("PASS empty feast can be cleared", flush=True)

            for servings, expected in ((4, 12), (3, 9), (2, 6), (1, 3), (0, 0)):
                host(f"setblock 6 106 0 farmersdelight:gleaming_salad_block[facing=north,servings={servings}]")
                expect_property(observer, 6, f"servings={servings}")
                wait_for(lambda: block_light(observer, 6) == expected, 12)
                print("PASS glowing salad", servings, "servings emit", expected, flush=True)


if __name__ == "__main__":
    main()
