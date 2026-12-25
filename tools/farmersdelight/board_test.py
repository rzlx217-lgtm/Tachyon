"""Exercise Farmer's Delight cutting boards with isolated Tachyon clients."""

import argparse
from contextlib import contextmanager
from pathlib import Path
import re
import socket
import time

from heat_test import instance, wait_for


BOARD = "farmersdelight:cutting_board"


def state(send, x=0):
    return send(f"block {x} 105 0")["state"]


def expect(send, x, *properties):
    try:
        wait_for(lambda: all(p in state(send, x) for p in properties), 12)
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


def check_board(host, observer, home):
    host("command tp @s 0.5 105 -2.5 0 27")
    host("look 0 27")
    host("hotbar 1")
    host("command clear @s")
    host("setblock 0 105 0 " + BOARD)
    host("setblock 1 105 0 minecraft:comparator[facing=west]")
    host("setblock 2 105 0 minecraft:redstone_wire")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])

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
        # Leave four game ticks between separate use clicks.
        time.sleep(0.35)
        host("mouse right click")
        signal(power)
        if item == "minecraft:beef":
            host(f"screenshot {home / 'board-stack.png'}")
    host("setblock 0 104 0 minecraft:oak_fence")
    wait_for(lambda: host("block 0 104 0")["block"] == "minecraft:oak_fence")
    expect(observer, 0, BOARD)
    signal(15)
    host("setblock 0 104 0 minecraft:oak_slab[type=bottom]")
    expect(observer, 0, "minecraft:air")
    signal(0)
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
    args = parser.parse_args()
    with instance(args) as (host, home):
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 111 5 minecraft:air")
        with observe(args, host) as observer:
            check_board(host, observer, home)


if __name__ == "__main__":
    main()
