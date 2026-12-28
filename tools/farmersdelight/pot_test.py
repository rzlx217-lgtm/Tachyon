"""Check cooking-pot item automation on isolated Tachyon clients."""

import argparse
from pathlib import Path
import re

from board_test import observe
from heat_test import instance, wait_for


POT = "farmersdelight:cooking_pot"


def block(send, pos):
    return send(f"block {pos[0]} {pos[1]} {pos[2]}")


def signal(send, pos, expected):
    def power():
        match = re.search(r"power=(\d+)", block(send, pos).get("state", ""))
        return int(match[1]) if match else None

    try:
        wait_for(lambda: power() == expected, 12)
    except TimeoutError as exc:
        raise AssertionError((pos, expected, block(send, pos))) from exc
    print("PASS comparator", expected, flush=True)


def has_item(send, pos, item):
    marker = (10, 105, 4)
    send(f"setblock {marker[0]} {marker[1]} {marker[2]} minecraft:stone")
    condition = "unless" if item is None else "if"
    predicate = "*" if item is None else item
    wait_for(lambda: block(send, marker)["block"] == "minecraft:stone")

    def matches():
        # Repeat the predicate while the hopper drains. A previous gold marker
        # must never count as evidence for the next assertion.
        send(f"command execute {condition} items block {pos[0]} {pos[1]} {pos[2]} container.0 "
             f"{predicate} run setblock {marker[0]} {marker[1]} {marker[2]} minecraft:gold_block")
        return block(send, marker)["block"] == "minecraft:gold_block"

    try:
        wait_for(matches, 12)
    except TimeoutError as exc:
        raise AssertionError((pos, item, send(f"command data get block {pos[0]} {pos[1]} {pos[2]} Items"))) from exc


def pot_slots(send, x, *, host=None):
    if send("status").get("screen") != "inventory":
        # Approach opposite faces so a second player cannot intercept the click.
        if host is None:
            send(f"command tp @s {x + 0.5} 105 -2.95 0 9")
            send("look 0 9")
        else:
            host(f"command tp PantryGuest {x + 0.5} 105 3.95 180 9")
            send("look 180 9")
        wait_for(lambda: (send("status").get("target") or {}).get("pos") == [x, 106, 0])
        send("wait 6")
        send("mouse right click")
        wait_for(lambda: send("status").get("screen") == "inventory")
    return {v["slot"]: v["stack"]["item"] for v in send("menu")["slots"]}


