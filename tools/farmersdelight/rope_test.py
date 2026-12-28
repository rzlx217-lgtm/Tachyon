"""Check tomato supports, rope placement, reeling and bell pulls on a scratch server."""

import argparse
import json
from pathlib import Path
import tempfile

from board_test import equip, observe
from heat_test import count, instance, wait_for
from tomato_test import HANGING, MEAL, ROPE, VINE, aim, drops, expect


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


def pull(host, *, sneak=False, upper=False):
    y, pitch = (107, -12) if upper else (106, 0)
    host(f"look 0 {pitch}")
    if sneak:
        host("key shift down")
    try:
        wait_for(lambda: host("state")["player"]["sneaking"] == sneak)
        host("wait 6")
        wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, y, 0])
        host("mouse right click")
        host("wait 7")
    finally:
        if sneak:
            host("key shift up")


def check_extension(host, observer):
    host("command gamemode survival @s")
    wait_for(lambda: not host("status")["creative"])
    host("command clear @s")
    equip(host, ROPE, 8)
    host("fill 0 102 0 0 107 0 " + ROPE)
    host("setblock 0 101 0 minecraft:air")
    host("setblock 1 101 0 minecraft:stone")
    host("setblock -1 101 0 minecraft:iron_bars")
    expect(observer, 102, ROPE)
    pull(host)
    expect(observer, 101, ROPE, "east=false", "west=true", "waterlogged=false")
    wait_for(lambda: count(host, ROPE) == 7)
    assert observer("block 0 106 -1")["block"] == "minecraft:air"
    print("PASS a side click extends the bottom beyond reach with vertical connections", flush=True)

    # A closed well keeps both fluid sources stable. Its floor also supports snow.
    host("fill -1 99 -1 1 100 1 minecraft:stone")
    for block in ("minecraft:stone", "minecraft:lava", "minecraft:snow[layers=2]"):
        host("setblock 0 100 0 " + block)
        expect(observer, 100, block.split("[")[0])
        pull(host)
        expect(observer, 100, block.split("[")[0])
        assert count(host, ROPE) == 7
        assert observer("block 0 106 -1")["block"] == "minecraft:air"
    print("PASS stone, lava and two snow layers block extension without consuming rope", flush=True)

    host("setblock 0 100 0 minecraft:snow[layers=1]")
    expect(observer, 100, "minecraft:snow", "layers=1")
    pull(host)
    expect(observer, 100, ROPE, "waterlogged=false")
    wait_for(lambda: count(host, ROPE) == 6)
    host("setblock 0 100 0 minecraft:water")
    expect(observer, 100, "minecraft:water", "level=0")
    pull(host)
    expect(observer, 100, ROPE, "waterlogged=true")
    wait_for(lambda: count(host, ROPE) == 5)
    print("PASS a single snow layer is replaceable and a water source is retained", flush=True)

    host("setblock 1 106 -1 minecraft:stone")
    pull(host, sneak=True)
    wait_for(lambda: observer("block 0 106 -1")["block"] == ROPE)
    side = observer("block 0 106 -1")["state"]
    assert "south=true" in side and "east=true" in side, side
    expect(observer, 106, ROPE, "north=true")
    wait_for(lambda: count(host, ROPE) == 4)
    assert drops(observer, ROPE) == 0
    print("PASS a sneaking side click joins the rope and a sturdy face", flush=True)


def check_support(host, observer):
    # Changing the support forces both neighbours to run canSurvive. A bare
    # /setblock of the torch may bypass its normal placement check.
    for support in ("minecraft:iron_bars", ROPE, ROPE + "_fence"):
        host("setblock 0 106 0 minecraft:stone")
        host("setblock 0 105 0 minecraft:lantern[hanging=true]")
        host("setblock 0 107 0 minecraft:torch")
        expect(observer, 105, "minecraft:lantern", "hanging=true")
        expect(observer, 107, "minecraft:torch")
        host("setblock 0 106 0 " + support)
        expect(observer, 106, support)
        observer("wait 4")
        expect(observer, 107, "minecraft:air" if support == ROPE else "minecraft:torch")
        expect(observer, 105, "minecraft:lantern", "hanging=true")
        host("setblock 0 106 0 minecraft:air")
        expect(observer, 105, "minecraft:air")
        expect(observer, 107, "minecraft:air")
        print("PASS centre support above, below and after removal", support, flush=True)


