"""Tachyon in a world, driven through its control socket, with pictures.

    python scene.py GAME HOME OUT

Starts GAME (Tachyon.exe, which runs the game with TACHYON_GAME set) in a
new creative world in HOME, waits for the world, then takes pictures into
OUT: the world with the HUD (the built-in Minimap and Coordinates HUD),
Options > Mods (the built-in mods' rows), and writes every reply to
OUT/scene.json. Exits nonzero when a step fails, so the job shows it.
"""

import json
import math
import os
import re
import socket
import subprocess
import sys
import time


class Control:
    def __init__(self, endpoint, deadline):
        while not os.path.exists(endpoint):
            if time.time() > deadline:
                raise SystemExit("no control endpoint: the game never listened")
            time.sleep(1)
        time.sleep(0.5)
        with open(endpoint, encoding="utf-8") as f:
            info = json.load(f)
        self.sock = socket.create_connection(("127.0.0.1", info["port"]), timeout=180)
        self.file = self.sock.makefile("r", encoding="utf-8")
        self.log = []
        self.send(f"auth {info['token']}")

    def ask(self, line):
        self.sock.sendall((line + "\n").encode())
        return json.loads(self.file.readline() or "{}")

    def close_screens(self):
        """Closes what a click before this one opened (Create's speed panel, a
        hopper, the quest book), as a player does before the next one."""
        for _ in range(3):
            screen = self.ask("status").get("screen")
            if screen in (None, "playing"):
                return
            print("closing the screen", screen, flush=True)
            self.ask("key escape tap")
            time.sleep(0.5)

    def send(self, line):
        # Only the world takes a look or a press. A button let go is part of the press before it.
        if line.startswith("look ") or (line.startswith("mouse ") and not line.endswith(" up")):
            self.close_screens()
        reply = self.ask(line)
        self.log.append({"command": line if not line.startswith("auth") else "auth", "reply": reply})
        print(line.split()[0], json.dumps(reply)[:400], flush=True)
        return reply


# Kinetica on a stone floor south of the player (yaw 0 looks south), by
# offsets from the block the player stands in: a motor driving a shaft and
# cogwheels (small ones reverse, the large one turns at half speed), another
# driving a gearbox that sends the drive three ways, the other blocks, and
# its items in the hotbar.
SHOWCASE = [
    ("fill", (-8, -1, -2), (8, -1, 20), "minecraft:smooth_stone"),
    ("fill", (-8, 0, -2), (8, 30, 20), "minecraft:air"),
    ("setblock", (0, 0, 7), "kinetica:creative_motor[facing=south]"),
    ("setblock", (0, 0, 6), "kinetica:shaft[axis=z]"),
    ("setblock", (0, 0, 5), "kinetica:cogwheel[axis=z]"),
    ("setblock", (1, 0, 5), "kinetica:cogwheel[axis=z]"),
    ("setblock", (-1, 1, 5), "kinetica:large_cogwheel[axis=z]"),
    ("setblock", (4, 0, 7), "kinetica:creative_motor[facing=south]"),
    ("setblock", (4, 0, 6), "kinetica:gearbox[axis=y]"),
    ("setblock", (4, 0, 5), "kinetica:shaft[axis=z]"),
    ("fill", (5, 0, 6), (6, 0, 6), "kinetica:shaft[axis=x]"),
    ("setblock", (3, 0, 6), "kinetica:shaft[axis=x]"),
    ("setblock", (-4, 0, 6), "kinetica:ferrostone_casing"),
    ("fill", (-4, 1, 6), (-4, 3, 6), "kinetica:shaft[axis=y]"),
    # A line along x: a motor, a gearshift over a redstone block (the shaft
    # after it turns the other way), an unpowered clutch (passing it on).
    ("setblock", (-6, 0, 9), "kinetica:creative_motor[facing=west]"),
    ("setblock", (-5, 0, 9), "kinetica:shaft[axis=x]"),
    ("setblock", (-4, -1, 9), "minecraft:redstone_block"),
    ("setblock", (-4, 0, 9), "kinetica:gearshift[axis=x]"),
    ("setblock", (-3, 0, 9), "kinetica:shaft[axis=x]"),
    ("setblock", (-2, 0, 9), "kinetica:clutch[axis=x]"),
    ("setblock", (-1, 0, 9), "kinetica:shaft[axis=x]"),
    # A hand crank on a shaft.
    ("setblock", (2, 0, 9), "kinetica:shaft[axis=y]"),
    ("setblock", (2, 1, 9), "kinetica:hand_crank[facing=up]"),
    # A water wheel along x: water from a source runs over its top in a
    # glass channel, then falls past its south side into a hole.
    ("setblock", (6, 1, 10), "kinetica:water_wheel[axis=x]"),
    ("setblock", (6, 1, 9), "minecraft:stone"),
    ("fill", (5, 2, 8), (7, 2, 11), "minecraft:glass"),
    ("fill", (6, 2, 9), (6, 2, 11), "minecraft:air"),
    ("setblock", (6, -2, 11), "minecraft:glass"),
    ("setblock", (6, -1, 11), "minecraft:air"),
    ("setblock", (6, 2, 9), "minecraft:water"),
    # Tin: its ores and blocks in a row.
    ("setblock", (-8, 0, 12), "kinetica:tin_ore"),
    ("setblock", (-7, 0, 12), "kinetica:deepslate_tin_ore"),
    ("setblock", (-6, 0, 12), "kinetica:tin_block"),
    ("setblock", (-5, 0, 12), "kinetica:raw_tin_block"),
    # A windmill in the open, along z, on a shaft behind it.
    ("setblock", (-6, 2, 2), "kinetica:windmill[axis=z]"),
    ("setblock", (-6, 2, 1), "kinetica:shaft[axis=z]"),
    # A millstone on a gearbox a motor drives.
    ("setblock", (2, 0, 12), "kinetica:creative_motor[facing=west]"),
    ("setblock", (3, 0, 12), "kinetica:gearbox[axis=z]"),
    ("setblock", (3, 1, 12), "kinetica:millstone[facing=north]"),
    # A press over a depot, a motor beside it; a hopper beside the depot
    # fills it, one under it empties it.
    ("setblock", (-2, 0, 13), "kinetica:depot[facing=north]"),
    ("setblock", (-2, 1, 13), "kinetica:mechanical_press[axis=x]"),
    ("setblock", (-3, 1, 13), "kinetica:creative_motor[facing=west]"),
    ("setblock", (-1, 0, 13), "minecraft:hopper[facing=west]"),
    ("setblock", (-2, -1, 13), "minecraft:hopper[facing=down]"),
    # A depot alone.
    ("setblock", (-4, 0, 11), "kinetica:depot[facing=north]"),
    # A mixer two blocks over a basin (Create's way), turned from above
    # through a gearbox a motor drives.
    ("setblock", (5, 0, 14), "kinetica:basin"),
    ("setblock", (5, 2, 14), "kinetica:mechanical_mixer"),
    ("setblock", (5, 3, 14), "kinetica:gearbox[axis=x]"),
    ("setblock", (5, 3, 13), "kinetica:creative_motor[facing=north]"),
    # A fan blowing east (a motor drives it from the west) through water,
    # walled in glass, to a stone wall: it washes what it blows there.
    ("setblock", (-6, 0, -1), "kinetica:creative_motor[facing=west]"),
    ("setblock", (-5, 0, -1), "kinetica:encased_fan[axis=x]"),
    ("fill", (-4, 0, -2), (-2, 0, -2), "minecraft:glass"),
    ("fill", (-4, 0, 0), (-2, 0, 0), "minecraft:glass"),
    ("setblock", (-1, 0, -1), "minecraft:stone"),
    ("setblock", (-4, 0, -1), "minecraft:water"),
    # A belt along x by the player (the ruins take the far end), a motor
    # turning it from the north, carrying west: a funnel on a chest at its
    # east end takes the chest's iron out onto it (once used, below), one on
    # a chest at its west end puts it in.
    ("setblock", (8, 0, 2), "minecraft:chest[facing=west]"),
    ("setblock", (7, 0, 2), "kinetica:funnel[facing=west]"),
    ("fill", (3, 0, 2), (6, 0, 2), "kinetica:belt[facing=east]"),
    ("setblock", (4, 0, 1), "kinetica:creative_motor[facing=north]"),
    ("setblock", (2, 0, 2), "kinetica:funnel[facing=east]"),
    ("setblock", (1, 0, 2), "minecraft:chest[facing=east]"),
]
# Given to the player: with the goggles on and the motor at 128 RPM, enough
# for Chronicles' machine quests (the counts some ask to hold).
ITEMS = ["shaft 8", "cogwheel 2", "large_cogwheel", "gearbox", "hand_crank", "clutch", "gearshift",
         "water_wheel", "windmill", "creative_motor", "ferrostone_alloy 4", "raw_tin", "tin_ingot",
         "bronze_ingot", "millstone", "wheat_flour", "depot", "mechanical_press", "crushed_iron 4",
         "basin", "mechanical_mixer", "encased_fan", "propeller", "belt 8", "funnel 2"]


