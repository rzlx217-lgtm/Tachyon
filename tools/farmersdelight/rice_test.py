"""Check rice planting, support, light and fertilizer use with isolated Tachyon clients."""

import argparse
from pathlib import Path

from board_test import equip, observe
from heat_test import count, instance, wait_for
from tomato_test import MEAL, click, expect


RICE = "farmersdelight:rice"
PANICLE = "farmersdelight:rice_panicles"


def check_rice(host, observer):
    host("command gamemode survival @s")
    host("command clear @s")
    host("setblock 0 105 0 minecraft:dirt")
    host(f"setblock 0 106 0 {RICE}[age=3]")
    host("setblock 0 107 0 minecraft:stone")
    expect(observer, 106, RICE, "age=3", "supporting=false")
    expect(observer, 107, "minecraft:stone")
    equip(host, MEAL, 8)

    def fertilize(y, remaining):
        click(host, y)
        host("wait 8")
        try:
            wait_for(lambda: count(host, MEAL) == remaining, 4)
        except TimeoutError as exc:
            raise AssertionError((y, remaining, count(host, MEAL), host("block 0 106 0"),
                                  host("block 0 107 0"))) from exc

    fertilize(106, 7)
    expect(observer, 106, RICE, "age=3", "supporting=false")
    expect(observer, 107, "minecraft:stone")
    print("PASS a blocked stalk consumes bone meal without replacing the obstruction", flush=True)

    host("setblock 0 107 0 minecraft:air")
    expect(observer, 107, "minecraft:air")
    fertilize(106, 6)
    expect(observer, 106, RICE, "age=3", "supporting=true")
    expect(observer, 107, PANICLE)
    print("PASS a free stalk sprouts a panicle and marks the base as supporting", flush=True)

    for y, remaining in ((106, 5), (107, 4)):
        host(f"setblock 0 107 0 {PANICLE}[age=1]")
        expect(observer, 107, PANICLE, "age=1")
        fertilize(y, remaining)
        expect(observer, 106, RICE, "age=3", "supporting=true")
        assert any(f"age={age}" in observer("block 0 107 0")["state"] for age in (1, 2))
    print("PASS both halves accept bone meal on an immature panicle", flush=True)

    host(f"setblock 0 107 0 {PANICLE}[age=3]")
    expect(observer, 107, PANICLE, "age=3")
    fertilize(106, 4)
    fertilize(107, 4)
    expect(observer, 107, PANICLE, "age=3")
    print("PASS neither half consumes bone meal when the panicle is ripe", flush=True)


def check_soil(host, observer):
    # Enclose a source so neither drainage nor a second source masks a failure.
    host("command gamemode creative @s")
    host("command clear @s")
    host("fill -1 105 -1 1 106 1 minecraft:stone")
    host("setblock 0 107 0 minecraft:air")
    host("setblock 0 105 0 minecraft:dirt")
    host("setblock 0 106 0 minecraft:water")
    host("command tp @s 0.5 107 -0.25 0 69")
    host("look 0 69")
    equip(host, RICE)

    def plant(soil):
        host("setblock 0 105 0 " + soil)
        expect(observer, 105, soil)
        expect(observer, 106, "minecraft:water", "level=0")
        host("wait 6")
        wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])
        host("mouse right click")
        expect(observer, 106, RICE, "age=0", "supporting=false")

    plant("minecraft:dirt")
    host(f"setblock 0 106 0 {RICE}[age=3]")
    host(f"setblock 0 107 0 {PANICLE}[age=3]")
    expect(observer, 106, RICE, "supporting=true")
    expect(observer, 107, PANICLE, "age=3")
    for soil in ("minecraft:mud", "farmersdelight:rich_soil", "minecraft:muddy_mangrove_roots"):
        host("setblock 0 105 0 " + soil)
        expect(observer, 105, soil)
        expect(observer, 106, RICE, "age=3", "supporting=true")
        expect(observer, 107, PANICLE, "age=3")
    host("setblock 0 105 0 minecraft:stone")
    expect(observer, 105, "minecraft:stone")
    expect(observer, 106, "minecraft:water", "level=0")
    expect(observer, 107, "minecraft:air")
    print("PASS replacing rice soil with stone removes both halves and restores the source", flush=True)
    host("wait 6")
    host("mouse right click")
    host("wait 8")
    expect(observer, 106, "minecraft:water", "level=0")
    plant("minecraft:moss_block")
    print("PASS rice refuses stone and can be replanted on moss", flush=True)


