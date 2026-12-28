"""Verify rich soil, its farmland, and automated bone meal on a scratch Tachyon server."""

import argparse
from pathlib import Path

from board_test import observe
from heat_test import instance, wait_for
from rice_test import PANICLE, RICE
from tomato_test import HANGING, ROPE, VINE, expect


RICH = "farmersdelight:rich_soil"
FIELD = "farmersdelight:rich_soil_farmland"
VINES = "minecraft:cave_vines[age=25,berries=false]"


def check_support(host, observer):
    # A neighbour update must recheck the supporting block even in full sun.
    for ground, plant in ((FIELD, "minecraft:wheat"), (FIELD, VINE),
                          (RICH, "minecraft:red_mushroom"),
                          ("farmersdelight:organic_compost", "minecraft:brown_mushroom")):
        host("setblock 0 106 0 minecraft:air")
        host("setblock 0 105 0 " + ground)
        host("setblock 0 106 0 " + plant)
        host("setblock 1 106 0 minecraft:stone")
        host("setblock 1 106 0 minecraft:air")
        host("wait 8")
        expect(observer, 106, plant)
    print("PASS wheat, tomatoes and both mushrooms survive side updates in sunlight", flush=True)


def check_dispenser(host, observer):
    host("setblock 0 106 0 minecraft:air")
    host("setblock 0 106 1 minecraft:dispenser[facing=north]")
    host("command item replace block 0 106 1 container.0 with minecraft:bone_meal 3")

    def pulse(left):
        host("setblock 0 106 2 minecraft:redstone_block")
        host("wait 12")
        host("setblock 0 106 2 minecraft:air")
        host("wait 6")
        host(f"command execute if items block 0 106 1 container.0 minecraft:bone_meal[count~{left}] "
             f"run setblock {left} 105 4 minecraft:gold_block")
        wait_for(lambda: observer(f"block {left} 105 4")["block"] == "minecraft:gold_block")

    host("setblock 0 105 0 " + RICH)
    host(f"setblock 0 106 0 {RICE}[age=3]")
    pulse(2)
    expect(observer, 106, RICE, "supporting=true")
    expect(observer, 107, PANICLE)
    host("setblock 0 107 0 minecraft:air")
    host("setblock 0 106 0 minecraft:air")
    host("setblock 0 105 0 " + FIELD)
    host(f"setblock 0 106 0 {VINE}[age=3]")
    host("setblock 0 107 0 " + ROPE)
    pulse(1)
    expect(observer, 106, VINE, "age=3")
    expect(observer, 107, HANGING, "age=0", "rope_source=farmersdelight")
    print("PASS dispenser sprouts rice and grows ripe tomatoes onto rope without harvesting", flush=True)


def check_boost(host, observer):
    # A vine with age 25 cannot extend. A crop at light 8 survives but cannot
    # grow on its own. Use dry farmland and plain dirt as negative controls.
    host("command weather clear")
    host("fill -6 105 -6 6 110 6 minecraft:air")
    host("fill -13 111 -13 13 111 13 minecraft:stone")
    host("fill -1 106 4 1 107 6 minecraft:stone")
    host("setblock 0 107 5 minecraft:water")
    for z in (-3, 3):
        host(f"fill -3 109 {z} 3 109 {z} minecraft:light[level=9]")
        moisture = 7 if z < 0 else 0
        host(f"fill -3 107 {z} 3 107 {z} {FIELD}[moisture={moisture}]")
    host(f"fill -3 107 0 3 107 0 {RICH}")
    host("fill -3 107 1 3 107 1 minecraft:dirt")
    host("fill -3 108 0 3 108 0 minecraft:short_grass")
    for z in (0, 1, -3, 3):
        host(f"fill -3 106 {z} 3 106 {z} {VINES}")
    for z in (-3, 3):
        def ready():
            light = host(f"light -3 108 {z} 3 108 {z}")
            return light["block"] == "8" * 7 and max(int(n, 16) for n in light["sky"]) < 9

        wait_for(ready)
        host(f"fill -3 108 {z} 3 108 {z} minecraft:wheat[age=0]")
    host("wait 10")

    def row(y, z):
        return [observer(f"block {x} {y} {z}")["state"] for x in range(-3, 4)]

    for z in (-3, 0, 1, 3):
        assert row(106, z) == [VINES] * 7, row(106, z)
    for z in (-3, 3):
        assert row(108, z) == ["minecraft:wheat[age=0]"] * 7, row(108, z)
    host("command gamerule random_tick_speed 1024")
    try:
        host("wait 240")
    finally:
        host("command gamerule random_tick_speed 0")
    host("wait 10")
    assert row(108, 0) == ["minecraft:short_grass"] * 7, row(108, 0)
    assert row(106, 1) == [VINES] * 7, row(106, 1)
    assert all("berries=true" in v for v in row(106, 0)), row(106, 0)
    print("PASS rich soil skips short grass and feeds vines below, plain dirt does neither", flush=True)
    assert row(107, -3) == [FIELD + "[moisture=0]"] * 7, row(107, -3)
    assert row(108, -3) == ["minecraft:wheat[age=0]"] * 7, row(108, -3)
    assert row(106, -3) == [VINES] * 7, row(106, -3)
    assert row(107, 3) == [FIELD + "[moisture=7]"] * 7, row(107, 3)
    assert all(w.startswith("minecraft:wheat[age=") and "age=0" not in w for w in row(108, 3)), row(108, 3)
    assert any("berries=true" in v for v in row(106, 3)), row(106, 3)
    print("PASS only hydrated farmland feeds wheat at light 8 and then vines underneath", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Read block states from a second loopback client")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("fill -6 104 -6 6 104 6 minecraft:stone")
        host("fill -6 105 -6 6 112 6 minecraft:air")
        host("command tp @s 0.5 105 -5.5")
        with observe(args, host) as observer:
            check_support(host, observer)
            check_dispenser(host, observer)
            check_boost(host, observer)


if __name__ == "__main__":
    main()