def look_at(control, eye, target):
    """Turns the player to look at a block's centre."""
    v = [t + 0.5 - e for t, e in zip(target, eye)]
    yaw = math.degrees(math.atan2(-v[0], v[2]))
    pitch = -math.degrees(math.atan2(v[1], math.hypot(v[0], v[2])))
    control.send(f"look {yaw:.1f} {pitch:.1f}")


def stand_at(control, x, y, z, seconds=8):
    """The player sent to the middle of the block at x, y, z, and where their eyes are once they
    are there. Running water or a fall can move them on: then from where they ended up."""
    control.send(f"chat /tp @s {x + 0.5} {y} {z + 0.5}")
    want = [x + 0.5, y, z + 0.5]
    here = want
    deadline = time.time() + seconds
    while time.time() < deadline:
        time.sleep(0.5)
        here = (control.send("status").get("player") or {}).get("position") or want
        if all(abs(a - b) < 0.1 for a, b in zip(here, want)):
            break
    else:
        print("the player is not where they were sent:", here, "for", want)
    return [here[0], here[1] + 1.62, here[2]]


def kinetica(control, out):
    """Kinetica's blocks placed by commands, in pictures: two a second apart
    (the parts turn between them), and one looking at a cogwheel (its speed
    in the corner). Whether every command ran (an unknown block is a
    command error in chat)."""
    player = control.send("status").get("player") or {}
    px, py, pz = player.get("position", [0.5, 64.0, 0.5])
    base = [math.floor(px), math.floor(py), math.floor(pz)]
    at = lambda o: " ".join(str(b + d) for b, d in zip(base, o))
    good = True
    commands = [f"{c[0]} {at(c[1])} {at(c[2])} {c[3]}" if c[0] == "fill" else f"{c[0]} {at(c[1])} {c[2]}"
                for c in SHOWCASE]
    gives = [f"give @s kinetica:{item}" for item in ITEMS]
    # Goggles on: a part's speed shows when looked at.
    wear = ["item replace entity @s armor.head with kinetica:engineers_goggles",
            # What the clearing dropped (cocoa, saplings) out of the pictures.
            "kill @e[type=item]"]
    for command in commands + gives + wear:
        if "error" in control.send("chat /" + command):
            good = False
    time.sleep(2)
    chat = " ".join(str(line) for line in control.send("chat-log 30").get("chat", []))
    for word in ["Unknown", "Incorrect", "Invalid", "Could not", "Failed"]:
        if word in chat:
            print("chat says", word, ":", chat)
            good = False
    control.send("look 0 25")
    time.sleep(6)
    for name in ["kinetica", "kinetica-later"]:
        if not control.send("screenshot " + os.path.join(out, f"{name}.png")).get("ok"):
            good = False
        time.sleep(1)
    eye = [px, py + 1.62, pz]
    look_at(control, eye, [base[0], base[1], base[2] + 5])
    time.sleep(2)
    control.send("screenshot " + os.path.join(out, "kinetica-goggles.png"))
    control.send("look 35 30")
    time.sleep(2)
    control.send("screenshot " + os.path.join(out, "kinetica-side.png"))

    def visit(stand, target):
        """The player stood on the block at `stand`, looking at `target`'s
        middle (both offsets): within reach, to use it or read its speed."""
        x, y, z = [b + d for b, d in zip(base, stand)]
        look_at(control, stand_at(control, x, y, z), [b + d for b, d in zip(base, target)])
        time.sleep(1)

    # Two right clicks on the first motor, from behind it: 32 RPM, then 64,
    # then 128.
    visit((0, 0, 9), (0, 0, 7))
    for _ in range(2):
        control.send("mouse right click")
        time.sleep(0.5)
    time.sleep(1)
    control.send("screenshot " + os.path.join(out, "kinetica-faster.png"))
    # The water wheel and the windmill, each with its speed in the corner.
    for name, stand, target in [("water", (4, 0, 12), (6, 1, 10)), ("wind", (-5, 0, 4), (-6, 2, 2))]:
        visit(stand, target)
        time.sleep(1)
        control.send("screenshot " + os.path.join(out, f"kinetica-{name}.png"))
    # Tin in the ground under the showcase, counted by turning its ores to
    # stone: two 32-block layers, about y 15 to 46 and -17 to 14.
    found = 0
    for top in (-17, -49):
        corners = f"{base[0] - 16} {base[1] + top - 31} {base[2] - 16} {base[0] + 15} {base[1] + top} {base[2] + 15}"
        control.send(f"chat /fill {corners} minecraft:stone replace kinetica:tin_ore")
        control.send(f"chat /fill {corners} minecraft:deepslate replace kinetica:deepslate_tin_ore")
        time.sleep(2)
        for line in control.send("chat-log 2").get("chat", []):
            filled = re.search(r"filled (\d+)", str(line))
            found += int(filled.group(1)) if filled else 0
    print("tin ores under the showcase:", found)
    if not found:
        good = False
    # Lost Realms' workshop ruin and watchtower: their templates set down at
    # the far end, turned so their doors face the player.
    for name, corner in [("workshop_ruin", (3, -1, 20)), ("watchtower", (-5, -1, 20))]:
        corner = " ".join(str(b + d) for b, d in zip(base, corner))
        control.send(f"chat /place template lost_realms:{name} {corner} 180")
    visit((0, 0, 11), (0, 1, 17))
    time.sleep(1)
    control.send("screenshot " + os.path.join(out, "ruin.png"))
    visit((-3, 0, 10), (-7, 7, 18))
    time.sleep(1)
    control.send("screenshot " + os.path.join(out, "watchtower.png"))
    # The millstone: its motor up to 128 RPM, wheat put in with a use, the
    # flour taken out with an empty hand and counted.
    visit((1, 0, 13), (2, 0, 12))
    for _ in range(2):
        control.send("mouse right click")
        time.sleep(0.5)
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:wheat 16")
    visit((3, 0, 10), (3, 0.7, 12))
    control.send("mouse right click")
    time.sleep(8)
    control.send("screenshot " + os.path.join(out, "kinetica-millstone.png"))
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:air")
    time.sleep(0.5)
    control.send("mouse right click")
    time.sleep(1)
    control.send("chat /clear @s kinetica:wheat_flour 0")
    time.sleep(1)
    lines = " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
    print("flour:", lines)
    flour = re.search(r"Found (\d+)", lines)
    # The one given with the items, and what was ground.
    if not flour or int(flour.group(1)) < 5:
        good = False
    # The press: its motor up to 128 RPM (from its west side: the ruin's
    # walls stand south of it), iron put in the hopper beside the depot, the
    # sheets the hopper under it took counted (out of it into the player's
    # hand).
    visit((-4, 0, 13), (-3, 1, 13))
    for _ in range(2):
        control.send("mouse right click")
        time.sleep(0.5)
    # The press's head coming down on the iron, from two blocks north (the
    # whole tray shows under the press; the goggles tell what it holds):
    # 8 ingots take it about 5 seconds at 128 RPM.
    visit((-2, 0, 11), (-2, 0, 13))
    control.send(f"chat /item replace block {at((-1, 0, 13))} container.0 with minecraft:iron_ingot 8")
    time.sleep(1.2)
    for name in ["kinetica-press", "kinetica-press-2"]:
        control.send("screenshot " + os.path.join(out, f"{name}.png"))
        time.sleep(0.3)
    # The depot alone: five ingots put on it with a use, lying on its tray.
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:iron_ingot 5")
    visit((-4, 0, 13), (-4, 0, 11))
    control.send("mouse right click")
    time.sleep(1.5)
    control.send("screenshot " + os.path.join(out, "kinetica-depot.png"))
    time.sleep(6)
    control.send(f"chat /item replace entity @s weapon.mainhand from block {at((-2, -1, 13))} container.0")
    time.sleep(1)
    control.send("chat /clear @s kinetica:iron_sheet 0")
    time.sleep(1)
    lines = " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
    print("sheets:", lines)
    sheets = re.search(r"Found (\d+)", lines)
    if not sheets or int(sheets.group(1)) < 6:
        good = False
    # The mixer: copper and tin put in its basin with uses, the bronze it
    # mixed taken out with an empty hand and counted (with the one given).
    visit((5, 0, 16), (5, 0, 14))
    for item in ["minecraft:copper_ingot 3", "kinetica:tin_ingot 1"]:
        control.send(f"chat /item replace entity @s weapon.mainhand with {item}")
        time.sleep(0.5)
        control.send("mouse right click")
        time.sleep(0.5)
    time.sleep(1.5)
    control.send("screenshot " + os.path.join(out, "kinetica-mixer.png"))
    time.sleep(4)
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:air")
    time.sleep(0.5)
    control.send("mouse right click")
    time.sleep(1)
    control.send("chat /clear @s kinetica:bronze_ingot 0")
    time.sleep(1)
    lines = " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
    print("bronze:", lines)
    bronze = re.search(r"Found (\d+)", lines)
    if not bronze or int(bronze.group(1)) < 5:
        good = False
    # The fan: four crushed iron dropped in its air, washed into forty
    # nuggets at the wall, picked up and counted.
    x, y, z = base[0] - 4 + 0.5, base[1] + 0.5, base[2] - 1 + 0.5
    item = '{Item:{id:"kinetica:crushed_iron",count:4},PickupDelay:0s}'
    control.send(f"chat /summon minecraft:item {x} {y} {z} {item}")
    visit((-5, 0, 2), (-5, 0, -1))
    time.sleep(3)
    # A screenshot takes the runner half a minute: the items are worked by
    # then (7.5 s in the air).
    control.send("screenshot " + os.path.join(out, "kinetica-fan.png"))
    time.sleep(3)
    # At the wall, or by the fan should it pull.
    visit((-2, 0, -1), (-1, 0, -1))
    time.sleep(2)
    visit((-4, 0, -1), (-5, 0, -1))
    time.sleep(2)
    control.send("chat /clear @s minecraft:iron_nugget 0")
    time.sleep(1)
    lines = " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
    print("nuggets:", lines)
    nuggets = re.search(r"Found (\d+)", lines)
    if not nuggets or int(nuggets.group(1)) < 40:
        good = False
    # The belt: 32 iron in the east chest, its funnel used (taking out),
    # carried into the west one.
    x, y, z = base[0] + 8, base[1], base[2] + 2
    control.send(f"chat /item replace block {x} {y} {z} container.0 with minecraft:iron_ingot 32")
    visit((7, 0, 4), (7, 0, 2))
    control.send("mouse right click")
    time.sleep(1)
    control.send("screenshot " + os.path.join(out, "kinetica-funnel.png"))
    visit((5, 0, 4), (4, 0, 2))
    time.sleep(1)
    control.send("screenshot " + os.path.join(out, "kinetica-belt.png"))
    # Counted until all have come: a slow machine ticks slowly.
    deadline = time.time() + 45
    while True:
        time.sleep(3)
        control.send(f"chat /data get block {x - 7} {y} {z} Items")
        time.sleep(1)
        lines = " ".join(str(line) for line in control.send("chat-log 1").get("chat", []))
        carried = sum(int(n) for n in re.findall(r"count: ?(\d+)", lines))
        if carried >= 32 or time.time() > deadline:
            break
    print("belt:", lines)
    if carried < 32:
        good = False
    # The creative inventory: Tachyon's tab of the mods' items (the
    # cogwheel, top row) beside vanilla's.
    control.send("key e tap")
    time.sleep(1.5)
    control.send("screenshot " + os.path.join(out, "creative.png"))
    control.send("key escape tap")
    time.sleep(1)
    return good


