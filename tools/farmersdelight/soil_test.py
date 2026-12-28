"""Verify rich soil, its farmland, and automated bone meal on a scratch Tachyon server."""

import argparse
import re
from pathlib import Path

from board_test import observe
from heat_test import instance, wait_for
from rice_test import PANICLE, RICE
from tomato_test import HANGING, ROPE, VINE, expect


RICH = "farmersdelight:rich_soil"
FIELD = "farmersdelight:rich_soil_farmland"
VINES = "minecraft:cave_vines[age=25,berries=false]"


def check_farmland(host, observer):
    # A solid cover schedules conversion on the next tick. Only the two
    # uncarved fruits are exceptions on rich farmland.
    for ground, base in ((FIELD, RICH), ("minecraft:farmland", "minecraft:dirt")):
        for cover in ("melon", "pumpkin", "carved_pumpkin", "stone"):
            host("setblock 0 106 0 minecraft:air")
            host(f"setblock 0 105 0 {ground}[moisture=5]")
            expect(observer, 105, ground, "moisture=5")
            host(f"setblock 0 106 0 minecraft:{cover}")
            expect(observer, 106, "minecraft:" + cover)
            host("wait 8")
            if ground == FIELD and cover in ("melon", "pumpkin"):
                assert observer("block 0 105 0")["state"] == FIELD + "[moisture=5]", cover
            else:
                expect(observer, 105, base)
    print("PASS melon and pumpkin preserve rich farmland only, stone and carved pumpkins revert it", flush=True)

    host("setblock 0 106 0 minecraft:air")
    host("command gamerule minecraft:natural_health_regeneration false")
    host("command gamemode survival @s")
    wait_for(lambda: not host("status")["creative"])
    damage = []
    for ground, result, top in (("minecraft:farmland", "minecraft:dirt", 106), (FIELD, FIELD, 105 + 15 / 16)):
        host(f"setblock 0 105 0 {ground}[moisture=5]")
        expect(observer, 105, ground, "moisture=5")
        host("wait 22")
        before = host("status")["player"]["health"]
        host("command tp @s 0.5 112 0.5 0 90")
        wait_for(lambda: host("status")["player"]["position"][1] > 110)
        host("wait 35")
        player = host("status")["player"]
        assert player["on_ground"] and player["position"][1] == top, player
        damage.append(before - player["health"])
        expect(observer, 105, result)
    assert damage[0] == damage[1] > 0, damage
    assert observer("block 0 105 0")["state"] == FIELD + "[moisture=5]"
    print("PASS a fall hurts equally on both fields but tramples only vanilla farmland", damage, flush=True)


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


def check_compost(host, observer):
    # The signal decreases at each stage. Let the last conversion happen on
    # the server so a client must also see the comparator turn off by itself.
    host("fill -2 105 -1 2 108 2 minecraft:air")
    host("setblock 1 105 0 minecraft:comparator[facing=west]")
    host("setblock 2 105 0 minecraft:redstone_wire")

    def signal(expected):
        def read():
            wire = observer("block 2 105 0")["state"]
            match = re.search(r"power=(\d+)", wire)
            return int(match[1]) if match else None

        try:
            wait_for(lambda: read() == expected, 5)
        except TimeoutError as exc:
            raise AssertionError((observer("block 0 105 0"), expected, read())) from exc

    for stage, power in enumerate((8, 7, 6, 5, 4, 3, 2, 1)):
        host(f"setblock 0 105 0 farmersdelight:organic_compost[composting={stage}]")
        signal(power)
    host("fill -1 104 -1 1 104 1 minecraft:mycelium")
    # Seagrass supplies water even though it has no waterlogged property.
    host("fill -5 105 -1 -3 106 1 minecraft:stone")
    host("setblock -4 106 0 minecraft:seagrass")
    host(f"setblock -2 106 0 {FIELD}[moisture=0]")
    host("wait 8")
    assert observer("block -4 106 0")["block"] == "minecraft:seagrass"
    host("command gamerule random_tick_speed 1024")
    try:
        host("wait 200")
    finally:
        host("command gamerule random_tick_speed 0")
    expect(observer, 105, RICH)
    signal(0)
    assert observer("block -2 106 0")["state"] == FIELD + "[moisture=7]"
    print("PASS compost signals 8 through 1 then clears, and submerged plants hydrate rich farmland", flush=True)


def check_boost(host, observer, *, disabled=False):
    # A vine with age 25 cannot extend. A crop at light 8 survives but cannot
    # grow on its own. Use dry farmland and plain dirt as negative controls.
    host("command weather clear")
    host("fill -6 105 -6 6 110 6 minecraft:air")
    host("fill -13 111 -13 13 111 13 minecraft:stone")
    # Ripe glow berries emit light 14. Shield both rows, including their
    # ends, so the control cannot start growing naturally during the run.
    for z in (-3, 3):
        host(f"fill -6 107 {z - 1} 6 107 {z + 1} minecraft:stone")
    host("fill -6 108 -2 6 110 -2 minecraft:stone")
    host("fill -6 108 2 6 110 2 minecraft:stone")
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

    def controlled_light(z):
        light = host(f"light -3 108 {z} 3 108 {z}")
        return light["block"] == "8" * 7 and max(int(n, 16) for n in light["sky"]) < 9

    for z in (-3, 3):
        wait_for(lambda: controlled_light(z))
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
    for z in (-3, 3):
        assert controlled_light(z), host(f"light -3 108 {z} 3 108 {z}")
    assert row(108, 0) == ["minecraft:short_grass"] * 7, row(108, 0)
    assert row(106, 1) == [VINES] * 7, row(106, 1)
    if disabled:
        assert row(107, 3) == [FIELD + "[moisture=7]"] * 7, row(107, 3)
        for z in (-3, 3):
            assert row(108, z) == ["minecraft:wheat[age=0]"] * 7, row(108, z)
        for z in (-3, 0, 3):
            assert row(106, z) == [VINES] * 7, row(106, z)
        print("PASS zero boost chance leaves wheat and vines unchanged on both kinds of soil", flush=True)
        return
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
    parser.add_argument("--farmland", action="store_true", help="Check solid covers and trampling only")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("fill -6 104 -6 6 104 6 minecraft:stone")
        host("fill -6 105 -6 6 112 6 minecraft:air")
        host("command tp @s 0.5 105 -5.5")
        with observe(args, host) as observer:
            if args.farmland:
                check_farmland(host, observer)
                return
            check_support(host, observer)
            check_dispenser(host, observer)
            check_compost(host, observer)
            check_boost(host, observer)


if __name__ == "__main__":
    main()
