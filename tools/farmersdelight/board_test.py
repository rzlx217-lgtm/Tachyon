"""Exercise Farmer's Delight cutting boards with isolated Tachyon clients."""

import argparse
from contextlib import contextmanager
from pathlib import Path
import re
import socket

from heat_test import instance, wait_for


BOARD = "farmersdelight:cutting_board"


def state(send, x=0):
    return send(f"block {x} 105 0")["state"]


def expect(send, x, *properties):
    def matches():
        current = state(send, x)
        return all(p in current for p in properties)

    try:
        wait_for(matches, 12)
    except TimeoutError as exc:
        raise AssertionError((x, properties, state(send, x))) from exc


def equip(send, item, amount=1):
    cmd = "command item replace entity @s weapon.mainhand with "
    if item == "minecraft:air":
        send("command clear @s")
        wait_for(lambda: not (send("inventory").get("held") or {}).get("item"))
    else:
        send(cmd + f"{item} {amount}")
        wait_for(lambda: (send("inventory").get("held") or {}).get("item") == item)


def setup_board(host):
    host("command tp @s 0.5 105 -2.5 0 27")
    host("look 0 27")
    host("hotbar 1")
    host("command clear @s")
    host("setblock 0 105 0 " + BOARD)
    host("setblock 1 105 0 minecraft:comparator[facing=west]")
    host("setblock 2 105 0 minecraft:redstone_wire")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])


def check_board(host, observer, home):
    setup_board(host)

    def signal(n):
        def power():
            wire = state(observer, 2)
            match = re.search(r"power=(\d+)", wire)
            return int(match[1]) if match else None

        try:
            wait_for(lambda: power() == n, 12)
        except TimeoutError as exc:
            raise AssertionError((n, [state(observer, x) for x in range(3)],
                                  host("status").get("target"), host("inventory").get("held"))) from exc
        print("PASS comparator", n, flush=True)

    signal(0)
    for item, amount, power in (("minecraft:beef", 32, 8), ("farmersdelight:iron_knife", 1, 7),
                                ("minecraft:air", 1, 0), ("minecraft:egg", 8, 8),
                                ("minecraft:air", 1, 0), ("minecraft:iron_axe", 1, 15)):
        equip(host, item, amount)
        # Wait out the four-tick use delay between clicks.
        host("wait 6")
        host("mouse right click")
        signal(power)
        if item == "minecraft:beef":
            host(f"screenshot {home / 'board-stack.png'}")
    host("setblock 0 104 0 minecraft:oak_fence")
    wait_for(lambda: observer("block 0 104 0")["block"] == "minecraft:oak_fence")
    host("wait 6")
    expect(observer, 0, BOARD)
    signal(15)
    host("setblock 0 104 0 minecraft:oak_slab[type=bottom]")
    expect(observer, 0, "minecraft:air")
    signal(0)
    wait_for(lambda: sum(v["item"]["count"] for v in observer("entities 12 minecraft:item")["entities"]
                         if v["item"]["item"] == "minecraft:iron_axe") == 1)
    print("PASS center support and removal", flush=True)
    host("setblock 0 104 0 minecraft:stone")
    for x, z in ((-1, 0), (1, 0), (0, 1), (0, -1)):
        host(f"setblock {x} 105 {z} minecraft:stone")
    host("setblock 0 105 0 minecraft:water")
    expect(host, 0, "minecraft:water")
    # Stand on the rim so the player cannot fall into the placement cell.
    host("command tp @s 0.5 106 -0.5 0 69")
    host("look 0 69")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 104, 0])
    equip(host, BOARD)
    host("mouse right click")
    expect(observer, 0, BOARD, "waterlogged=true")
    host(f"screenshot {home / 'board-water.png'}")
    host("setblock 0 104 0 minecraft:air")
    expect(observer, 0, "minecraft:water")
    print("PASS source placement and water after support loss", flush=True)


def check_dispenser(host, observer, home):
    # Keep both the power source and test markers away from the comparator.
    setup_board(host)
    host("setblock 0 105 1 minecraft:dispenser[facing=north]")
    knife = "farmersdelight:iron_knife"

    def pulse():
        host("setblock 0 105 2 minecraft:redstone_block")
        wait_for(lambda: "triggered=true" in host("block 0 105 1")["state"])
        host("wait 12")
        host("setblock 0 105 2 minecraft:air")
        wait_for(lambda: "triggered=false" in host("block 0 105 1")["state"])

    def slot(predicate):
        host("setblock 4 105 4 minecraft:stone")
        wait_for(lambda: host("block 4 105 4")["block"] == "minecraft:stone")
        host("command execute if items block 0 105 1 container.0 " + predicate
             + " run setblock 4 105 4 minecraft:gold_block")
        try:
            wait_for(lambda: host("block 4 105 4")["block"] == "minecraft:gold_block")
        except TimeoutError as exc:
            raise AssertionError((predicate, host("command data get block 0 105 1 Items"))) from exc

    def minced():
        stacks = (v["item"] for v in observer("entities 12 minecraft:item")["entities"])
        return sum(s["count"] for s in stacks if s["item"] == "farmersdelight:minced_beef")

    load = "command item replace block 0 105 1 container.0 with "
    # Undamaged tools omit the default damage component in stored NBT.
    worn = knife + "[minecraft:damage=3]"
    host(load + worn)
    pulse()
    slot(worn)
    assert minced() == 0
    print("PASS empty board keeps dispenser knife", flush=True)
    equip(host, "minecraft:beef", 32)
    host("mouse right click")
    expect(observer, 2, "power=8")
    host(load + "minecraft:egg")
    pulse()
    slot("minecraft:egg")
    expect(observer, 2, "power=8")
    assert minced() == 0
    print("PASS wrong tool stays in dispenser", flush=True)
    host(load + knife)
    pulse()
    slot(knife + "[minecraft:damage=1]")
    expect(observer, 2, "power=7")
    wait_for(lambda: minced() == 2)
    host("wait 8")
    assert minced() == 2
    host(f"screenshot {home / 'board-dispenser.png'}")
    print("PASS dispenser cut one beef, produced two minced beef and wore knife once", flush=True)