# Create, got from Modrinth, on a stone floor south of the player: its
# blocks turned by Kinetica's engine (a Create motor's facing is its shaft's
# way). A gear train; a millstone on a motor, a hopper over it; a press two
# blocks over a depot (Create's way), a hopper beside the depot and one
# under it; a mixer two blocks over a basin, turned by a cogwheel beside it.
CREATE_SHOWCASE = [
    ("fill", (-8, -1, -2), (8, -1, 12), "minecraft:smooth_stone"),
    ("fill", (-8, 0, -2), (8, 12, 12), "minecraft:air"),
    ("setblock", (-4, 0, 4), "create:creative_motor[facing=east]"),
    ("setblock", (-3, 0, 4), "create:shaft[axis=x]"),
    ("setblock", (-2, 0, 4), "create:cogwheel[axis=x]"),
    ("setblock", (-2, 1, 5), "create:large_cogwheel[axis=x]"),
    ("setblock", (-1, 0, 4), "create:gearbox[axis=y]"),
    ("setblock", (0, 0, 4), "create:encased_fan[facing=east]"),
    ("setblock", (-1, 0, 3), "create:shaft[axis=z]"),
    ("setblock", (2, -1, 7), "create:creative_motor[facing=up]"),
    ("setblock", (2, 0, 7), "create:millstone"),
    ("setblock", (2, 1, 7), "minecraft:hopper[facing=down]"),
    ("setblock", (5, 0, 7), "create:depot"),
    ("setblock", (5, 2, 7), "create:mechanical_press[facing=north]"),
    # A press and a mixer want 30 RPM or more; a motor makes 16 until it is set.
    ("setblock", (5, 2, 6), "create:creative_motor[facing=south]{ScrollValue:64}"),
    ("setblock", (6, 0, 7), "minecraft:hopper[facing=west]"),
    ("setblock", (-4, 0, 8), "create:basin"),
    ("setblock", (-4, 2, 8), "create:mechanical_mixer"),
    # A mixer is a cogwheel: it has no shaft above, and is turned from beside it.
    ("setblock", (-5, 2, 8), "create:cogwheel[axis=y]"),
    ("setblock", (-5, 3, 8), "create:creative_motor[facing=down]{ScrollValue:64}"),
    # Two crushing wheels a block apart along x, turning against each other
    # (their motors on opposite sides), a hopper under the gap between.
    ("setblock", (-2, 1, 11), "create:crushing_wheel[axis=z]"),
    ("setblock", (-2, 1, 12), "create:creative_motor[facing=north]{ScrollValue:64}"),
    ("setblock", (0, 1, 11), "create:crushing_wheel[axis=z]"),
    ("setblock", (0, 1, 10), "create:creative_motor[facing=south]{ScrollValue:64}"),
    ("setblock", (-1, 0, 11), "minecraft:hopper[facing=down]"),
    # Create's water wheel (an OBJ model), along x.
    ("setblock", (3, 1, 4), "create:water_wheel[axis=x]"),
]


