"""Exercise Pick Block on the crops with separate seed or mushroom items."""

import argparse
from pathlib import Path

from board_test import equip, observe
from heat_test import count, instance, wait_for
from tomato_test import aim, expect


def check_pick(host, observer):
    for soil, lower, upper, item in (
        ("dirt", "rice", "rice_panicles", "farmersdelight:rice"),
        ("farmland", "tomatoes", "tomatoes_on_rope", "farmersdelight:tomato_seeds"),
        ("mycelium", "brown_mushroom_colony", None, "minecraft:brown_mushroom"),
        ("mycelium", "red_mushroom_colony", None, "minecraft:red_mushroom"),
    ):
        host("setblock 0 107 0 minecraft:air")
        host("setblock 0 106 0 minecraft:air")
        host("setblock 0 105 0 minecraft:" + soil)
        host(f"setblock 0 106 0 farmersdelight:{lower}[age=3]")
        if upper:
            host(f"setblock 0 107 0 farmersdelight:{upper}[age=3]")
        for y, crop in ((106, lower), (107, upper)):
            if not crop:
                continue
            equip(host, "minecraft:air")
            expect(observer, y, "farmersdelight:" + crop, "age=3")
            aim(host, y)
            host("mouse middle click")
            try:
                wait_for(lambda: (host("inventory").get("held") or {}).get("item") == item, 4)
            except TimeoutError as exc:
                raise AssertionError((crop, item, host("inventory").get("held"))) from exc
            assert count(host, item) == 1
            expect(observer, y, "farmersdelight:" + crop, "age=3")
            if observer is not host:
                assert count(observer, item) == 0
            print("PASS", crop, "picks", item, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Verify the crop and inventory on a second client")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 112 5 minecraft:air")
        with observe(args, host) as observer:
            check_pick(host, observer)


if __name__ == "__main__":
    main()