def check_dry_placement(host, observer):
    host("command gamemode survival @s")
    host("command clear @s")
    host("fill -2 105 -2 2 107 2 minecraft:air")
    host("command tp @s 0.5 105 -1.5 0 22")
    equip(host, RICE, 4)
    hint = "This seed must be planted in shallow water."
    # At this distance pitch 30 hits the side, pitch 22 hits the top.
    for soil, pitch, show in (("minecraft:stone", 22, False), ("minecraft:dirt", 30, False),
                              ("minecraft:dirt", 22, True)):
        host(f"look 0 {pitch}")
        host("setblock 0 105 0 " + soil)
        expect(observer, 105, soil)
        host("wait 6")
        wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])
        host("mouse right click")
        host("wait 8")
        expect(observer, 106, "minecraft:air")
        assert count(host, RICE) == 4
        if show:
            wait_for(lambda: host("messages").get("actionbar") == hint, 4)
        else:
            assert host("messages").get("actionbar") != hint
        if observer is not host:
            assert observer("messages").get("actionbar") != hint
    print("PASS only the planter sees the shallow-water hint on dry dirt", flush=True)


def check_shade(host, observer):
    # Change the light from two blocks away, then trigger updateShape from
    # the side. A light change alone does not break an existing panicle.
    host("command tp @s 0.5 105 -3.5")
    host("fill -10 111 -10 10 111 10 minecraft:stone")
    host("setblock 0 105 0 minecraft:dirt")
    host("setblock 0 107 2 minecraft:light[level=10]")
    host(f"setblock 0 106 0 {RICE}[age=3]")

    def at_light(level):
        light = host("light 0 107 0 0 107 0")
        return light["block"] == str(level) and int(light["sky"], 16) < 8

    wait_for(lambda: at_light(8))
    host(f"setblock 0 107 0 {PANICLE}[age=2]")
    expect(observer, 106, RICE, "supporting=true")
    expect(observer, 107, PANICLE, "age=2")
    host("setblock 1 107 0 minecraft:stone")
    host("wait 8")
    expect(observer, 107, PANICLE, "age=2")
    host("setblock 0 107 2 minecraft:light[level=9]")
    wait_for(lambda: at_light(7))
    expect(observer, 107, PANICLE, "age=2")
    host("setblock 1 107 0 minecraft:air")
    expect(observer, 107, "minecraft:air")
    expect(observer, 106, RICE, "age=3", "supporting=false")
    host("setblock 0 107 2 minecraft:air")
    print("PASS side updates keep panicles at light 8 and detach them at 7", flush=True)


def check_light(host, observer):
    # Swap the light at the plant and the block above. Both rows have enough
    # light to survive, but only the first has enough for CropBlock.randomTick.
    host("command tp @s 6.5 105 -2.5")
    host("fill -8 111 -9 21 111 13 minecraft:stone")
    host("fill 0 105 -1 13 106 5 minecraft:dirt")
    host("fill 1 107 -1 12 107 -1 minecraft:light[level=10]")
    host("fill 1 108 5 12 108 5 minecraft:light[level=10]")

    def ages(z):
        states = [observer(f"block {x} 107 {z}")["state"] for x in range(1, 13)]
        return [next((a for a in range(4) if state == f"{PANICLE}[age={a}]"), None)
                for state in states]

    def lighting(z, lower, upper):
        light = host(f"light 1 107 {z} 12 108 {z}")
        return (light["block"] == lower * 12 + upper * 12
                and max(int(v, 16) for v in light["sky"]) < 8)

    wait_for(lambda: lighting(0, "9", "8") and lighting(4, "8", "9"))
    for z in (0, 4):
        host(f"fill 1 106 {z} 12 106 {z} {RICE}[age=3]")
        host(f"fill 1 107 {z} 12 107 {z} {PANICLE}[age=0]")
    wait_for(lambda: ages(0) == ages(4) == [0] * 12)
    # Check whether any plant grows, never an exact frequency. At 512 draws
    # per section for 200 ticks the bright row gets about 300 random ticks.
    host("command gamerule random_tick_speed 512")
    try:
        host("wait 200")
    finally:
        host("command gamerule random_tick_speed 0")
    host("wait 8")
    bright, dim = ages(0), ages(4)
    assert None not in bright and any(bright) and dim == [0] * 12, (bright, dim)
    print("PASS panicles grow at light 9 and stay at age 0 at light 8", bright, dim, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe rice from a loopback guest")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    parser.add_argument("--light", action="store_true", help="Check panicle survival and growth at light levels 7 to 9")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("fill -5 104 -5 15 104 5 minecraft:stone")
        host("fill -5 105 -5 15 112 5 minecraft:air")
        with observe(args, host) as observer:
            if args.light:
                check_shade(host, observer)
                check_light(host, observer)
            else:
                check_rice(host, observer)
                check_soil(host, observer)
                check_dry_placement(host, observer)


if __name__ == "__main__":
    main()