def placement(control, out, aeronautics=False):
    """Capture the same target with an empty hand and with each helper active."""
    x, y, z = map(math.floor, control.send("status")["player"]["position"])
    # Face south with a dark background behind the ghost. Aim east of the
    # centre (left on screen) so the cog helpers hit teeth, not the hub.
    y += 3
    z += 3
    setup = [
        "gamerule send_command_feedback false",
        "time set noon",
        f"fill {x-8} {y-1} {z-5} {x+8} {y-1} {z+3} minecraft:smooth_stone",
        f"fill {x-8} {y} {z-5} {x+8} {y+7} {z+3} minecraft:air",
        f"fill {x-8} {y} {z+2} {x+8} {y+6} {z+2} minecraft:gray_concrete",
        f"tp @s {x+0.5} {y} {z-2.5}",
    ]
    for cmd in setup:
        if not control.send("chat /" + cmd).get("ok"):
            return False
    time.sleep(2)
    good = True
    cases = [
        ("create:red_sail[facing=north]", ["create:white_sail", "create:sail_frame"], 0),
        ("create:shaft[axis=x]", ["create:shaft"], 0),
        ("create:cogwheel[axis=z]", ["create:cogwheel", "create:large_cogwheel"], 0.12),
    ]
    if aeronautics:
        cases.append(("simulated:red_symmetric_sail[axis=z]", ["simulated:white_symmetric_sail"], 0))
    for block, items, dy in cases:
        control.send(f"chat /setblock {x} {y+1} {z} {block}")
        look_at(control, [x+0.5, y+1.62, z-2.5], [x+0.32, y+1+dy, z])
        target = {"block": block.split("[")[0], "pos": [x, y+1, z]}
        for held in [None, *items]:
            control.send("chat /item replace entity @s weapon.mainhand with " + (held or "minecraft:air"))
            # Commands are asynchronous on the server. Also let the ghost and
            # the hand animation settle on the software renderer before capture.
            deadline = time.monotonic() + 15
            while True:
                time.sleep(1)
                status = control.send("status")
                if status.get("target") == target and (status.get("held") or {}).get("item") == held:
                    break
                if time.monotonic() >= deadline:
                    print("Unexpected target/hand:", status.get("target"), status.get("held"), target, held)
                    control.send("chat-log 10")
                    good = False
                    break
            time.sleep(1.5)
            name = (held or (items[0] + "-empty")).split(":")[1]
            if not control.send("screenshot " + os.path.join(out, name + ".png")).get("ok"):
                good = False
    if aeronautics:
        # Keep the held sail from the last comparison. A click on the front
        # must place it on the bearing's axis, not replace the bearing.
        for name in ("propeller_bearing", "gyroscopic_propeller_bearing"):
            block = "aeronautics:" + name
            control.send(f"chat /setblock {x} {y+1} {z-1} minecraft:air")
            control.send(f"chat /setblock {x} {y+1} {z} {block}[facing=north]")
            look_at(control, [x+0.5, y+1.62, z-2.5], [x, y+1, z])
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                status = control.send("status")
                if (status.get("target") == {"block": block, "pos": [x, y+1, z]}
                        and (status.get("held") or {}).get("item") == "simulated:white_symmetric_sail"):
                    break
                time.sleep(0.5)
            else:
                good = False
                control.send("chat-log 5")
                continue
            if not control.send("mouse right click").get("ok"):
                good = False
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                placed = control.send(f"block {x} {y+1} {z-1}")
                if placed.get("block") == "simulated:white_symmetric_sail" and "axis=z" in placed.get("state", ""):
                    break
                time.sleep(0.5)
            else:
                good = False
                control.send("chat-log 5")
            if control.send(f"block {x} {y+1} {z}").get("block") != block:
                good = False
            if not control.send("screenshot " + os.path.join(out, name + "-sail.png")).get("ok"):
                good = False
    return good


def constraints(control, out, base):
    """Connect a sloped rope and horizontal spring using normal player clicks."""
    x, y, z = base
    row = z - 3
    good = True

    def chat(command):
        nonlocal good
        if not control.send("chat /" + command).get("ok"):
            good = False

    def picture(name):
        nonlocal good
        time.sleep(1.5)
        if not control.send("screenshot " + os.path.join(out, name + ".png")).get("ok"):
            good = False

    # Chat runs on the integrated server. A late teleport restores the old
    # yaw, so wait for the client to see the move and the item before aiming.
    def wait_for(command, matches, label):
        nonlocal good
        deadline = time.monotonic() + 20
        while True:
            reply = control.send(command)
            if matches(reply):
                return True
            if time.monotonic() >= deadline:
                print("Timed out waiting for", label, reply.get("state"), reply.get("target"),
                      reply.get("held"), reply.get("player"))
                control.send("chat-log 10")
                good = False
                return False
            time.sleep(0.5)

    def check_block(dx, dy, block, prop=""):
        return wait_for(f"block {x+dx} {y+dy} {row}",
                        lambda r: r.get("block") == block and prop in r.get("state", ""),
                        (dx, dy, block, prop))

    def stand(depth, item=None):
        feet = [x + 0.5, y + 3, depth + 0.5]
        current = (control.send("status").get("player") or {}).get("position")
        if not current or math.dist(current, feet) >= 0.03:
            chat(f"tp @s {feet[0]} {feet[1]} {feet[2]}")
        chat("item replace entity @s weapon.mainhand with " + (item or "minecraft:air"))

        def ready(status):
            position = (status.get("player") or {}).get("position")
            return (position and math.dist(position, feet) < 0.03
                    and (status.get("held") or {}).get("item") == item)

        if wait_for("status", ready, (feet, item)):
            return [feet[0], y + 4.62, feet[2]]
        return None

    def aim(eye, pos, block, item):
        if eye is None:
            return False
        # The connector stem only reaches 6/16 from its backing block.
        point = list(pos)
        if block == "simulated:rope_connector":
            point[2] -= 0.25

        def on_target(status):
            if (status.get("target") == {"block": block, "pos": pos}
                    and (status.get("held") or {}).get("item") == item):
                return True
            look_at(control, eye, point)
            return False

        look_at(control, eye, point)
        return wait_for("status", on_target, (block, pos, item))

    def overview(name):
        eye = stand(z + 1)
        if eye is not None:
            look_at(control, eye, [x, y + 4.5, row])
            picture(name)

    def connect(name, item, depth, targets):
        nonlocal good
        last = targets[-1][0]
        check_block(last[0] - x, last[1] - y, targets[-1][1])
        overview(name + "-before")
        eye = stand(depth, item)
        for i, (pos, block) in enumerate(targets):
            if not aim(eye, pos, block, item):
                picture(name + "-miss")
                return
            if i == 1:
                picture(name + "-preview")
            if not control.send("mouse right click").get("ok"):
                good = False
            time.sleep(1.5)
            control.send("chat-log 5")
        if name == "spring":
            for dx in (-2, 2):
                check_block(dx, 4, "simulated:spring", "size=medium")
        overview(name + "-after")

    chat(f"fill {x-4} {y+3} {row-1} {x+4} {y+7} {row} minecraft:air")
    chat(f"fill {x-5} {y+3} {z-6} {x+5} {y+8} {z-6} minecraft:gray_concrete")
    ends = []
    for dx, dy in [(-2, 4), (2, 5)]:
        chat(f"setblock {x+dx} {y+dy} {row-1} minecraft:stone")
        chat(f"setblock {x+dx} {y+dy} {row} simulated:rope_connector[facing=south]")
        ends.append(([x+dx, y+dy, row], "simulated:rope_connector"))
    connect("rope", "simulated:rope_coupling", z, ends)
    # A fixed support interrupts the diagonal at its lower edge. Hold the
    # camera still when removing it to compare the released straight line.
    chat(f"setblock {x} {y+5} {row} minecraft:stone")
    check_block(0, 5, "minecraft:stone")
    picture("rope-supported")
    chat(f"setblock {x} {y+5} {row} minecraft:air")
    check_block(0, 5, "minecraft:air")
    picture("rope-released")
    chat(f"fill {x-4} {y+3} {row-1} {x+4} {y+7} {row} minecraft:air")
    # Let the left drum pay out onto the stone floor, then cut the motor.
    # Both screenshots keep the camera fixed to expose knot movement.
    chat(f"setblock {x-2} {y+5} {row} simulated:rope_winch[axis_along_first=true,facing=south]")
    chat(f"setblock {x+2} {y+5} {row-1} minecraft:stone")
    chat(f"setblock {x+2} {y+5} {row} simulated:rope_connector[facing=south]")
    connect("winch", "simulated:rope_coupling", z, [
        ([x-2, y+5, row], "simulated:rope_winch"),
        ([x+2, y+5, row], "simulated:rope_connector"),
    ])
    look_at(control, [x+0.5, y+4.62, z+1.5], [x, y+4, row])
    chat(f"setblock {x-3} {y+5} {row} create:creative_motor[facing=east]")
    check_block(-3, 5, "create:creative_motor")
    picture("winch-moving")
    time.sleep(1.5)
    chat(f"setblock {x-3} {y+5} {row} minecraft:air")
    check_block(-3, 5, "minecraft:air")
    picture("winch-slack")
    chat(f"fill {x-4} {y+3} {row-1} {x+4} {y+7} {row} minecraft:air")
    # Standing between the supports makes the two inward faces unambiguous.
    ends = []
    for dx in [-3, 3]:
        chat(f"setblock {x+dx} {y+4} {row} minecraft:stone")
        ends.append(([x+dx, y+4, row], "minecraft:stone"))
    connect("spring", "simulated:spring", row, ends)
    # Resize the same mounted spring so position, distance and lighting match.
    for size in ["large", "small"]:
        eye = stand(row, "create:wrench")
        if (not aim(eye, [x-2, y+4, row], "simulated:spring", "create:wrench")
                or not control.send("mouse right click").get("ok")):
            good = False
            picture("spring-wrench-miss")
            break
        for dx in (-2, 2):
            check_block(dx, 4, "simulated:spring", "size=" + size)
        control.send("chat-log 5")
        overview("spring-" + size)
    chat(f"fill {x-4} {y+3} {row-1} {x+4} {y+7} {row} minecraft:air")
    chat("item replace entity @s weapon.mainhand with minecraft:air")

    # The single assembler sits on the platform. Its world cell must only
    # change after a full stroke, and a second stroke must land it again.
    assembler = "simulated:physics_assembler"
    pos = [x, y + 3, row]
    chat(f"setblock {x} {y+3} {row} {assembler}[face=floor,facing=south]")
    if check_block(0, 3, assembler) and aim(stand(z), pos, assembler, None):
        picture("lever-rest")
        for label, distance, expected in [("cancel", 42, assembler), ("assemble", 84, "minecraft:air"),
                                          ("land", -84, assembler)]:
            before = control.send("status")
            try:
                if not control.send("mouse right down").get("ok"):
                    good = False
                    break
                moved = control.send(f"mouse-move 0 {distance}")
                if not moved.get("ok") or any(moved.get(k) != before.get(k) for k in ("yaw", "pitch")):
                    good = False
                    break
                picture("lever-" + label)
            finally:
                if not control.send("mouse right up").get("ok"):
                    good = False
            if not check_block(0, 3, expected):
                break
        if check_block(0, 3, assembler):
            # In creative mode the normal left click still breaks the block.
            if not control.send("mouse left click").get("ok"):
                good = False
            check_block(0, 3, "minecraft:air")
        control.send("chat-log 8")
    return good


