"""Check safety nets and bales in a temporary world, optionally over loopback LAN."""

import argparse
from pathlib import Path

from board_test import equip, expect, observe
from heat_test import instance, wait_for

NET = "farmersdelight:safety_net"
TOP = 105 + 9 / 16


def cells(send):
    send("fill -2 104 -4 7 104 2 minecraft:stone")
    send("fill -2 105 -4 7 120 2 minecraft:air")
    for x in (0, 4):
        send(f"setblock {x} 105 0 {NET}")
        for wall in (x - 1, x + 1):
            send(f"fill {wall} 105 -1 {wall} 120 1 minecraft:glass")
        for z in (-1, 1):
            send(f"fill {x} 105 {z} {x} 120 {z} minecraft:glass")
    send("command tp @s 2.5 105 -2.5")
    send("command gamerule minecraft:natural_health_regeneration false")


def check_player(host, player, target):
    host(f"command gamemode survival {target}")
    wait_for(lambda: not player("status")["creative"])
    host(f"command tp {target} 0.5 115 0.5 0 90")
    falling = False
    for _ in range(32):
        player("wait 1")
        state = player("status")["player"]
        y = state["position"][1]
        speed = state["velocity"][1]
        falling |= y > TOP + 2 and speed < -0.2
        if falling and speed > 0.2 and TOP <= y < TOP + 3:
            break
    else:
        raise AssertionError(("player did not rebound", state))
    player("wait 30")
    assert player("status")["player"]["health"] == 20, state
    print("PASS player rebounds unharmed", state, flush=True)

    player("key shift down")
    try:
        wait_for(lambda: player("state")["player"]["sneaking"])
        host(f"command tp {target} 0.5 115 0.5 0 90")
        wait_for(lambda: player("status")["player"]["position"][1] > TOP + 5)
        player("wait 30")
        state = player("status")["player"]
        assert state["on_ground"] and abs(state["position"][1] - TOP) < 0.001, state
        assert 0 < state["health"] < 20 and state["velocity"][1] <= 0, state
        print("PASS sneaking player takes fall damage on the net", state, flush=True)
    finally:
        player("key shift up")


def check_bales(host, player, target):
    host(f"command gamemode survival {target}")
    wait_for(lambda: not player("status")["creative"])
    damage = {}
    for bale in ("minecraft:hay_block", "farmersdelight:straw_bale", "farmersdelight:rice_bale"):
        host(f"setblock 2 105 0 {bale}")
        wait_for(lambda: player("block 2 105 0")["block"] == bale)
        if bale == "farmersdelight:rice_bale":
            props = player("block 2 105 0")["state"]
            assert "facing=up" in props and "axis=" not in props, props
        # Start each drop at rest, outside the previous damage cooldown.
        player("wait 22")
        before = player("status")["player"]["health"]
        host(f"command tp {target} 2.5 118 0.5 0 90")
        wait_for(lambda: player("status")["player"]["position"][1] > 112)
        player("wait 32")
        state = player("status")["player"]
        assert state["on_ground"] and state["position"][1] == 106, state
        damage[bale] = before - state["health"]
        assert 0 < damage[bale] <= 2, damage
    assert len(set(damage.values())) == 1, damage
    host(f"command item replace entity {target} weapon.mainhand with farmersdelight:rice_bale")
    wait_for(
        lambda: (player("inventory").get("held") or {}).get("item") == "farmersdelight:rice_bale"
    )
    held = player("inventory").get("held") or {}
    assert "cooking_fuel" not in held.get("components", ""), held
    print("PASS equal landing damage and non-fuel item", damage, flush=True)


def check_signal(host, observer):
    host("command tp @s 2.5 105 -1.5 0 39")
    host("look 0 39")
    host("hotbar 1")
    straw = "farmersdelight:straw_bale[axis=x]"
    rice = "farmersdelight:rice_bale[facing=west]"
    for fire, base, other in (("minecraft:campfire", straw, rice), ("minecraft:soul_campfire", rice, straw)):
        host("setblock 2 105 0 minecraft:air")
        host(f"setblock 2 104 0 {base}")
        equip(host, fire)
        wait_for(lambda: (host("status").get("target") or {}).get("pos") == [2, 104, 0])
        host("mouse right click")
        expect(observer, 2, fire, "signal_fire=true", "lit=true")
        equip(host, "minecraft:iron_shovel")
        host("mouse right click")
        expect(observer, 2, fire, "signal_fire=true", "lit=false")
        # Each support change has to toggle the existing campfire in place.
        for support, signal in (("minecraft:stone", "false"), (other, "true"),
                                ("minecraft:stone", "false"), ("minecraft:hay_block", "true")):
            host(f"setblock 2 104 0 {support}")
            expect(observer, 2, fire, f"signal_fire={signal}", "lit=false")
        print("PASS signal fire at placement and on support changes", fire, flush=True)


def leave_cell(host, player, target):
    host(f"command gamemode creative {target}")
    host(f"command tp {target} 3.5 105 -2.5")
    wait_for(lambda: player("status")["player"]["position"][2] < -2)


def check_mob_and_item(host, observer):
    host("command summon minecraft:cow 0.5 115 0.5 {PersistenceRequired:1b}")
    host('command summon minecraft:item 4.5 115 0.5 {Item:{id:"minecraft:amethyst_shard",count:1}}')
    traces = {}
    for _ in range(52):
        observer("wait 1")
        for e in observer("entities 20")["entities"]:
            x, y, z = e["pos"]
            if not 0 <= z < 1:
                continue
            if e["type"] == "minecraft:cow" and 0 <= x < 1:
                assert e["health"] == 10, e
            elif e["type"] == "minecraft:item" and 4 <= x < 5 and e["item"]["item"] == "minecraft:amethyst_shard":
                pass
            else:
                continue
            traces.setdefault((e["type"], e["id"]), []).append(y)
    # The initial fall starts well above either peak. Require an actual rise
    # after the low point in the same entity's network-interpolated track.
    for kind in ("minecraft:cow", "minecraft:item"):
        heights, = [ys for (name, _), ys in traces.items() if name == kind]
        low = next((i for i, y in enumerate(heights) if y < TOP + 1.5), None)
        assert low and max(heights[:low]) > TOP + 5, (kind, heights)
        assert max(heights[low:]) > TOP + 2.0, (kind, heights)
        print("PASS rebound", kind, min(heights), max(heights[low:]), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Drop a loopback guest and read entities from that client")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--signal", action="store_true", help="Place campfires and change their supports")
    mode.add_argument("--bales", action="store_true", help="Compare rice and straw bales to vanilla hay")
    args = parser.parse_args()
    with instance(args) as (host, _):
        cells(host)
        with observe(args, host) as player:
            wait_for(lambda: all(player(f"block {x} 105 0")["block"] == NET for x in (0, 4)))
            target = "PantryGuest" if args.lan else "@s"
            if args.signal:
                check_signal(host, player)
            elif args.bales:
                check_bales(host, player, target)
            else:
                check_player(host, player, target)
                leave_cell(host, player, target)
                check_mob_and_item(host, player)


if __name__ == "__main__":
    main()