def check_joins(host, observer):
    # Check both halves. A full-face template can leave a fence arm behind
    # even though the rope itself correctly reports east=false.
    for block, east, west in (("oak_fence", "false", "false"), ("iron_bars", "true", "true"),
                              ("glass_pane", "true", "true"), ("red_stained_glass_pane", "true", "true"),
                              ("cobblestone_wall", "true", "low"), ("copper_bars", "true", "true"),
                              ("waxed_oxidized_copper_bars", "true", "true")):
        for rope_last in (True, False):
            host("fill 0 105 0 1 105 0 minecraft:air")
            expect(observer, 105, "minecraft:air")
            wait_for(lambda: observer("block 1 105 0")["block"] == "minecraft:air")
            if rope_last:
                host(f"setblock 1 105 0 minecraft:{block}")
            host("setblock 0 105 0 " + ROPE)
            if not rope_last:
                host(f"setblock 1 105 0 minecraft:{block}")
            expect(observer, 105, ROPE, "east=" + east)
            wait_for(lambda: observer("block 1 105 0")["block"] == "minecraft:" + block)
            observer("wait 4")
            state = observer("block 1 105 0")["state"]
            assert "west=" + west in state, (block, rope_last, state)
            host("setblock 0 105 0 minecraft:air")
            expect(observer, 105, "minecraft:air")
            cleared = "none" if west == "low" else "false"
            wait_for(lambda: "west=" + cleared in observer("block 1 105 0")["state"])
        print("PASS both placement orders and disconnection", block, flush=True)


def check_lead(host, observer):
    lead = "minecraft:lead"
    fence = ROPE + "_fence"
    host("command gamemode survival @s")
    host("command tp @s 0.5 105 -2 0 0")
    host("command clear @s")
    host("command summon minecraft:cow 2 105 -0.5 {NoAI:1b,PersistenceRequired:1b}")
    host("setblock 0 105 0 " + fence)
    expect(observer, 105, fence)
    equip(host, lead)
    wait_for(lambda: len(host("entities 5 minecraft:cow")["entities"]) == 1)
    cow, = host("entities 5 minecraft:cow")["entities"]
    host(f"look-at entity {cow['id']}")
    host("wait 6")
    host("mouse right click")
    host("wait 6")
    wait_for(lambda: count(host, lead) == 0)
    assert drops(observer, lead) == 0
    host("look 0 23")
    wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 105, 0])
    host("mouse right click")
    host("wait 8")
    # The guest can see command results in the world without operator rights.
    knot = "@e[type=minecraft:leash_knot,x=0.5,y=105.375,z=0.5,distance=..0.01]"
    host(f"command execute if entity {knot} run setblock 0 109 0 minecraft:gold_block")
    expect(observer, 109, "minecraft:gold_block")
    print("PASS empty hand transfers the cow's lead to a knot on the rope fence", flush=True)
    host("setblock 0 105 0 minecraft:air")
    expect(observer, 105, "minecraft:air")
    wait_for(lambda: drops(observer, lead) == 1)
    host(f"command execute unless entity {knot} run setblock 0 109 0 minecraft:air")
    expect(observer, 109, "minecraft:air")
    assert count(host, lead) == 0 and drops(observer, lead) == 1
    print("PASS removing the rope fence removes the knot and drops a single lead", flush=True)


def check_paths(host, observer):
    # One block wide, two high. No way around or over either barrier.
    host("fill -1 105 -5 -1 106 5 minecraft:stone")
    host("fill 1 105 -5 1 106 5 minecraft:stone")
    host("fill 0 105 5 0 106 5 minecraft:stone")
    host("fill 0 107 -5 0 107 5 minecraft:stone")
    host("command tp @s 0.5 105 -4.5 0 0")
    host("command gamemode survival @s")
    equip(host, "minecraft:wheat")

    def cow_z():
        cows = observer("entities 12 minecraft:cow")["entities"]
        return cows[0]["pos"][2] if cows else None

    host("fill 0 105 0 0 106 0 minecraft:iron_bars")
    expect(observer, 105, "minecraft:iron_bars")
    host("command summon minecraft:cow 0.5 105 3.5 {PersistenceRequired:1b}")
    wait_for(lambda: cow_z() is not None)
    host("wait 80")
    assert cow_z() > 1, cow_z()
    host("fill 0 105 0 0 106 0 " + ROPE)
    for y in (105, 106):
        expect(observer, y, ROPE)
    try:
        wait_for(lambda: (z := cow_z()) is not None and z < -0.5, 10)
    except TimeoutError as exc:
        raise AssertionError(("cow stopped at rope", cow_z())) from exc
    print("PASS cow follows wheat through two rope segments but cannot pass iron bars", flush=True)