def create(control, out):
    """Create's blocks placed by commands and turned, in pictures; its
    millstone, press and mixer working by Create's own recipes (what they
    make is Create's items). Whether every command ran and each made its
    item."""
    player = control.send("status").get("player") or {}
    px, py, pz = player.get("position", [0.5, 64.0, 0.5])
    base = [math.floor(px), math.floor(py), math.floor(pz)]
    at = lambda o: " ".join(str(b + d) for b, d in zip(base, o))
    good = True
    commands = [f"{c[0]} {at(c[1])} {at(c[2])} {c[3]}" if c[0] == "fill" else f"{c[0]} {at(c[1])} {c[2]}"
                for c in CREATE_SHOWCASE]
    if os.environ.get("TACHYON_SCENE_WORLD") == "Aeronautics":
        # Capture the staff against a plain backdrop, with three sail axes in view.
        scene = [
            f"fill {at((-5, 3, -6))} {at((5, 8, 2))} minecraft:air",
            f"fill {at((-5, 2, -6))} {at((5, 2, 2))} minecraft:stone",
            f"fill {at((-5, 3, -6))} {at((5, 8, -6))} minecraft:light_gray_concrete",
            f"tp @s {at((0, 3, 1))}",
            "item replace entity @s weapon.mainhand with simulated:creative_physics_staff",
            "item replace entity @s weapon.offhand with simulated:blue_symmetric_sail",
        ]
        for x, dye, axis in [(-2, 'blue', 'z'), (0, 'red', 'y'), (2, 'yellow', 'x')]:
            scene.append(f"setblock {at((x, 4, -3))} simulated:{dye}_symmetric_sail[axis={axis}]")
        for cmd in scene:
            control.send("chat /" + cmd)
        look_at(control, [base[0], base[1] + 4.62, base[2] + 1], [base[0], base[1] + 4, base[2] - 3])
        for i, delay in enumerate((2, 0.75)):
            time.sleep(delay)
            if not control.send("screenshot " + os.path.join(out, f"staff-sails-{i}.png")).get("ok"):
                good = False
        control.send("chat /item replace entity @s weapon.mainhand with minecraft:air")
        control.send("chat /item replace entity @s weapon.offhand with minecraft:air")
        if not constraints(control, out, base):
            good = False
        control.send(f"chat /tp @s {px} {py} {pz}")
    wear = ["item replace entity @s armor.head with kinetica:engineers_goggles", "kill @e[type=item]"]
    for command in commands + wear:
        if "error" in control.send("chat /" + command):
            good = False
    time.sleep(2)
    chat = " ".join(str(line) for line in control.send("chat-log 30").get("chat", []))
    for word in ["Unknown", "Incorrect", "Invalid", "Could not", "Failed"]:
        if word in chat:
            print("chat says", word, ":", chat)
            good = False

    def visit(stand, target):
        x, y, z = [b + d for b, d in zip(base, stand)]
        look_at(control, stand_at(control, x, y, z), [b + d for b, d in zip(base, target)])
        time.sleep(1)

    def holds(where, item, seconds=60):
        """Waits until the block at `where` has `item` in its data."""
        deadline = time.time() + seconds
        while time.time() < deadline:
            control.send(f"chat /data get block {at(where)}")
            time.sleep(1)
            data = str(control.send("chat-log 1").get("chat"))
            if item in data:
                return True
            time.sleep(1)
        print("no", item, "at", where, "but", data)
        return False

    def count(item):
        control.send(f"chat /clear @s {item} 0")
        time.sleep(1)
        lines = " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
        found = re.search(r"Found (\d+)", lines)
        print(item, ":", lines)
        return int(found.group(1)) if found else 0

    def until(made, least, seconds=30):
        """What `made` counts, asked again until it is `least` or `seconds`
        pass."""
        deadline = time.time() + seconds
        n = made()
        while n < least and time.time() < deadline:
            time.sleep(3)
            n = made()
        return n

    def taken(hopper, item):
        """A count of `item` in the first five slots of the hopper at
        `hopper`, copied into the hotbar."""
        def made():
            for slot in range(5):
                control.send(f"chat /item replace entity @s hotbar.{slot} from block {at(hopper)} container.{slot}")
            time.sleep(1)
            return count(item)
        return made

    def by_hand(item):
        """A count of `item` after taking what the block looked at holds, with
        an empty hand. (A hopper under a depot would take the ingredients
        before anything is done to them.)"""
        def made():
            # What the last try took is still in the hand, and would be put down instead.
            control.send("chat /item replace entity @s weapon.mainhand with minecraft:air")
            time.sleep(0.5)
            control.send("mouse right click")
            time.sleep(1)
            return count(item)
        return made

    def dropped(item, n, where):
        """`n` of `item` let fall at `where` (an offset)."""
        x, y, z = [b + d for b, d in zip(base, where)]
        stack = f'{{Item:{{id:"{item}",count:{n}}},PickupDelay:800s}}'
        control.send(f"chat /summon minecraft:item {x} {y} {z} {stack}")

    # The work: wheat in the millstone's hopper, iron in the depot's, and
    # andesite with iron nuggets dropped into the basin.
    control.send(f"chat /item replace block {at((2, 1, 7))} container.0 with minecraft:wheat 4")
    control.send(f"chat /item replace block {at((6, 0, 7))} container.0 with minecraft:iron_ingot 4")
    for item in ["minecraft:andesite", "minecraft:iron_nugget"]:
        dropped(item, 2, (-3.5, 1.1, 8.5))
    # Four raw iron dropped into the crushing wheels' gap.
    dropped("minecraft:raw_iron", 4, (-0.5, 2.3, 11.5))
    # The whole showcase, twice a second apart (the parts turn between).
    visit((0, 0, -1), (0, 0, 5))
    control.send("look 0 25")
    time.sleep(2)
    for name in ["create", "create-later"]:
        if not control.send("screenshot " + os.path.join(out, f"{name}.png")).get("ok"):
            good = False
        time.sleep(1)
    # The cogwheels with the goggles' speed, the press's head, the mixer.
    visit((-2, 0, 2), (-2, 0, 4))
    control.send("screenshot " + os.path.join(out, "create-cogs.png"))
    visit((5, 0, 4), (5, 1, 7))
    control.send("screenshot " + os.path.join(out, "create-press.png"))
    visit((-4, 0, 10), (-4, 1, 8))
    control.send("screenshot " + os.path.join(out, "create-mixer.png"))
    visit((-1, 0, 8), (-1, 1, 11))
    control.send("screenshot " + os.path.join(out, "create-crusher.png"))
    # How the blocks look (dark faces, missing parts): a row behind the start, a crank on a shaft
    # and one on its side, the saw, the arm, the millstone, a gearbox and the speed controller.
    looks = [
        ("setblock", (-5, 0, -4), "create:shaft[axis=y]"), ("setblock", (-5, 1, -4), "create:hand_crank[facing=up]"),
        ("setblock", (-3, 0, -4), "create:shaft[axis=z]"), ("setblock", (-3, 0, -5), "create:hand_crank[facing=north]"),
        ("setblock", (-1, 0, -4), "create:mechanical_saw[facing=up]"), ("setblock", (1, 0, -4), "create:mechanical_arm"),
        ("setblock", (3, 0, -4), "create:millstone"), ("setblock", (5, 0, -4), "create:gearbox"),
        ("setblock", (7, 0, -4), "create:rotation_speed_controller"),
        # A drill turned from above, drilling the cobblestone under it into the hopper below.
        ("setblock", (-7, -1, -4), "minecraft:hopper[facing=down]"),
        ("setblock", (-7, 0, -4), "minecraft:cobblestone"),
        ("setblock", (-7, 1, -4), "create:mechanical_drill[facing=down]"),
        ("setblock", (-7, 2, -4), "create:creative_motor[facing=down]"),
        # A deployer facing down, two blocks over a depot, turned from the side.
        ("setblock", (9, 0, -4), "create:depot"),
        ("setblock", (9, 2, -4), "create:deployer[facing=down,axis_along_first=true]"),
        ("setblock", (10, 2, -4), "create:creative_motor[facing=west]{ScrollValue:64}"),
    ]
    # On a floor of its own, in the open, whatever the ground is there.
    for c in [f"fill {at((-10, -1, -6))} {at((12, -1, -3))} minecraft:smooth_stone",
              f"fill {at((-10, 0, -6))} {at((12, 6, -3))} minecraft:air"]:
        control.send("chat /" + c)
    for c in looks:
        if "error" in control.send(f"chat /{c[0]} {at(c[1])} {c[2]}"):
            good = False
    time.sleep(2)
    control.send("chat /item replace entity @s weapon.mainhand with create:andesite_alloy 4")
    # A deployer takes what it holds by its hand, the block's last quarter.
    visit((8, 0, -4), (8.8, 1.62, -4))
    control.send("mouse right click")
    holds((9, 2, -4), "create:andesite_alloy", 6)
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:stripped_oak_log 2")
    # A depot is used by its top.
    visit((9, 0, -3), (9, 0.32, -4))
    control.send("mouse right click")
    holds((9, 0, -4), "create:andesite_casing", 20)
    visit((1, 0, -1), (1, 0, -4))
    control.send("screenshot " + os.path.join(out, "create-looks.png"))
    visit((-4, 2, 0), (-4, 1, -4))
    control.send("screenshot " + os.path.join(out, "create-cranks.png"))
    # What they made, by now: the millstone's and the depot's taken with an
    # empty hand, the basin's and the wheels' out of the hoppers under them.
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:air")
    visit((2, 0, 9), (2, 0, 7))
    flour = until(by_hand("create:wheat_flour"), 4)
    holds((5, 0, 7), "create:iron_sheet")
    visit((5, 0, 9), (5, 0.32, 7))
    sheets = until(by_hand("create:iron_sheet"), 1, 60)
    # An empty hand takes everything out of a basin, so not before the alloy is made.
    holds((-4, 0, 8), "create:andesite_alloy")
    visit((-4, 0, 10), (-4, 0.2, 8))
    alloy = until(by_hand("create:andesite_alloy"), 1)
    crushed = until(taken((-1, 0, 11), "create:crushed_raw_iron"), 4, 60)
    fluids = [
        ("fill", (-26, -1, -13), (-14, -1, -3), "minecraft:smooth_stone"),
        ("fill", (-26, 0, -13), (-14, 6, -3), "minecraft:air"),
        ("setblock", (-20, 0, -8), "create:fluid_tank"),
        ("setblock", (-19, 0, -8), "create:fluid_pipe[west=true,east=true]"),
        ("setblock", (-18, 0, -8), "create:mechanical_pump[facing=east]"),
        ("setblock", (-18, 1, -8), "create:cogwheel[axis=x]"),
        ("setblock", (-19, 1, -8), "create:creative_motor[facing=east]"),
        ("setblock", (-17, 0, -8), "create:fluid_pipe[west=true,east=true]"),
        # What falls into a drain leaves it to the north, and drops into a hopper there.
        ("setblock", (-22, -1, -12), "minecraft:hopper[facing=down]"),
        ("setblock", (-22, 0, -11), "create:item_drain"),
        ("setblock", (-22, 1, -11), "minecraft:hopper[facing=down]"),
        ("setblock", (-24, 0, -6), "create:depot"),
        # Only pipes fill a spout, so this one comes with its water.
        ("setblock", (-24, 2, -6), 'create:spout{fluids:[{Amount:1000,Fluid:"minecraft:water"}]}'),
        # A boiler: water drawn from a walled pool by a pump at 32 RPM into four tanks over a
        # blaze burner; its engine turns a shaft into a drill over cobblestone and a hopper.
        # The source the pipe ends at has another on two sides, so it renews.
        ("fill", (-26, 0, -13), (-23, 1, -11), "minecraft:stone"),
        ("fill", (-25, 0, -10), (-24, 1, -10), "minecraft:stone"),
        ("fill", (-25, 1, -12), (-24, 1, -12), "minecraft:water"),
        ("setblock", (-24, 1, -11), "minecraft:water"),
        ("setblock", (-23, 1, -12), "create:fluid_pipe[west=true,east=true]"),
        ("setblock", (-22, 1, -12), "create:mechanical_pump[facing=east]"),
        ("setblock", (-22, 2, -12), "create:cogwheel[axis=x]"),
        ("setblock", (-23, 2, -12), "create:creative_motor[facing=east]{ScrollValue:64}"),
        ("setblock", (-21, 1, -12), "create:fluid_pipe[west=true,east=true]"),
        ("setblock", (-20, 0, -12), "create:blaze_burner[blaze=smouldering]"),
        ("fill", (-20, 1, -12), (-20, 4, -12), "create:fluid_tank"),
        ("setblock", (-19, 3, -12), "create:steam_engine[face=wall,facing=east]"),
        ("setblock", (-17, 3, -12), "create:shaft[axis=y]"),
        ("setblock", (-17, 2, -12), "create:mechanical_drill[facing=down]"),
        ("setblock", (-17, 1, -12), "minecraft:cobblestone"),
        ("setblock", (-17, 0, -12), "minecraft:hopper[facing=down]"),
        ("setblock", (-15, 0, -4), "create:shaft[axis=x]"),
        ("setblock", (-15, 0, -9), "create:shaft[axis=x]"),
        ("setblock", (-16, 0, -4), "create:creative_motor[facing=east]"),
        ("setblock", (-15, 0, -10), "minecraft:hopper[facing=down]"),
        ("setblock", (-15, 0, -3), "minecraft:hopper[facing=down]"),
        ("fill", (-26, -1, -17), (-14, -1, -14), "minecraft:smooth_stone"),
        ("fill", (-26, 0, -17), (-14, 6, -14), "minecraft:air"),
        ("fill", (-25, 0, -17), (-23, 2, -15), "minecraft:glass"),
        ("fill", (-24, 1, -16), (-24, 2, -16), "minecraft:water"),
        ("setblock", (-24, 4, -16), "create:hose_pulley[facing=south]"),
        ("setblock", (-25, 4, -16), "create:creative_motor[facing=east]"),
        ("setblock", (-23, 4, -16), "create:mechanical_pump[facing=east]"),
        ("setblock", (-23, 5, -16), "create:cogwheel[axis=x]"),
        ("setblock", (-24, 5, -16), "create:creative_motor[facing=east]"),
        ("setblock", (-22, 4, -16), "create:fluid_pipe[west=true,east=true]"),
        ("setblock", (-21, 4, -16), "create:fluid_valve[facing=up,axis_along_first=false,enabled=false]"),
        ("setblock", (-21, 4, -17), "create:creative_motor[facing=south]"),
        ("setblock", (-20, 4, -16), "create:fluid_pipe[west=true,east=true]"),
        ("setblock", (-19, 4, -16), "create:fluid_tank"),
        ("setblock", (-17, 0, -16), "create:item_vault[axis=x,large=false]"),
        ("setblock", (-16, 0, -16), "create:item_vault[axis=x,large=false]"),
        ("setblock", (-17, 1, -16), "minecraft:hopper[facing=down]"),
        ("setblock", (-16, -1, -16), "minecraft:hopper[facing=down]"),
        ("setblock", (-21, 0, -14), "create:analog_lever[face=floor,facing=north]"),
        ("setblock", (-20, 0, -14), "minecraft:redstone_lamp"),
        ("setblock", (-17, 0, -14), "create:powered_toggle_latch[facing=east,powered=false,powering=false]"),
        ("setblock", (-18, 0, -14), "minecraft:redstone_lamp"),
        # Two redstone links of the empty frequency: the lever's transmitter, a lamp's receiver.
        ("setblock", (-22, 0, -14), "create:redstone_link[facing=up,powered=false,receiver=false]"),
        ("setblock", (-14, 0, -15), "create:redstone_link[facing=up,powered=false,receiver=true]"),
        ("setblock", (-15, 0, -15), "minecraft:redstone_lamp"),
    ]
    for c in fluids:
        if "error" in control.send(f"chat /{c[0]} {at(c[1])} {c[2]}" if len(c) == 3 else
                                   f"chat /{c[0]} {at(c[1])} {at(c[2])} {c[3]}"):
            good = False
    time.sleep(2)
    control.send(f"chat /item replace block {at((-22, 1, -11))} container.0 with minecraft:lava_bucket")
    control.send(f"chat /item replace block {at((-17, 1, -16))} container.0 with minecraft:iron_ingot 4")
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:water_bucket")
    visit((-20, 0, -6), (-20, 0, -8))
    control.send("mouse right click")
    time.sleep(1)
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:bucket")
    visit((-24, 0, -4), (-24, 0.32, -6))
    control.send("mouse right click")
    time.sleep(1)
    control.send("chat /item replace entity @s weapon.mainhand with create:belt_connector 2")
    visit((-14, 0, -3), (-15, 0, -4))
    control.send("mouse right click")
    time.sleep(1)
    visit((-14, 0, -8), (-15, 0, -9))
    control.send("mouse right click")
    time.sleep(1)
    bx, by, bz = [b + d for b, d in zip(base, (-15, 1, -5))]
    control.send(f"chat /summon minecraft:item {bx + 0.5} {by} {bz + 0.5} {{Item:{{id:\"minecraft:iron_ingot\",count:1}}}}")
    # The boiler's burner fed coal; the pump's motor shows its speed panel.
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:coal 4")
    visit((-20, 0, -10), (-20, 0, -12))
    control.send("mouse right click")
    time.sleep(1)
    control.send("chat /item replace entity @s weapon.mainhand with minecraft:air")
    visit((-23, 0, -9), (-23, 2, -12))
    control.send("mouse right click")
    time.sleep(1)
    visit((-21, 0, -13), (-21, -0.3, -14))
    control.send("mouse right click")
    time.sleep(1)
    visit((-16, 0, -13), (-17, -0.42, -14))
    control.send("mouse right click")
    time.sleep(1)
    visit((-18, 0, -5), (-18, 0, -8))
    control.send("screenshot " + os.path.join(out, "create-fluids.png"))

    def block_is(where, block):
        """Whether the block at `where` is `block` (1) or not (0)."""
        def made():
            control.send(f"chat /execute if block {at(where)} {block}")
            time.sleep(1)
            lines = " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
            print(block, "at", where, ":", lines)
            return 1 if "passed" in lines.lower() else 0
        return made

    poured = block_is((-16, 0, -8), "minecraft:water")

    drained = until(taken((-22, -1, -12), "minecraft:bucket"), 1)
    control.send("chat /clear @s minecraft:water_bucket")
    visit((-24, 0, -4), (-24, 0.32, -6))
    filled = until(by_hand("minecraft:water_bucket"), 1)
    flowed = until(poured, 1)
    steamed = until(taken((-17, 0, -12), "minecraft:cobblestone"), 1, 60)
    ends = [taken((-15, 0, -10), "minecraft:iron_ingot"), taken((-15, 0, -3), "minecraft:iron_ingot")]
    belted = until(lambda: max(end() for end in ends), 1)
    visit((-12, 1, -6), (-15, 0, -6))
    control.send("screenshot " + os.path.join(out, "create-belt.png"))
    corners = [block_is(c, "minecraft:air") for c in [(-24, 2, -16), (-24, 1, -16)]]
    hosed = until(lambda: min(c() for c in corners), 1, 60)
    vaulted = until(taken((-16, -1, -16), "minecraft:iron_ingot"), 1)
    levered = until(block_is((-20, 0, -14), "minecraft:redstone_lamp[lit=true]"), 1, 10)
    latched = until(block_is((-18, 0, -14), "minecraft:redstone_lamp[lit=true]"), 1, 10)
    linked = until(block_is((-15, 0, -15), "minecraft:redstone_lamp[lit=true]"), 1, 10)
    visit((-21, 6, -11), (-23, 3, -16))
    control.send("screenshot " + os.path.join(out, "create-hose.png"))
    visit((-17, 0, -7), (-19, 3, -12))
    control.send("screenshot " + os.path.join(out, "create-steam.png"))
    print("create fluids: drained", drained, "filled", filled, "poured", flowed, "steam drilled", steamed,
          "belted", belted, "hose drained", hosed, "vaulted", vaulted,
          "levered", levered, "latched", latched, "linked", linked)
    drilled = until(taken((-7, -1, -4), "minecraft:cobblestone"), 1)
    visit((9, 0, -3), (9, 0.32, -4))
    cased = until(by_hand("create:andesite_casing"), 1)
    print("create made: flour", flour, "sheets", sheets, "alloy", alloy, "crushed", crushed,
          "drilled", drilled, "cased", cased)
    return (good and flour >= 4 and sheets >= 1 and alloy >= 1 and crushed >= 4 and drilled >= 1
            and cased >= 1 and drained >= 1 and filled >= 1 and flowed >= 1 and steamed >= 1 and belted >= 1
            and hosed >= 1 and vaulted >= 1 and levered >= 1 and latched >= 1
            and linked >= 1)


