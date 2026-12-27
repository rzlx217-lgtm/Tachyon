"""Check water sources, flowing water, buckets and supports on isolated clients."""

import argparse
from pathlib import Path

from board_test import equip, expect, observe, state
from heat_test import count, instance, wait_for


POT = "farmersdelight:cooking_pot"
PAN = "farmersdelight:skillet"
ROPE = "farmersdelight:rope"
NET = "farmersdelight:safety_net"
BASKETS = ("farmersdelight:wooden_basket", "farmersdelight:bamboo_basket")


def click(host, item, target_y, *, sneak=True, amount=1):
    equip(host, item, amount)
    if sneak:
        host("key shift down")
    try:
        wait_for(lambda: host("state")["player"]["sneaking"] == sneak)
        host("wait 6")
        try:
            wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, target_y, 0])
        except TimeoutError as exc:
            raise AssertionError((item, target_y, host("status").get("target"), state(host))) from exc
        host("mouse right click")
        host("wait 6")
    finally:
        if sneak:
            host("key shift up")


def check_water(host, observer, home):
    for item, props in ((POT, ("facing=north", "support=none")),
                        (PAN, ("facing=south", "support=false")), (ROPE, ()), (NET, ()),
                        *((basket, ("facing=up", "enabled=true")) for basket in BASKETS)):
        # A stone rim holds the player above the cell while crouching. The
        # first click must hit its floor, not the rim or the water surface.
        host("setblock 0 105 0 minecraft:water")
        expect(host, 0, "minecraft:water[level=0]")
        host("command tp @s 0.5 106 -0.25 0 69")
        host("look 0 69")
        click(host, item, 104)
        expect(observer, 0, item, "waterlogged=true", *props)
        if item in (POT, PAN):
            tray = "support=tray" if item == POT else "support=true"
            host("setblock 0 104 0 minecraft:campfire[lit=false]")
            expect(observer, 0, item, tray, "waterlogged=true")
            host("setblock 0 104 0 minecraft:stone")
            expect(observer, 0, item, "waterlogged=true", *props)
        print("PASS source and support", state(observer), flush=True)
        click(host, "minecraft:bucket", 105)
        expect(observer, 0, item, "waterlogged=false", *props)
        click(host, "minecraft:water_bucket", 105)
        expect(observer, 0, item, "waterlogged=true", *props)
        assert observer("block 0 106 0")["block"] == "minecraft:air"
        host(f"screenshot {home / (item.split(':')[1] + '-water.png')}")
        print("PASS drain and refill", item, flush=True)


def check_flow(host, observer):
    # Only one adjacent source, so the flow cannot form another source.
    for item in (POT, PAN, ROPE, NET, *BASKETS):
        host("setblock -1 105 0 minecraft:water")
        host("setblock 0 105 0 minecraft:air")
        expect(host, 0, "minecraft:water[level=1]")
        click(host, item, 104)
        expect(observer, 0, item, "waterlogged=false")
        host("setblock -1 105 0 minecraft:stone")
        print("PASS flow did not become a source", state(observer), flush=True)

    host(f"setblock 0 105 0 {POT}[support=handle,waterlogged=true]")
    expect(observer, 0, POT, "support=handle")
    host("setblock 0 104 0 minecraft:campfire[lit=false]")
    wait_for(lambda: observer("block 0 104 0")["block"] == "minecraft:campfire")
    host("setblock 0 106 0 minecraft:stone")
    wait_for(lambda: observer("block 0 106 0")["block"] == "minecraft:stone")
    expect(observer, 0, POT, "support=handle", "waterlogged=true")
    print("PASS hanging pot keeps handle", flush=True)


def check_skillet(host, observer):
    # Check survival consumption while standing outside pickup range.
    host("fill -2 105 -4 2 106 2 minecraft:air")
    host("setblock 0 104 0 minecraft:stone")
    host(f"setblock 0 105 0 {PAN}")
    host("command tp @s 0.5 105 -2.5 0 26")
    host("look 0 26")
    host("command gamemode survival @s")
    wait_for(lambda: not host("status")["creative"])
    expect(observer, 0, PAN, "waterlogged=false")
    click(host, "minecraft:beef", 105, sneak=False, amount=3)
    wait_for(lambda: count(host, "minecraft:beef") == 0)
    click(host, "minecraft:water_bucket", 105)
    expect(observer, 0, PAN, "waterlogged=true")

    def dropped():
        items = (v["item"] for v in observer("entities 12 minecraft:item")["entities"])
        return sum(i["count"] for i in items if i["item"] == "minecraft:beef")

    wait_for(lambda: dropped() == 3)
    click(host, "minecraft:beef", 105, sneak=False, amount=2)
    assert count(host, "minecraft:beef") == 2 and dropped() == 3
    print("PASS submerged skillet ejects three beef and refuses two more", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe from a second loopback client")
    args = parser.parse_args()
    with instance(args) as (host, home):
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 111 5 minecraft:air")
        host("fill -2 105 -1 2 105 1 minecraft:stone")
        host("command clear @s")
        host("hotbar 1")
        with observe(args, host) as observer:
            check_water(host, observer, home)
            check_flow(host, observer)
            check_skillet(host, observer)


if __name__ == "__main__":
    main()