def check_shapes(host, player):
    target = "@s" if player is host else "PantryGuest"
    fence = ROPE + "_fence"
    gate = fence + "_gate"
    host("fill 0 105 1 0 106 1 minecraft:stone")
    host(f"command gamemode survival {target}")
    wait_for(lambda: not player("status")["creative"])

    def aim_at(x, pitch, z):
        # Integer coordinates would centre the player at -1.5 instead of -2.
        host(f"command tp {target} {x} 105 -2.0 0 {pitch}")
        wait_for(lambda: all(abs(a-b) < 0.001 for a, b in zip(
            player("status")["player"]["position"], (x, 105, -2))))
        player(f"look 0 {pitch}")
        player("wait 3")
        hit = player("status").get("target") or {}
        assert hit.get("pos") == [0, 105, z], (x, pitch, hit, player("block 0 105 0"))

    for block in (ROPE, fence):
        host(f"setblock 0 105 0 {block}")
        expect(player, 105, block, "east=false")
        aim_at(0.5, 23, 0)
        aim_at(0.42, 23, 1)
        host(f"setblock 1 105 0 {block}")
        expect(player, 105, block, "east=true")
        aim_at(0.9, 23, 0)
        host("setblock 1 105 0 minecraft:air")
        expect(player, 105, block, "east=false")
        aim_at(0.9, 23, 1)
        print("PASS two-pixel post and removable east arm", block, flush=True)

    # At z=0.5 the ray crosses y=105.81 or 105.95, straddling 14/16.
    for opened in ("false", "true"):
        host(f"setblock 0 105 0 {gate}[facing=north,open={opened}]")
        expect(player, 105, gate, "open=" + opened)
        aim_at(0.5, 18, 0)
        aim_at(0.5, 15, 1)
    print("PASS open and closed gates both select up to 14/16", flush=True)

    host("fill 0 105 1 0 106 1 minecraft:air")
    for block, state, top in ((fence, "", 106.5), (gate, "open=false", 106.5),
                              (gate, "open=true", 105), (ROPE, "", 105)):
        suffix = f"[{state}]" if state else ""
        host(f"setblock 0 105 0 {block}{suffix}")
        expect(player, 105, block, state)
        host(f"command tp {target} 0.5 108 0.5 0 0")
        wait_for(lambda: player("status")["player"]["position"][1] > 107)
        player("wait 22")
        state = player("status")["player"]
        assert state["on_ground"] and abs(state["position"][1] - top) < 0.001, (block, state)
        host(f"command tp {target} 0.5 105 -2 0 0")
        player("wait 5")
    print("PASS landing on 24/16 fence and gate, passing through open gate and rope", flush=True)


def check_fences(host, observer):
    fence = ROPE + "_fence"
    gate = fence + "_gate"
    oak = "minecraft:oak_fence"
    wall = "minecraft:cobblestone_wall"

    def build(item):
        host("command tp @s 0.5 105 -2.5 0 30")
        host("look 0 30")
        equip(host, item)
        wait_for(lambda: (host("status").get("target") or {}).get("pos") == [0, 104, 0])
        host("mouse right click")
        host("wait 8")
        expect(observer, 105, item)

    host("setblock -1 105 0 " + gate + "[facing=north]")
    host("setblock 1 105 0 " + oak + "_gate[facing=north]")
    build(fence)
    expect(observer, 105, fence, "west=true", "east=false")
    host("setblock -1 105 0 " + gate + "[facing=east]")
    expect(observer, 105, fence, "west=false")
    host("setblock -1 105 0 " + fence)
    host("setblock 1 105 0 minecraft:stone")
    expect(observer, 105, fence, "west=true", "east=true")
    host("setblock 1 105 0 " + oak + "_gate[facing=north]")
    expect(observer, 105, fence, "west=true", "east=false")
    print("PASS rope fence joins a matching gate, rope fence and stone but skips an oak gate", flush=True)

    host("setblock 0 105 0 " + oak)
    host("setblock -1 105 0 " + gate + "[facing=north]")
    host("setblock 1 105 0 " + oak)
    expect(observer, 105, oak, "west=false", "east=true")
    for other in (fence, "minecraft:nether_brick_fence"):
        host("setblock 1 105 0 " + other)
        expect(observer, 105, oak, "east=false")
        host("setblock 1 105 0 " + oak)
        expect(observer, 105, oak, "east=true")
    print("PASS oak fence refuses rope gates and fences and still joins oak", flush=True)

    host("fill -1 105 0 1 105 0 minecraft:air")
    # With a bare wall, adding the gate changes its east arm and immediately
    # calls updateShape on the gate. Pre-connect it to isolate placement.
    host("command setblock -1 105 0 " + wall + "[east=low,up=true] strict")
    wait_for(lambda: "east=low" in observer("block -1 105 0")["state"])
    build(gate)
    expect(observer, 105, gate, "in_wall=true", "facing=south")
    host("setblock 1 105 0 minecraft:stone")
    expect(observer, 105, gate, "in_wall=false")
    host("setblock 1 105 0 " + wall)
    expect(observer, 105, gate, "in_wall=true")
    host("setblock 0 105 1 minecraft:redstone_block")
    expect(observer, 105, gate, "in_wall=true", "powered=true", "open=true")
    host("setblock -1 105 0 minecraft:air")
    expect(observer, 105, gate, "in_wall=false", "open=true")
    host("setblock 0 105 1 minecraft:air")
    expect(observer, 105, gate, "powered=false", "open=false")
    print("PASS one wall on placement, both walls on side updates, redstone opens and closes", flush=True)


