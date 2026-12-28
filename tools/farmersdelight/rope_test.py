"""Check hanging tomato removal with declaration-only ropes on a scratch server."""

import argparse
import json
from pathlib import Path
import tempfile

from board_test import observe
from heat_test import instance, wait_for
from tomato_test import HANGING, MEAL, ROPE, VINE, aim, expect


def rope_fixture(root, namespace):
    # Only IDs and a simple block template. No companion code, tags or art.
    package = root / namespace
    blocks = package / "data" / namespace / "horizon" / "block"
    blocks.mkdir(parents=True)
    (package / "horizon-mod.toml").write_text(
        f'id = "{namespace}"\nname = "Rope fixture {namespace}"\nversion = "1.0.0"\n'
        'api = "0.2"\nside = "both"\ncapabilities = ["registries"]\n', encoding="utf-8")
    (blocks / "rope.json").write_text(json.dumps({"item": False, "template": "minecraft:iron_chain"}), encoding="utf-8")
    return package


def check_ropes(host, observer):
    host("setblock 0 105 0 minecraft:farmland[moisture=7]")
    host("setblock 1 107 0 minecraft:iron_bars")
    host("setblock -1 107 0 minecraft:cobblestone_wall")
    host("setblock 0 107 1 minecraft:stone")
    host("setblock 0 106 1 minecraft:dispenser[facing=north]")
    host("command item replace block 0 106 1 container.0 with " + MEAL + " 4")
    host("command gamerule block_drops false")
    for source, action in (("ropetest", "ignore"), ("quark", "break"),
                           ("supplementaries", "support"), ("farmersdelight", "replace")):
        host(f"setblock 0 106 0 {VINE}[age=3]")
        host(f"setblock 0 107 0 {source}:rope")
        expect(observer, 107, source + ":rope")
        host("setblock 0 106 2 minecraft:redstone_block")
        host("wait 12")
        host("setblock 0 106 2 minecraft:air")
        host("wait 6")
        if action == "ignore":
            expect(observer, 107, "ropetest:rope")
            print("PASS the untagged rope stays in place", flush=True)
            continue
        expect(observer, 107, HANGING, "age=0")
        if action == "break":
            aim(host, 107)
            host("mouse left click")
        elif action == "support":
            host("setblock 0 106 0 minecraft:air")
        else:
            host("setblock 0 107 0 minecraft:stone")
        expect(observer, 107, ROPE, "east=true", "west=true", "south=false", "north=false")
        host("setblock 0 107 0 minecraft:air")
        expect(observer, 107, "minecraft:air")
        print("PASS", source, action, "restores connected Farmer's Delight rope", flush=True)


def check_light(host, observer):
    host("fill -5 105 -5 5 109 5 minecraft:air")
    host("fill -13 110 -13 13 110 13 minecraft:stone")
    host("setblock 0 105 0 minecraft:farmland")
    # The lower crop has independent light so its own survival cannot
    # account for the loss of the hanging tomato above it.
    host("setblock 0 106 1 minecraft:light[level=9]")

    def light(level):
        host(f"setblock 0 107 2 minecraft:light[level={level + 2}]")

        def ready():
            data = host("light 0 107 0 0 107 0")
            return int(data["block"], 16) == level and int(data["sky"], 16) < 8

        wait_for(ready)

    light(8)
    host("setblock 0 106 0 " + VINE)
    host("setblock 0 107 0 " + HANGING)
    host("setblock 1 107 0 minecraft:iron_bars")
    host("wait 8")
    expect(observer, 107, HANGING)
    light(7)
    host("setblock -1 107 0 minecraft:iron_bars")
    expect(observer, 107, ROPE, "east=true", "west=true")
    expect(observer, 106, VINE)
    print("PASS side updates keep the hanging crop at 8 and restore rope at 7", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe the dispenser and rope from a loopback guest")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="KitchenRopes-") as scratch:
        args.extra_packages = [rope_fixture(Path(scratch), ns) for ns in ("quark", "supplementaries", "ropetest")]
        with instance(args) as (host, _):
            host("command gamerule random_tick_speed 0")
            host("fill -5 104 -5 5 104 5 minecraft:stone")
            host("fill -5 105 -5 5 112 5 minecraft:air")
            host("command tp @s 0.5 105 -3.5")
            with observe(args, host) as observer:
                check_ropes(host, observer)
                check_light(host, observer)


if __name__ == "__main__":
    main()
