"""Check rice planting, support and fertilizer use with isolated Tachyon clients."""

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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe rice from a loopback guest")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 112 5 minecraft:air")
        with observe(args, host) as observer:
            check_rice(host, observer)
            check_soil(host, observer)


if __name__ == "__main__":
    main()
