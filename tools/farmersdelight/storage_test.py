"""Check which Farmer's Delight storage blocks burn in a real furnace."""

import argparse
from pathlib import Path

from board_test import observe
from heat_test import instance, wait_for


# The six produce crates and rice bag are absent from the JAR's fuel map.
# Its two explicit removals take precedence over the wooden cabinet tag.
NON_FUELS = (
    "beetroot_crate", "cabbage_crate", "carrot_crate", "onion_crate", "potato_crate",
    "tomato_crate", "rice_bag", "rice_bale", "crimson_cabinet", "warped_cabinet",
)
FUELS = (
    "acacia_cabinet", "bamboo_cabinet", "birch_cabinet", "cherry_cabinet", "dark_oak_cabinet",
    "jungle_cabinet", "mangrove_cabinet", "oak_cabinet", "spruce_cabinet", "bamboo_basket", "wooden_basket",
)


def check_storage(host, observer):
    host("fill -5 104 -5 5 104 5 minecraft:stone")
    host("fill -5 105 -5 5 111 5 minecraft:air")
    host("command tp @s 0.5 105 -2.5 0 20")
    for z, names, burns in ((0, NON_FUELS, False), (2, FUELS, True)):
        for x, name in enumerate(names, -5):
            host(f"setblock {x} 105 {z} minecraft:furnace")
            host(f"command item replace block {x} 105 {z} container.0 with minecraft:iron_ore")
            host(f"command item replace block {x} 105 {z} container.1 with farmersdelight:{name}")
        host("wait 10")
        for x, name in enumerate(names, -5):
            # Each item gets a separate marker. A failed /item command must
            # never make an unlit furnace look like a correctly rejected fuel.
            slot = "container.2 minecraft:iron_ingot" if burns else f"container.1 farmersdelight:{name}"
            def finished():
                host(f"command execute if items block {x} 105 {z} {slot} "
                     f"run setblock {x} 106 {z} minecraft:gold_block")
                return observer(f"block {x} 106 {z}")["block"] == "minecraft:gold_block"

            try:
                wait_for(finished, 25 if burns else 5)
            except TimeoutError as exc:
                raise AssertionError((name, slot, observer(f"block {x} 105 {z}"))) from exc
            if not burns:
                state = observer(f"block {x} 105 {z}")["state"]
                assert "lit=false" in state, (name, state)
        print("PASS", len(names), "iron ingots" if burns else "unused items in unlit furnaces", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Read furnaces and results on a second client")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        with observe(args, host) as observer:
            check_storage(host, observer)


if __name__ == "__main__":
    main()
