"""Check ripe tomato interactions and world drops with isolated Tachyon clients."""

import argparse
from pathlib import Path

from board_test import equip, observe
from heat_test import count, instance, wait_for


VINE = "farmersdelight:tomatoes"
HANGING = "farmersdelight:tomatoes_on_rope"
ROPE = "farmersdelight:rope"
MEAL = "minecraft:bone_meal"
FRUIT = "farmersdelight:tomato"
ROTTEN = "farmersdelight:rotten_tomato"


def expect(send, y, block, *properties):
    def read():
        return send(f"block 0 {y} 0")

    def matches():
        current = read()
        return current.get("block") == block and all(p in current.get("state", "") for p in properties)

    try:
        wait_for(matches, 8)
    except TimeoutError as exc:
        raise AssertionError((y, block, properties, read())) from exc


def click(host, y):
    # Stay outside pickup range so a direct inventory grant cannot pass as a drop.
    pitch = 7 if y == 106 else -12
    host(f"command tp @s 0.5 105 -2.5 0 {pitch}")
    host(f"look 0 {pitch}")
    host("wait 6")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, y, 0])
    host("mouse right click")


def drops(send, item):
    return sum(e["item"]["count"] for e in send("entities 12 minecraft:item")["entities"]
               if e["item"]["item"] == item)


def check_harvest(host, observer):
    host("command gamemode survival @s")
    host("command clear @s")
    host("setblock 0 105 0 minecraft:farmland[moisture=7]")
    host(f"setblock 0 106 0 {VINE}[age=3]")
    expect(observer, 106, VINE, "age=3")
    click(host, 106)
    expect(observer, 106, VINE, "age=0")
    assert count(host, FRUIT) == 0 and count(host, ROTTEN) == 0, host("inventory")
    wait_for(lambda: drops(observer, FRUIT) in (1, 2))
    assert drops(observer, ROTTEN) <= 1
    print("PASS ripe tomatoes drop at the plant and reset to age 0", flush=True)

    equip(host, MEAL, 2)
    click(host, 106)
    wait_for(lambda: count(host, MEAL) == 1)
    assert any(f"age={age}" in observer("block 0 106 0")["state"] for age in (1, 2))
    print("PASS an unripe plant consumes bone meal and grows", flush=True)

    host("command kill @e[type=minecraft:item]")
    wait_for(lambda: drops(observer, FRUIT) == drops(observer, ROTTEN) == 0)
    host(f"setblock 0 106 0 {VINE}[age=3]")
    click(host, 106)
    expect(observer, 106, VINE, "age=0")
    assert count(host, MEAL) == 1
    wait_for(lambda: drops(observer, FRUIT) in (1, 2))
    print("PASS ripe tomatoes harvest with bone meal without consuming it", flush=True)

    host("command gamerule block_drops false")
    host("command kill @e[type=minecraft:item]")
    wait_for(lambda: drops(observer, FRUIT) == drops(observer, ROTTEN) == 0)
    equip(host, "minecraft:air")
    host(f"setblock 0 107 0 {HANGING}[age=3]")
    host(f"setblock 0 108 0 {ROPE}")
    expect(observer, 107, HANGING, "age=3")
    expect(observer, 108, ROPE)
    click(host, 107)
    expect(observer, 107, HANGING, "age=0")
    host("wait 10")
    expect(observer, 108, ROPE)
    for item in (FRUIT, ROTTEN):
        assert count(host, item) == 0 and drops(observer, item) == 0
    print("PASS ripe hanging tomatoes respect block_drops", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe plants and drops from a loopback guest")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    args = parser.parse_args()
    with instance(args) as (host, _):
        host("command gamerule random_tick_speed 0")
        host("fill -5 104 -5 5 104 5 minecraft:stone")
        host("fill -5 105 -5 5 112 5 minecraft:air")
        with observe(args, host) as observer:
            check_harvest(host, observer)


if __name__ == "__main__":
    main()