def check_reeling(host, observer):
    host("command clear @s")
    host("fill 0 105 0 0 107 0 " + ROPE)
    expect(observer, 105, ROPE)
    pull(host, sneak=True)
    expect(observer, 105, "minecraft:air")
    expect(observer, 106, ROPE)
    assert count(host, ROPE) == drops(observer, ROPE) == 0
    print("PASS creative reels only the bottom segment without a drop", flush=True)

    host("command gamemode adventure @s")
    wait_for(lambda: not host("status")["creative"])
    pull(host, sneak=True)
    expect(observer, 106, ROPE)
    assert count(host, ROPE) == 0
    host("command gamemode survival @s")
    host("command item replace entity @s weapon.offhand with minecraft:stick")
    wait_for(lambda: count(host, "minecraft:stick") == 1)
    pull(host, sneak=True)
    expect(observer, 106, ROPE)
    assert count(host, ROPE) == 0
    print("PASS adventure and occupied offhand prevent reeling", flush=True)

    equip(host, "minecraft:air")
    host("setblock 0 104 0 " + ROPE)
    pull(host, sneak=True)
    expect(observer, 104, ROPE)
    expect(observer, 106, "minecraft:air")
    expect(observer, 107, ROPE)
    wait_for(lambda: count(host, ROPE) == 1)
    assert drops(observer, ROPE) == 0
    print("PASS survival returns one rope, stops at a gap and drops nothing", flush=True)

    equip(host, "minecraft:air")
    host("fill -1 104 -1 1 105 1 minecraft:stone")
    host(f"setblock 0 105 0 {ROPE}[waterlogged=true]")
    host("setblock 0 106 0 " + ROPE)
    expect(observer, 105, ROPE, "waterlogged=true")
    pull(host, sneak=True)
    expect(observer, 105, "minecraft:water", "level=0")
    expect(observer, 106, ROPE)
    wait_for(lambda: count(host, ROPE) == 1)
    assert drops(observer, ROPE) == 0
    print("PASS reeling a submerged segment leaves its water source", flush=True)


def check_config(host, observer):
    from soil_test import check_boost

    check_bell(host, observer, reeling_disabled=True)
    host("fill 0 105 0 0 132 0 minecraft:air")
    host("setblock 0 105 0 minecraft:farmland[moisture=7]")
    host(f"setblock 0 106 0 {VINE}[age=3]")
    host("setblock 0 106 1 minecraft:dispenser[facing=north]")
    host("command item replace block 0 106 1 container.0 with " + MEAL + " 3")
    equip(host, "minecraft:air")
    for block, action in (("quark:rope", "ignore"), (ROPE, "break"), (ROPE, "replace")):
        host("setblock 0 107 0 " + block)
        expect(observer, 107, block)
        host("setblock 0 106 2 minecraft:redstone_block")
        host("wait 12")
        host("setblock 0 106 2 minecraft:air")
        host("wait 6")
        if action == "ignore":
            expect(observer, 107, block)
            print("PASS tagged companion rope cannot be climbed when disabled", flush=True)
            continue
        expect(observer, 107, HANGING, "age=0")
        if action == "break":
            aim(host, 107)
            host("mouse left click")
            expect(observer, 107, "supplementaries:rope")
            print("PASS player removal uses the configured replacement even without permanence", flush=True)
        else:
            host("setblock 0 107 0 minecraft:stone")
            expect(observer, 107, "minecraft:stone")
            print("PASS replacing a vine with a command respects disabled permanence", flush=True)
    host("command tp @s 0.5 105 -5.5")
    check_boost(host, observer, disabled=True)


