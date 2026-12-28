"""Check rice stalk and panicle fertilizer use with isolated Tachyon clients."""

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


if __name__ == "__main__":
    main()