def lost_realms(control, out):
    """Lost Realms' structures where the world made them: the nearest of
    each, the player set down at it (a picture), which does Chronicles'
    quests to find them. Whether each was found and the player landed."""
    good = True
    for name in ["workshop_ruin", "watchtower"]:
        control.send(f"chat /locate structure lost_realms:{name}")
        time.sleep(8)
        lines = " ".join(str(line) for line in control.send("chat-log 3").get("chat", []))
        print("locate:", lines)
        at = re.search(r"lost_realms:" + name + r" is at \[(-?\d+), ~, (-?\d+)\]", lines)
        if not at:
            good = False
            continue
        x, z = int(at.group(1)), int(at.group(2))
        control.send(f"chat /tp @s {x + 0.5} 160 {z + 0.5}")
        time.sleep(3)
        deadline = time.time() + 90
        while not (control.send("status").get("player") or {}).get("on_ground"):
            if time.time() > deadline:
                print(name, ": the player never landed")
                good = False
                break
            time.sleep(2)
        # The owner's look (once a second) marks the quest done.
        time.sleep(4)
        control.send("look 30 35")
        time.sleep(1)
        control.send("screenshot " + os.path.join(out, f"found-{name}.png"))
        control.send("look 0 90")
        time.sleep(1)
        control.send("screenshot " + os.path.join(out, f"found-{name}-below.png"))
        # Its blocks round where the player landed: stone bricks, which the
        # ground there doesn't have, counted by turning them to air.
        y = math.floor((control.send("status").get("player") or {}).get("position", [0, 64, 0])[1])
        bricks = 0
        for brick in ["stone_bricks", "mossy_stone_bricks", "cracked_stone_bricks"]:
            control.send(f"chat /fill {x - 10} {y - 20} {z - 10} {x + 10} {y + 5} {z + 10} "
                         f"minecraft:air replace minecraft:{brick}")
            time.sleep(1)
            for line in control.send("chat-log 1").get("chat", []):
                filled = re.search(r"filled (\d+)", str(line))
                bricks += int(filled.group(1)) if filled else 0
        print(name, "stone bricks where it was found:", bricks)
        if bricks < 10:
            good = False
    return good