def check_bell(host, observer, *, reeling_disabled=False):
    host("command gamemode creative @s")
    equip(host, "minecraft:air")
    host("setblock 0 132 0 minecraft:stone")
    # /fill writes the default rope state. Adding the bell last updates its tie.
    host("fill 0 106 0 0 130 0 " + ROPE)
    host("setblock 0 131 0 minecraft:bell[attachment=ceiling,facing=north]")
    expect(observer, 131, "minecraft:bell", "attachment=ceiling")
    expect(observer, 130, ROPE, "tied_to_bell=true")
    # The sensor is far from the player and outside redstone range of the bell.
    host("setblock 4 130 0 minecraft:stone")
    host("setblock 4 131 0 minecraft:sculk_sensor")

    def phase(value):
        return "sculk_sensor_phase=" + value in observer("block 4 131 0")["state"]

    host("wait 45")
    assert phase("inactive")
    if reeling_disabled:
        pull(host, upper=True, sneak=True)
        wait_for(lambda: phase("active"), 3)
        expect(observer, 106, ROPE)
        print("PASS sneak use rings at 24 without reeling when disabled", flush=True)
        return
    pull(host)
    assert phase("inactive"), "bell rang at 25"
    for gap in ("minecraft:air", "quark:rope"):
        host("setblock 0 116 0 " + gap)
        expect(observer, 116, gap)
        pull(host, upper=True)
        assert phase("inactive"), ("bell rang across", gap)
    host("setblock 0 116 0 " + ROPE)
    expect(observer, 116, ROPE)
    pull(host, upper=True)
    wait_for(lambda: phase("active"), 3)
    wait_for(lambda: phase("inactive"))
    equip(host, "minecraft:stick")
    pull(host, upper=True)
    wait_for(lambda: phase("active"), 3)
    print("PASS bell rings at 24 with an empty hand or stick, never at 25 or across a gap", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Observe the dispenser and rope from a loopback guest")
    parser.add_argument("--headless", action="store_true", help="Run without a renderer")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--config", action="store_true", help="Override rope and rich soil settings on the host")
    mode.add_argument("--support", action="store_true", help="Check a torch above and hanging lantern below a rope")
    mode.add_argument("--joins", action="store_true", help="Check rope connections in both directions")
    mode.add_argument("--paths", action="store_true", help="Lure a cow through rope in a narrow corridor")
    mode.add_argument("--lead", action="store_true", help="Tie a cow to a rope fence and remove it")
    mode.add_argument("--shapes", action="store_true", help="Check rope picking and player collisions")
    mode.add_argument("--fences", action="store_true", help="Check fence and gate connections and redstone")
    mode.add_argument("--extend", action="store_true", help="Check downward and sideways placement")
    mode.add_argument("--pull", action="store_true", help="Check reeling and ringing a ceiling bell")
    args = parser.parse_args()
    if args.config:
        args.fd_common_toml = """[settings]
enableRopeReeling = false
[farming]
enableTomatoVineClimbingTaggedRopes = false
defaultTomatoVineRope = "supplementaries:rope"
richSoilBoostChance = 0.0
[debug]
enableTomatoRopePermanence = false
"""
    with tempfile.TemporaryDirectory(prefix="KitchenRopes-") as scratch:
        args.extra_packages = [rope_fixture(Path(scratch), ns) for ns in ("quark", "supplementaries", "ropetest")]
        with instance(args) as (host, _):
            host("command gamerule random_tick_speed 0")
            host("fill -5 104 -5 5 104 5 minecraft:stone")
            host("fill -5 105 -5 5 112 5 minecraft:air")
            host("command tp @s 0.5 105 -3.5")
            with observe(args, host) as observer:
                if args.config:
                    check_config(host, observer)
                    return
                if args.support:
                    check_support(host, observer)
                    return
                if args.joins:
                    check_joins(host, observer)
                    return
                if args.paths:
                    check_paths(host, observer)
                    return
                if args.lead:
                    check_lead(host, observer)
                    return
                if args.shapes:
                    check_shapes(host, observer)
                    return
                if args.fences:
                    check_fences(host, observer)
                    return
                if args.extend:
                    check_extension(host, observer)
                    return
                if args.pull:
                    check_reeling(host, observer)
                    check_bell(host, observer)
                    return
                check_ropes(host, observer)
                check_light(host, observer)


if __name__ == "__main__":
    main()