def check_automation(host, observer, home, headless=False):
    host("command clear @s")
    host("fill -5 104 -5 12 104 5 minecraft:stone")
    host("fill -5 105 -5 12 111 5 minecraft:air")

    # Top exposes only the six ingredient slots. Any item is accepted by the
    # underlying ItemStackHandler, even when it cannot match a cooking recipe.
    host("setblock 0 105 0 minecraft:stone")
    host(f"setblock 0 106 0 {POT}")
    host("setblock 0 107 0 minecraft:hopper[facing=down]")
    host("command item replace block 0 107 0 container.0 with minecraft:dirt 4")
    has_item(host, (0, 107, 0), None)
    slots = pot_slots(host, 0)
    assert slots.get(300) == "minecraft:dirt", slots
    assert next(v["stack"]["count"] for v in host("menu")["slots"] if v["slot"] == 300) == 4
    host("close")
    print("PASS top hopper inserts unfiltered items", flush=True)

    # A hopper below reads only output slot 8. It cannot pull ingredient dirt.
    host("setblock 0 105 0 minecraft:hopper[facing=down]")
    host("wait 20")
    has_item(host, (0, 105, 0), None)
    slots = pot_slots(host, 0)
    assert slots.get(300) == "minecraft:dirt", slots
    assert next(v["stack"]["count"] for v in host("menu")["slots"] if v["slot"] == 300) == 4
    host("close")
    print("PASS bottom hopper cannot extract ingredients", flush=True)

    # Side faces expose only serving-container slot 7. A bowl is held there,
    # and a different item cannot displace it.
    host("setblock -1 106 0 minecraft:hopper[facing=east]")
    host("command item replace block -1 106 0 container.0 with minecraft:bowl")
    has_item(host, (-1, 106, 0), None)
    slots = pot_slots(host, 0)
    assert slots.get(307) == "minecraft:bowl", slots
    host("close")
    print("PASS side hopper inserts a serving container", flush=True)

    # A dropper pulse inserts exactly one item through the top face.
    host("setblock 0 107 0 minecraft:dropper[facing=down]")
    host("command item replace block 0 107 0 container.0 with minecraft:egg 2")
    host("setblock 1 107 0 minecraft:redstone_block")
    wait_for(lambda: "triggered=true" in block(host, (0, 107, 0))["state"])
    host("wait 12")
    host("setblock 1 107 0 minecraft:air")
    wait_for(lambda: "triggered=false" in block(host, (0, 107, 0))["state"])
    has_item(host, (0, 107, 0), "minecraft:egg")
    slots = pot_slots(host, 0)
    assert slots.get(301) == "minecraft:egg", slots
    assert next(v["stack"]["count"] for v in host("menu")["slots"] if v["slot"] == 301) == 1
    host("close")
    print("PASS one dropper pulse inserts one top-face item", flush=True)

    # Cook rice on a second pot with a side-fed bowl, then replace the stove
    # with a hopper to check that the bottom face exposes the served output.
    x = 5
    host("setblock 5 105 0 farmersdelight:stove[lit=false]")
    host(f"setblock {x} 106 0 {POT}")
    host(f"setblock {x} 107 0 minecraft:hopper[facing=down]")
    host(f"command item replace block {x} 107 0 container.0 with farmersdelight:rice")
    host(f"setblock 4 106 0 minecraft:hopper[facing=east]")
    host("command item replace block 4 106 0 container.0 with minecraft:bowl")
    has_item(host, (x, 107, 0), None)
    has_item(host, (4, 106, 0), None)

    host("setblock 6 105 0 minecraft:stone")
    host("setblock 7 105 0 minecraft:stone")
    host("setblock 6 106 0 minecraft:comparator[facing=west]")
    host("setblock 7 106 0 minecraft:redstone_wire")
    signal(observer, (7, 106, 0), 1)
    slots = pot_slots(host, x)
    assert slots.get(300) == "farmersdelight:rice", slots
    assert slots.get(307) == "minecraft:bowl", slots
    if not headless:
        host(f"screenshot {home / 'pot-ingredients.png'}")
    host("close")
    host("setblock 5 105 0 farmersdelight:stove[lit=true]")
    wait_for(lambda: pot_slots(host, x).get(308) == "farmersdelight:cooked_rice", 20)
    host("close")
    # Lock the hopper during setup, then let it try a full inventory.
    host("setblock 5 104 0 minecraft:redstone_block")
    host("setblock 5 105 0 minecraft:hopper[facing=down]")
    for slot in range(5):
        host(f"command item replace block 5 105 0 container.{slot} with minecraft:stone 64")
    host("setblock 5 104 0 minecraft:stone")
    host("wait 20")
    slots = pot_slots(host, x)
    assert slots.get(308) == "farmersdelight:cooked_rice", slots
    host("close")
    signal(observer, (7, 106, 0), 1)
    print("PASS full hopper leaves the cooked output in the pot", flush=True)
    host("command item replace block 5 105 0 container.0 with minecraft:air")
    has_item(host, (5, 105, 0), "farmersdelight:cooked_rice")
    signal(observer, (7, 106, 0), 0)
    print("PASS bottom hopper receives cooked output after the JAR timer", flush=True)


def expect_pot(host, observer, x, expected):
    # The guest can inspect the same server-owned inventory. Use the host's
    # command privileges to position it, then let it open the pot itself.
    clients = (host,) if host is observer else (host, observer)
    for client in clients:
        pot_slots(client, x, host=host if client is not host else None)

        def contents():
            return {v["slot"] - 300: (v["stack"]["item"], v["stack"]["count"])
                    for v in client("menu")["slots"] if 300 <= v["slot"] < 309}

        try:
            wait_for(lambda: contents() == expected, 12)
        except TimeoutError as exc:
            raise AssertionError((x, expected, contents())) from exc
        finally:
            client("close")