def chronicles(control, out):
    """Horizon Quests book with Chronicles quests: opened with its key (J),
    welcome quest ticked and claimed via /quests, and pictured before/after."""
    control.send("key j tap")
    time.sleep(3)
    shot = control.send("screenshot " + os.path.join(out, "quests.png"))
    control.send("key escape tap")
    time.sleep(1)
    control.send("chat /quests check machine_age/welcome/ready")
    time.sleep(2)
    control.send("chat /quests claim")
    time.sleep(2)
    chat = " ".join(str(line) for line in control.send("chat-log 6").get("chat", []))
    print("quests chat:", chat)
    control.send("key j tap")
    time.sleep(3)
    shot_after = control.send("screenshot " + os.path.join(out, "quests-claimed.png"))
    control.send("key escape tap")
    time.sleep(1)
    return bool(shot.get("ok") and shot_after.get("ok"))


def orbital(control, out):
    """Orbital Laser (built in): the Designator given, its wheel open, then one
    Plasma strike with terrain damage off (light and sound only) aimed at the
    ground ahead, pictured as it comes down. Whether the mod answered and the
    strike began (its status panel's or the action bar's countdown)."""
    control.send("chat /orbital give")
    time.sleep(3)
    control.send("chat /orbital terrain off")
    time.sleep(1)
    control.send("chat /orbital plasma")
    time.sleep(2)
    chat = " ".join(str(line) for line in control.send("chat-log 8").get("chat", []))
    print("orbital chat:", chat)
    control.send("chat /orbital wheel")
    time.sleep(3)
    control.send("screenshot " + os.path.join(out, "orbital-wheel.png"))
    control.send("key escape tap")
    time.sleep(2)
    control.send("resume")
    # The scene's inventory is full: the Designator goes into the hand, and it's day for the pictures.
    control.send("chat /item replace entity @s weapon.mainhand with orbital:laser_designator")
    control.send("chat /time set noon")
    control.send("look 0 35")
    time.sleep(2)
    control.send("mouse right down")
    time.sleep(1.5)
    control.send("mouse right up")
    shots = 0
    for i, wait in enumerate([4, 6, 8]):
        time.sleep(wait)
        if control.send("screenshot " + os.path.join(out, f"orbital-strike-{i}.png")).get("ok"):
            shots += 1
    after = " ".join(str(line) for line in control.send("chat-log 8").get("chat", []))
    print("orbital chat after:", after)
    stop = " ".join(str(line) for line in control.send("chat /orbital stop").get("chat", []))
    time.sleep(2)
    stop += " ".join(str(line) for line in control.send("chat-log 2").get("chat", []))
    print("orbital stop:", stop)
    broken = "isn't installed" in chat or "Unknown" in chat or "unknown" in chat
    fired = "No strike under way" not in stop
    return shots == 3 and not broken and fired