def check_config(host, observer):
    setup_board(host)
    knife = "farmersdelight:iron_knife"
    host("setblock 0 105 1 minecraft:dispenser[facing=north]")
    equip(host, "farmersdelight:wild_cabbages", 4)
    host("mouse right click")
    expect(observer, 2, "power=1")
    # One Fortune level plus the configured 0.5 makes both dye rolls certain.
    host('command item replace entity @s weapon.mainhand with ' + knife
         + '[minecraft:enchantments={"minecraft:fortune":1}]')
    wait_for(lambda: (host("inventory").get("held") or {}).get("item") == knife)
    for _ in range(4):
        host("wait 7")
        host("mouse right click")
    expect(observer, 2, "power=0")

    def drops(item):
        return sum(e["item"]["count"] for e in observer("entities 12 minecraft:item")["entities"]
                   if e["item"]["item"] == item)

    wait_for(lambda: drops("farmersdelight:cabbage_seeds") == 4)
    wait_for(lambda: drops("minecraft:yellow_dye") == 8)
    print("PASS four wild cabbages give four seeds and eight dyes with configured Fortune I", flush=True)

    equip(host, "minecraft:beef", 32)
    host("wait 7")
    host("mouse right click")
    expect(observer, 2, "power=8")
    host("command item replace block 0 105 1 container.0 with " + knife)
    # Stay away from the ejected knife so the guest can observe the drop.
    host("command tp @s 4.5 105 -3.5")
    host("setblock 0 105 2 minecraft:redstone_block")
    wait_for(lambda: drops(knife) == 1)
    host("wait 8")
    expect(observer, 2, "power=8")
    assert drops("farmersdelight:minced_beef") == 0
    print("PASS disabled cutting ejects the knife without cutting beef", flush=True)


def check_automation(host, observer):
    setup_board(host)
    marker = (4, 105, 4)

    def has_item(pos, item):
        x, y, z = pos
        host(f"setblock {marker[0]} {marker[1]} {marker[2]} minecraft:stone")
        condition = "unless" if item is None else "if"
        predicate = "*" if item is None else item
        host(f"command execute {condition} items block {x} {y} {z} container.0 {predicate} "
             f"run setblock {marker[0]} {marker[1]} {marker[2]} minecraft:gold_block")
        try:
            wait_for(lambda: host(f"block {marker[0]} {marker[1]} {marker[2]}")["block"]
                     == "minecraft:gold_block")
        except TimeoutError as exc:
            raise AssertionError((pos, item, host(f"command data get block {x} {y} {z} Items"))) from exc

    # Each dropper pulse inserts one item, as in vanilla's dispenser cycle.
    host("setblock 0 105 1 minecraft:dropper[facing=north]")
    host("command item replace block 0 105 1 container.0 with minecraft:beef 8")
    for _ in range(8):
        host("setblock 0 105 2 minecraft:redstone_block")
        wait_for(lambda: "triggered=true" in host("block 0 105 1")["state"])
        host("wait 12")
        host("setblock 0 105 2 minecraft:air")
        wait_for(lambda: "triggered=false" in host("block 0 105 1")["state"])
    has_item((0, 105, 1), None)
    expect(observer, 2, "power=2")
    print("PASS eight dropper pulses insert eight board items", flush=True)

    # A hopper beneath the board extracts one unit per transfer interval.
    host("setblock 0 104 0 minecraft:hopper[facing=down]")
    expect(observer, 2, "power=0")
    has_item((0, 104, 0), "minecraft:beef")
    print("PASS hopper extracts the board stack", flush=True)

    # A hopper above the board inserts its stack through the output.
    host("setblock 0 104 0 minecraft:stone")
    host("setblock 0 106 0 minecraft:hopper[facing=down]")
    host("command item replace block 0 106 0 container.0 with minecraft:egg 8")
    # Eggs stack to 16, so eight eggs must produce a half-full signal.
    expect(observer, 2, "power=8")
    has_item((0, 106, 0), None)
    print("PASS hopper inserts a stack into the board", flush=True)


@contextmanager
def observe(args, host):
    if not args.lan:
        yield host
        return
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    host(f"command publish true {port}")
    try:
        with instance(args, port) as (guest, _):
            host("command tp PantryGuest 3.5 105 -2.5 45 20")
            try:
                yield guest
            finally:
                guest("disconnect")
    finally:
        host("command unpublish")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Read the circuit from a second loopback client")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--config", action="store_true", help="Check Fortune and disabled dispenser cutting")
    mode.add_argument("--dispenser", action="store_true", help="Exercise dispenser tools and failed pulses")
    mode.add_argument("--automation", action="store_true", help="Exercise hopper and dropper transfers")
    args = parser.parse_args()
    if args.config:
        args.headless = True
        args.fd_common_toml = """[crafting]
cuttingBoardFortuneBonus = 0.5
[overrides]
enableCuttingBoardDispenserBehavior = false
"""
    with instance(args) as (host, home):
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 111 5 minecraft:air")
        with observe(args, host) as observer:
            if args.config:
                check_config(host, observer)
            elif args.automation:
                check_automation(host, observer)
            elif args.dispenser:
                check_dispenser(host, observer, home)
            else:
                check_board(host, observer, home)


if __name__ == "__main__":
    main()