def check_create(host, observer):
    host("command clear @s")
    if observer is not host:
        host("command clear PantryGuest")
    host("fill -2 104 -4 4 104 4 minecraft:stone")
    host("fill -2 105 -4 4 111 4 minecraft:air")

    # Keep both players in the test world's spawn chunks while they inspect the pot.
    # A Create chute pulls rice from a hopper above and feeds the pot through its top face.
    x = 0
    host(f"setblock {x} 106 0 {POT}")
    host(f"setblock {x} 107 0 create:chute[facing=down]")
    host(f"setblock {x} 108 0 minecraft:hopper[facing=down]")
    host(f"command item replace block {x} 108 0 container.0 with farmersdelight:rice 3")
    expect_pot(host, observer, x, {0: ("farmersdelight:rice", 3)})
    print("PASS Create chute inserts into the cooking pot", flush=True)

    # A dropper releases one rice into a collecting funnel above the pot.
    x = 1
    host(f"setblock {x} 106 0 {POT}")
    host(f"setblock {x} 107 0 create:andesite_funnel[facing=up,extracting=false,powered=false]")
    host(f"setblock {x} 108 0 minecraft:dropper[facing=down]")
    host(f"command item replace block {x} 108 0 container.0 with farmersdelight:rice 2")
    host(f"setblock {x + 1} 108 0 minecraft:redstone_block")
    wait_for(lambda: "triggered=true" in block(host, (x, 108, 0))["state"])
    host("wait 12")
    host(f"setblock {x + 1} 108 0 minecraft:air")
    wait_for(lambda: "triggered=false" in block(host, (x, 108, 0))["state"])
    expect_pot(host, observer, x, {0: ("farmersdelight:rice", 1)})
    print("PASS Create funnel inserts into the cooking pot", flush=True)

    # A second portion of raw rice must not prevent extraction from slot 8.
    # Keep the side hopper clear of the pot used by the collecting funnel.
    x = 3
    host(f"setblock {x} 105 0 farmersdelight:stove[lit=false]")
    host(f"setblock {x} 106 0 {POT}")
    host(f"setblock {x} 107 0 minecraft:hopper[facing=down]")
    host(f"command item replace block {x} 107 0 container.0 with farmersdelight:rice 2")
    host(f"setblock {x - 1} 106 0 minecraft:hopper[facing=east]")
    host(f"command item replace block {x - 1} 106 0 container.0 with minecraft:bowl")
    has_item(host, (x, 107, 0), None)
    has_item(host, (x - 1, 106, 0), None)
    host("close")
    host(f"setblock {x} 105 0 farmersdelight:stove[lit=true]")
    wait_for(lambda: pot_slots(host, x).get(308) == "farmersdelight:cooked_rice", 20)
    host("close")
    host(f"setblock {x} 105 0 minecraft:air")
    expect_pot(host, observer, x, {0: ("farmersdelight:rice", 1), 8: ("farmersdelight:cooked_rice", 1)})
    host(f"setblock {x} 104 0 minecraft:hopper[facing=down]")
    host(f"setblock {x} 105 0 create:andesite_funnel[facing=down,extracting=true,powered=false]")
    has_item(host, (x, 104, 0), "farmersdelight:cooked_rice")
    expect_pot(host, observer, x, {0: ("farmersdelight:rice", 1)})
    print("PASS Create funnel extracts cooked output through the pot's bottom face", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Read the comparator from a second loopback client")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer and skip screenshots")
    parser.add_argument("--create", action="store_true", help="Also test Create funnel and chute transfers")
    parser.add_argument(
        "--create-package",
        type=Path,
        help="Staged Create native package directory to copy into the isolated game profile",
    )
    args = parser.parse_args()
    if args.create and args.create_package is None:
        parser.error("--create requires --create-package with a staged Create package directory")
    if args.create_package is not None and not args.create:
        parser.error("--create-package is only used with --create")
    with instance(args) as (host, home):
        with observe(args, host) as observer:
            check_automation(host, observer, home, args.headless)
            if args.create:
                check_create(host, observer)


if __name__ == "__main__":
    main()