def main():
    game, home, out = sys.argv[1:4]
    # "create": Create's scene alone, in a game folder Create was got into.
    mode = sys.argv[4] if len(sys.argv) > 4 else "tachyon"
    os.makedirs(home, exist_ok=True)
    os.makedirs(out, exist_ok=True)
    endpoint = os.path.join(home, "control.json")
    try:
        os.remove(endpoint)
    except FileNotFoundError:
        pass
    env = dict(
        os.environ,
        TACHYON_GAME="1",
        HORIZON_HOME=home,
        HORIZON_NO_AUDIO="1",
        HORIZON_LAUNCHER_NO_SELF_UPDATE="1",
        HORIZON_LAUNCHER_HOME=os.path.join(home, "launcher"),
        XDG_DATA_HOME=os.path.join(home, "data"),
        XDG_CONFIG_HOME=os.path.join(home, "config"),
        HORIZON_CONTROL=endpoint,
        HORIZON_NO_HEARTBEAT="1",
        HORIZON_NO_DISCORD="1",
    )
    # A second run in the same home gets a fresh world by TACHYON_SCENE_WORLD.
    world = os.environ.get("TACHYON_SCENE_WORLD") or ("Create" if mode == "create" else "Scene")
    # WARP draws every pixel on the CPU. Keep the same aspect and world distance.
    args = [game, "--game-dir", os.path.abspath(home), "--world", world, "--creative", "--seed", "5", "--render-distance", "4",
            "--width", "800", "--height", "450", "--control", "--no-pause"]
    proc = subprocess.Popen(args, cwd=home, env=env)
    failed = []
    control = None
    try:
        control = Control(endpoint, time.time() + 600)
        # The world: a player standing, and time for the chunks and the minimap.
        deadline = time.time() + 600
        while True:
            status = control.send("status")
            player = status.get("player")
            if player and player.get("on_ground"):
                break
            if time.time() > deadline or proc.poll() is not None:
                raise SystemExit("the world never loaded")
            time.sleep(3)
        control.send("resume")
        time.sleep(20)
        control.send("resume")
        if mode in ("placement", "create"):
            scene = placement if mode == "placement" else create
            if not scene(control, out):
                failed.append(mode)
            if mode == "create" and world == "Aeronautics" and not placement(control, out, aeronautics=True):
                failed.append("aeronautics-placement")
            control.send("quit")
            return finish(failed, f"the {mode} scene is done")
        for name in ["world", "world-again"]:
            reply = control.send("screenshot " + os.path.join(out, f"{name}.png"))
            if not reply.get("ok"):
                failed.append(name)
            time.sleep(5)
        if not kinetica(control, out):
            failed.append("kinetica")
        if not lost_realms(control, out):
            failed.append("lost realms")
        if not chronicles(control, out):
            failed.append("chronicles")
        if not orbital(control, out):
            failed.append("orbital laser")
        control.send("options mods")
        time.sleep(2)
        if not control.send("screenshot " + os.path.join(out, "mods.png")).get("ok"):
            failed.append("mods")
        control.send("quit")
    finally:
        if control is not None:
            with open(os.path.join(out, "scene.json"), "w", encoding="utf-8") as f:
                json.dump(control.log, f, indent=1)
        try:
            proc.wait(timeout=60)
        except subprocess.TimeoutExpired:
            proc.kill()
    finish_tachyon(home, failed)


def finish(failed, done):
    if failed:
        raise SystemExit("failed: " + ", ".join(failed))
    print(done)


def finish_tachyon(home, failed):
    """The Tachyon scene's checks of the world's folder, then its end."""
    # The motor's speed is kept in the world's folder.
    kept = [os.path.join(d, f) for d, _, files in os.walk(home) for f in files if f.startswith("kinetica-")]
    for path in kept:
        print(path, open(path, encoding="utf-8").read())
    if not kept:
        failed.append("motor speed kept")
    # Horizon Quests progress in the world's folder (<world>/horizon-quests/progress/*.json).
    quests = [os.path.join(d, f) for d, _, files in os.walk(home) for f in files
              if os.path.basename(d) == "progress"
              and os.path.basename(os.path.dirname(d)) == "horizon-quests"
              and f.endswith(".json")]
    for path in quests:
        print(path, open(path, encoding="utf-8").read())
    progress = [json.load(open(p, encoding="utf-8")) for p in quests]
    if not any(any(r.startswith("machine_age/welcome/") for r in p.get("claimed", {})) for p in progress):
        failed.append("quest claimed")
    # Done by the motor turning near the player, and by standing in the
    # structures the world made.
    for quest in [
        "machine_age/welcome",
        "machine_age/in_motion",
        "machine_age/full_speed",
        "lost_realms/lost_workshop",
        "lost_realms/watchtower",
    ]:
        if not any(quest in p.get("completed", {}) or quest in p.get("tasks", {}) for p in progress):
            failed.append("quest " + quest)
    finish(failed, "the scene is done")


if __name__ == "__main__":
    main()
