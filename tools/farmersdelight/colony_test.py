"""Check MushroomColonyItem, MushroomColonyBlock and rich soil in a scratch world."""

import argparse
from pathlib import Path

from board_test import equip, observe
from heat_test import count, instance, wait_for
from tomato_test import MEAL, click, drops, expect


RICH = "farmersdelight:rich_soil"
BROWN = "farmersdelight:brown_mushroom_colony"
RED = "farmersdelight:red_mushroom_colony"
KNIFE = "farmersdelight:iron_knife"
SHEARS = "minecraft:shears"


def place(host, observer, colony, floor, accepted):
    host("setblock 0 106 0 minecraft:air")
    host("setblock 0 105 0 " + floor)
    expect(observer, 105, floor)
    equip(host, colony, 2)
    host("command tp @s 0.5 105 -2.5 0 12")
    host("look 0 12")
    host("wait 8")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])
    host("mouse right click")
    host("wait 8")
    if accepted:
        expect(observer, 106, colony, "age=3")
    else:
        expect(observer, 106, "minecraft:air")
    assert count(host, colony) == (1 if accepted else 2), host("inventory")


def check_harvest(host, observer):
    for colony, floor, mushroom in ((BROWN, "minecraft:mycelium", "minecraft:brown_mushroom"),
                                    (RED, RICH, "minecraft:red_mushroom")):
        host("command clear @s")
        host("command kill @e[type=minecraft:item]")
        place(host, observer, colony, floor, True)
        equip(host, SHEARS)
        click(host, 106)
        expect(observer, 106, colony, "age=2")
        wait_for(lambda: drops(observer, mushroom) == 1)
        wait_for(lambda: host("inventory")["held"]["damage"] == 1)
        equip(host, KNIFE)
        click(host, 106)
        expect(observer, 106, colony, "age=0")
        wait_for(lambda: drops(observer, mushroom) == 3)
        wait_for(lambda: host("inventory")["held"]["damage"] == 1)
        click(host, 106)
        host("wait 8")
        expect(observer, 106, colony, "age=0")
        assert drops(observer, mushroom) == 3 and count(host, mushroom) == 0
        assert host("inventory")["held"]["damage"] == 1
        print("PASS", colony, "places mature, shears one and cuts the remaining two only once", flush=True)

    equip(host, MEAL, 4)
    click(host, 106)
    wait_for(lambda: count(host, MEAL) == 3)
    wait_for(lambda: observer("block 0 106 0")["state"] in (RED+"[age=1]", RED+"[age=2]"))
    host(f"setblock 0 106 0 {RED}[age=2]")
    click(host, 106)
    expect(observer, 106, RED, "age=3")
    wait_for(lambda: count(host, MEAL) == 2)
    click(host, 106)
    host("wait 8")
    expect(observer, 106, RED, "age=3")
    assert count(host, MEAL) == 2
    print("PASS bone meal adds one or two ages, caps at three and skips ripe colonies", flush=True)


def check_dispenser(host, observer):
    host("setblock 0 105 0 minecraft:mycelium")
    host(f"setblock 0 106 0 {BROWN}[age=2]")
    host("setblock 0 106 1 minecraft:dispenser[facing=north]")
    host("command item replace block 0 106 1 container.0 with minecraft:bone_meal 2")
    for _ in range(2):
        host("setblock 0 106 2 minecraft:redstone_block")
        host("wait 12")
        host("setblock 0 106 2 minecraft:air")
        host("wait 6")
        expect(observer, 106, BROWN, "age=3")
    host("command execute if items block 0 106 1 container.0 minecraft:bone_meal[count~1] "
         "run setblock 4 105 4 minecraft:gold_block")
    wait_for(lambda: observer("block 4 105 4")["block"] == "minecraft:gold_block")
    host("setblock 0 106 1 minecraft:air")
    print("PASS dispenser grows a colony and keeps the second meal", flush=True)


def check_support(host, observer):
    host("command clear @s")
    host("setblock 0 105 0 minecraft:stone")
    expect(observer, 106, "minecraft:air")
    place(host, observer, RED, "minecraft:stone", False)
    host("fill -9 110 -9 9 110 9 minecraft:stone")

    def light(level):
        host(f"setblock 0 106 2 minecraft:light[level={level+2}]")

        def ready():
            reading = host("light 0 106 0 0 106 0")
            return int(reading["block"], 16) == level and int(reading["sky"], 16) < 12

        wait_for(ready)

    light(12)
    place(host, observer, RED, "minecraft:stone", True)
    light(13)
    expect(observer, 106, RED, "age=3")
    host("setblock 1 106 0 minecraft:stone")
    expect(observer, 106, "minecraft:air")
    host("setblock 0 106 2 minecraft:air")
    host("fill -9 110 -9 9 110 9 minecraft:air")
    print("PASS stone supports colonies at light 12 and loses them after a side update at 13", flush=True)


def check_growth(host, observer):
    # Random ticks on the soil convert mushrooms before the colony's own growth rolls.
    host("fill -4 105 0 4 107 4 minecraft:air")
    host("fill -4 105 0 4 105 0 " + RICH)
    host("fill -4 105 3 4 105 3 minecraft:mycelium")
    host("setblock -2 106 0 minecraft:brown_mushroom")
    host("setblock 2 106 0 minecraft:red_mushroom")
    host(f"fill -4 106 3 4 106 3 {BROWN}[age=0]")
    host("wait 8")
    for x, color in ((-2, "brown"), (2, "red")):
        assert observer(f"block {x} 106 0")["block"] == f"minecraft:{color}_mushroom"
    host("command gamerule random_tick_speed 1024")
    try:
        host("wait 200")
    finally:
        host("command gamerule random_tick_speed 0")
    host("wait 8")
    for x, colony in ((-2, BROWN), (2, RED)):
        state = observer(f"block {x} 106 0")["state"]
        assert state in [f"{colony}[age={n}]" for n in (1, 2, 3)], state
    for x in range(-4, 5):
        assert observer(f"block {x} 106 3")["state"] == BROWN + "[age=0]"
    print("PASS rich soil converts and grows both colors while mycelium only supports colonies", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe blocks and drops from a loopback guest")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("command gamemode survival @s")
        host("fill -6 104 -6 6 104 6 minecraft:stone")
        host("fill -6 105 -6 6 112 6 minecraft:air")
        with observe(args, host) as observer:
            check_harvest(host, observer)
            check_dispenser(host, observer)
            check_support(host, observer)
            check_growth(host, observer)


if __name__ == "__main__":
    main()
