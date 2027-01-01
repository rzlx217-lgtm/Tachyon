"""Play Quantum Voyages in a throwaway Tachyon world via its local control socket.

python .github/tachyon/quantum.py DIST/Tachyon.exe RESOURCES OUT [--jar CREATE_JAR] [--aero-jar AERO_JAR]
Only selected measurements and screenshots are saved in OUT. Never publish HOME.
"""

import argparse
import contextlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

from scene import Control, look_at

# Orbital telemetry includes Δv. Windows runners can pipe stdout through cp1252.
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")


HOME = "minecraft:overworld"
MOON = "create_quantum:moon"
BELT = "create_quantum:asteroid_belt"
DRIVE = "create_quantum:quantum_drive"
MOTOR = "create_quantum:quantum_motor"
EMPTY = "create_quantum:quantum_cell"
CHARGED = "create_quantum:charged_cell"
GUEST = "QuantumGuest"


def until(read, test, why, seconds=60, delay=0.5):
    end = time.monotonic() + seconds
    while True:
        value = read()
        if test(value):
            return value
        if time.monotonic() >= end:
            raise AssertionError(f"{why}, last result {str(value)[:700]}")
        time.sleep(delay)


def coords(p):
    return " ".join(map(str, p))


class Pilot(Control):
    def send(self, line):
        self.sock.sendall((line + "\n").encode())
        reply = json.loads(self.file.readline())
        if "error" in reply:
            raise AssertionError(f"{line.split()[0]}: {reply['error']}")
        # Neither the authentication token nor client diagnostics (clipboard etc.)
        # belong in test artifacts. Retain just enough to reproduce a failure.
        if line.startswith("auth "):
            return reply
        if line == "status":
            keep = ("player", "ticks", "screen", "held", "target", "dimension", "chunks", "creative", "fps")
            reply = {k: reply.get(k) for k in keep}
        if line.startswith("simulation blocks"):
            reply = reply["counts"]
        if line == "screen":
            reply = {"slots": reply.get("slots", [])}
        self.log.append([line, reply])
        if line not in ("status", "chat-log 1") and not line.startswith("getblock"):
            print(line, str(reply)[:200], flush=True)
        return reply

    def status(self):
        status = self.send("status")
        if status["screen"] == "title" and any(line == "resume" for line, _ in self.log):
            raise RuntimeError("The game closed the connection during the expedition")
        return status

    def wait_ticks(self, ticks):
        target = self.send("simulation")["game_time"] + ticks
        until(lambda: self.send("simulation")["game_time"], lambda t: t >= target,
              f"server tick {target}", 40, 0.4)

    def dimension(self, dim, expected=None, seconds=160):
        def landed(s):
            player = s.get("player") or {}
            return (s["dimension"] == dim and player.get("on_ground")
                    and (not expected or math.dist(player["position"], expected) < 0.2))

        s = until(self.status, landed, f"landing in {dim} at {expected}", seconds, 1)
        print("Landed", dim, s["player"]["position"], flush=True)
        return s["player"]["position"]

    def gravity(self, expected):
        # Repeated gravity queries can have identical replies. Count only new
        # feedback for this pilot, even if another chat line arrives after it.
        since = self.send("events --limit 0")["last"]
        self.send("chat /attribute @s minecraft:gravity get")

        def replies():
            events = self.send(f"events --since {since}")["events"]
            return [e["text"] for e in events if e["event"] == "chat" and self.name in e["text"]]

        until(replies, lambda lines: any(abs(float(v) - expected) < 1e-6
                                        for line in lines for v in re.findall(r"-?\d+\.\d+", line)),
              f"expected gravity {expected} for {self.name}", 12)

    def photo(self, name):
        time.sleep(1)
        if not self.send(f"screenshot {self.out / name}.png").get("ok"):
            raise AssertionError(f"missing screenshot {name}")

    def landscape(self, name):
        self.send("key f1 tap")
        try:
            self.photo(name)
        finally:
            self.send("key f1 tap")

    def hand(self, item):
        self.send("chat /item replace entity @s weapon.mainhand with " + (item or "minecraft:air"))
        self.check_hand(item)

    def check_hand(self, item):
        until(self.status, lambda s: (s.get("held") or {}).get("item") == item,
              f"expected {item} in hand", 15)

    def click(self, target, block):
        x, y, z = self.status()["player"]["position"]
        look_at(self, (x, y + 1.62, z), target)
        until(self.status, lambda s: (s["target"] or {}).get("block") == block
              and s["target"].get("pos") == list(target), f"target {block} at {target}", 20)
        self.send("mouse right click")
        time.sleep(0.6)

    def block(self, at):
        return self.send("getblock " + coords(at))["block"]

    def charge(self, drive, level):
        until(lambda: self.block(drive), lambda b: "charge=" + level in b,
              f"drive did not reach {level}", 260, 2)

    def pad(self, dimension, ore, x):
        self.dimension(dimension, (8.5, 65, 8.5))
        if self.block((8, 64, 8)) != "create_quantum:landing_tile":
            raise AssertionError("no pad")
        self.send("look 0 -10")
        # A chart used in air shows the deposit's coordinates.
        self.send("mouse right click")
        name = "moon" if dimension == MOON else "belt"
        self.photo(name)
        self.landscape(name + "-sky")
        self.send("look -24 -2")
        self.landscape(name + "-terrain")
        until(lambda: self.send(f"simulation blocks {x-2} 30 {x-2} {x+2} 102 {x+2}"),
              lambda counts: counts.get(ore, 0) >= 4, "missing " + ore, 75, 2)
        self.gravity(0.08 / (6 if dimension == MOON else 10))


@contextlib.contextmanager
def world(exe, home, env, out, phase, save="Voyage", *, join_port=None):
    endpoint = home / (phase + ".json")
    name = GUEST if join_port is not None else "QuantumPilot"
    start = (["--server", f"127.0.0.1:{join_port}"] if join_port is not None else
             ["--world", save, "--creative", "--seed", "5"])
    args = [str(exe), "--game-dir", str(home), "--resources", str(home / "resources"),
            "--name", name, *start,
            "--width", "960", "--height", "540", "--render-distance", "4",
            "--control", "--no-pause", "--offscreen"]
    proc = subprocess.Popen(args, cwd=home, env=dict(env, TACHYON_GAME="1", HORIZON_CONTROL=str(endpoint)))
    pilot = None
    try:
        until(lambda: (proc.poll(), endpoint.is_file()), lambda r: r[0] is not None or r[1],
              "waiting for control socket", 480, 1)
        if proc.poll() is not None:
            raise RuntimeError(f"Tachyon exited with {proc.returncode}")
        pilot = Pilot(endpoint, time.time() + 10)
        pilot.name = name
        pilot.out = out
        until(pilot.status, lambda s: bool((s["player"] or {}).get("on_ground")),
              "loading world", 480, 2)
        pilot.send("resume")
        yield pilot
    except Exception:
        if pilot:
            with contextlib.suppress(Exception):
                pilot.send("chat-log 12")
                pilot.photo("failure")
        raise
    finally:
        if pilot:
            with contextlib.suppress(Exception):
                pilot.send("quit")
            (out / (phase + ".json")).write_text(json.dumps(pilot.log, indent=1), encoding="utf-8")
        try:
            proc.wait(timeout=90 if pilot else 2)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
    if proc.returncode:
        raise RuntimeError(f"Tachyon exited with {proc.returncode}")


def workshop(p):
    x, y, z = map(math.floor, p.dimension(HOME))
    y += 6
    base = (x + 0.5, y, z + 0.5)
    drive = (x, y, z + 3)
    motor = (x + 2, y, z + 3)
    source = (x - 2, y, z + 3)
    p.send(f"fill {x-5} {y-1} {z-2} {x+5} {y-1} {z+6} minecraft:smooth_stone")
    p.send(f"fill {x-5} {y} {z-2} {x+5} {y+6} {z+6} minecraft:air")
    p.send("chat /tp @s " + coords(base))
    p.dimension(HOME, base)
    p.send(f"setblock {coords(drive)} {DRIVE}[axis=x,charge=empty]")
    p.send(f"setblock {coords(motor)} {MOTOR}[axis=x,charge=empty]")
    p.hand("create_quantum:lunar_chart")
    p.click(drive, DRIVE)
    p.dimension(HOME, base)
    p.send(f"setblock {coords(source)} create:creative_motor[facing=east]")
    p.send(f"setblock {x-1} {y} {z+3} create:shaft[axis=x]")
    p.send(f"chat /data merge block {coords(source)} {{ScrollValue:256}}")
    p.charge(drive, "full")
    p.photo("workshop")
    p.landscape("machines")
    # Stop the shaft and stand above the drive, clear of the beam line.
    p.send(f"setblock {x-1} {y} {z+3} minecraft:air")
    top = (x + 0.5, y + 1, z + 3.5)
    p.send("chat /tp @s " + coords(top))
    p.dimension(HOME, top)
    coils = [(x + i, y, z + 3 + j) for i in (-1, 0, 1) for j in (-1, 0, 1) if i or j]
    for pos in coils[:-1]:
        p.send(f"setblock {coords(pos)} create_quantum:accelerator_coil")
    p.hand("minecraft:amethyst_shard")
    p.click(drive, DRIVE)
    p.check_hand("minecraft:amethyst_shard")
    p.charge(drive, "full")
    p.send(f"setblock {coords(coils[-1])} create_quantum:accelerator_coil")
    p.click(drive, DRIVE)
    p.check_hand("create_quantum:accelerated_crystal")
    p.charge(drive, "two")
    p.photo("accelerator")
    for pos in coils:
        p.send(f"setblock {coords(pos)} minecraft:air")
    p.send("chat /tp @s " + coords(base))
    p.dimension(HOME, base)
    p.send(f"setblock {x-1} {y} {z+3} create:shaft[axis=x]")
    p.charge(drive, "full")
    p.hand(EMPTY)
    p.click(drive, DRIVE)
    p.check_hand(CHARGED)
    p.click(motor, MOTOR)
    p.check_hand(EMPTY)
    until(lambda: p.block(motor), lambda b: "charge=empty" not in b, "motor did not start", 10)
    p.hand("create_quantum:lunar_chart")
    p.charge(drive, "full")
    p.send(f"setblock {coords(source)} minecraft:air")
    return base, drive


def depart(p):
    base, drive = workshop(p)
    p.click(drive, DRIVE)
    p.pad(MOON, "create_quantum:lunar_prism", 30)
    return base, drive


def cross_gap(p):
    # Project the ray from the hub over the void onto a level shelf.
    # Cover both standing and crouching eye heights.
    p.send("fill 7 65 13 9 68 40 minecraft:air")
    p.send("fill 7 64 28 9 64 40 minecraft:smooth_stone")
    p.send("chat /gamemode survival")
    until(p.status, lambda s: s["creative"] is False, "entering survival", 15)
    p.hand(CHARGED)
    p.wait_ticks(31)
    p.send("key shift down")
    try:
        p.send("look 0 -65")
        p.wait_ticks(5)
        p.send("mouse right click")
        p.wait_ticks(5)
        p.check_hand(CHARGED)
        p.dimension(BELT, (8.5, 65, 8.5))
        p.send("look 0 3.2")
        p.wait_ticks(5)
        p.send("mouse right click")
        p.check_hand(EMPTY)
    finally:
        p.send("key shift up")
    x, y, z = p.dimension(BELT)
    if abs(x - 8.5) > 0.2 or abs(y - 65) > 0.2 or not 28 <= z <= 41:
        raise AssertionError(f"wrong quantum leap destination {(x, y, z)}")
    p.send("look -90 12")
    p.photo("leap")
    p.landscape("crossing")


def lunar_relay(pilot, origin):
    pilot.hand(None)
    pilot.click((8, 65, 5), "create_quantum:return_relay")
    pilot.dimension(HOME, origin)
    pilot.gravity(0.08)


def finish(p, base, drive):
    p.dimension(MOON, (8.5, 65, 8.5))
    p.gravity(0.08 / 6)
    lunar_relay(p, base)
    p.charge(drive, "three")
    p.hand("create_quantum:belt_chart")
    p.wait_ticks(31)
    p.click(drive, DRIVE)
    p.pad(BELT, "create_quantum:stellar_ore", 40)
    cross_gap(p)
    p.hand("create_quantum:belt_chart")
    p.wait_ticks(31)
    p.send("look 0 -15")
    p.send("key shift down")
    try:
        p.wait_ticks(5)
        p.send("mouse right click")
        p.dimension(HOME, base)
    finally:
        p.send("key shift up")
    p.gravity(0.08)
    p.charge(drive, "one")
    p.photo("return")


COCKPIT = "create_quantum:rocket_cockpit"
TANK = "create_quantum:rocket_tank"
ENGINE = "create_quantum:rocket_engine"
PAD = "create_quantum:launch_pad"
BAY = "create_quantum:cargo_module"
CHART = "create_quantum:lunar_chart"


def cargo(p, at, count):
    p.send("chat /data get block " + coords(at) + " Items")

    def present(log):
        data = str(log)
        return ("gold_ingot" in data and "26" in data
                and re.search(r"count:\s*" + str(count) + r"\b", data))

    until(lambda: p.send("chat-log 1").get("chat"), present, "checking slot 26 of the cargo module", 15)


def rocket_at(p, pad):
    x, y, z = pad
    cockpit = x, y + 4, z
    until(lambda: p.block(cockpit), lambda b: b == COCKPIT, "waiting for powered descent", 90, 1)
    for pos, block in [((x, y + 1, z), ENGINE), ((x, y + 2, z), TANK + "[fuel=empty]"),
                       ((x + 1, y + 3, z), BAY), ((x, y + 3, z), TANK + "[fuel=empty]")]:
        if p.block(pos) != block:
            raise AssertionError(f"missing {block} at {pos}")
    return cockpit


def tower(p):
    x, y, z = map(math.floor, p.dimension(HOME))
    y += 10
    pad = x, y, z
    cockpit = x, y + 4, z
    tank = x, y + 2, z
    bay = x + 1, y + 3, z
    p.send(f"fill {x-8} {y} {z-8} {x+8} {y} {z+8} minecraft:polished_andesite")
    p.send(f"fill {x-8} {y+1} {z-8} {x+8} {y+36} {z+8} minecraft:air")
    p.send(f"fill {x-3} {y} {z-3} {x+3} {y} {z+3} create_quantum:landing_tile")
    for sx in (-3, 3):
        for sz in (-3, 3):
            p.send(f"setblock {x+sx} {y} {z+sz} create_quantum:apron_light")
    p.send(f"setblock {coords(pad)} {PAD}")
    p.send(f"setblock {x} {y+1} {z} {ENGINE}")
    p.send(f"setblock {coords(tank)} {TANK}[fuel=empty]")
    p.send(f"setblock {x} {y+3} {z} {TANK}[fuel=empty]")
    p.send(f"setblock {coords(bay)} {BAY}")
    p.send(f"setblock {coords(cockpit)} {COCKPIT}")
    for dx, dz, face in [(0, -1, "north"), (0, 1, "south"), (-1, 0, "west"), (1, 0, "east")]:
        p.send(f"setblock {x+dx} {y+1} {z+dz} create_quantum:rocket_fin[facing={face}]")
    p.send("chat /time set noon")
    p.send("chat /weather clear")
    p.send(f"chat /tp @s {x+0.5} {y+1} {z+3.5}")
    p.dimension(HOME, (x+0.5, y+1, z+3.5))
    # Use a real cell interaction, then prove a failed launch leaves both
    # the payload and the fuel intact. All flying happens in survival.
    p.send("chat /gamemode survival")
    until(p.status, lambda s: s["creative"] is False, "entering survival", 15)
    add_cargo(p, bay, before=0, amount=12)
    cargo(p, bay, 12)
    p.hand(CHARGED)
    p.click(tank, TANK)
    p.check_hand(EMPTY)
    p.hand("create_quantum:belt_chart")
    p.click(cockpit, COCKPIT)
    if p.block(cockpit) != COCKPIT or "fuel=full" not in p.block(tank):
        raise AssertionError("underfunded flight moved the rocket")
    cargo(p, bay, 12)
    p.hand(CHART)
    camera = (x+3.65, y+1, z+5.75)
    p.send("chat /tp @s " + coords(camera))
    p.dimension(HOME, camera)
    look_at(p, (camera[0], y+2.62, camera[2]), tank)
    p.landscape("rocket")
    launch = (x+0.5, y+1, z+3.5)
    p.send("chat /tp @s " + coords(launch))
    p.dimension(HOME, launch)
    # A software renderer can deliver just one or two frames per second.
    # Slow server time in the disposable level to measure the real climb
    # before the handoff completes. Keep the normal physics step and costs.
    p.send("chat /tick rate 5")
    p.click(cockpit, COCKPIT)
    until(lambda: p.block(cockpit), lambda b: b == "minecraft:air", "liftoff", 15, 0.25)
    if p.block(pad) != PAD or p.block(bay) != "minecraft:air":
        raise AssertionError("the pad moved or the cargo was left behind")
    p.send("key f5 tap")
    p.send("look -24 23")
    # The client follows the actual Aeronautics pilot seat, well above the tower.
    until(p.status, lambda s: s["dimension"] == HOME and s["player"]["position"][1] > y+9,
          "physical ascent with pilot", 70, 0.15)
    p.photo("instruments")
    p.landscape("ascent")
    p.send("key f5 tap")
    p.send("key f5 tap")
    # The four fins put the apron one block beyond the narrow capsule's.
    p.dimension(MOON, (8.5, 65, 11.5))
    p.send("chat /tick rate 20")
    p.send("look 180 -26")
    p.photo("descent")
    rocket_at(p, (8, 64, 8))
    cargo(p, (9, 67, 8), 12)
    p.gravity(0.08 / 6)
    p.send("chat /tp @s 10.5 65 4.5")
    p.dimension(MOON, (10.5, 65, 4.5))
    look_at(p, (10.5, 66.62, 4.5), (8, 66, 8))
    p.landscape("rocket-moon")
    p.send("chat /tp @s 8.5 65 10.5")
    p.dimension(MOON, (8.5, 65, 10.5))
    return pad


def add_cargo(p, bay, *, before, amount):
    """Load a new or previously flown module via the 27-slot player menu."""
    gold = "minecraft:gold_ingot"
    p.send(f"chat /item replace entity @s weapon.mainhand with {gold} {amount}")
    p.check_hand(gold)
    p.click(bay, BAY)
    until(p.status, lambda s: s["screen"] == "inventory", "opening the cargo module", 15)

    def menu():
        return {v["slot"]: v for v in p.send("screen").get("slots", [])}

    def holds(slots, slot, count):
        if slot not in slots:
            return False
        stack = slots[slot]
        if not count:
            return stack["item"] is None
        return stack.get("item") == gold and stack.get("count") == count

    loaded = until(menu, lambda slots: holds(slots, 326, before), f"{before} ingots in slot 26", 15)
    if {slot for slot in loaded if slot >= 300} != set(range(300, 327)):
        raise AssertionError("the landed module must expose all 27 cargo slots")
    source = next(slot for slot in range(9) if holds(loaded, slot, amount))
    p.send(f"click-slot {source}")
    p.send("click-slot 326")
    until(menu, lambda slots: holds(slots, 326, before + amount) and holds(slots, source, 0),
          "moving gold to the rocket via the cargo menu", 15)
    p.photo("cargo" if before else "cargo-pad")
    p.send("key esc tap")
    until(p.status, lambda s: s["screen"] == "playing", "closing cargo", 15)


def fly_home(p, pad):
    p.dimension(MOON, (8.5, 65, 10.5))
    cockpit = rocket_at(p, (8, 64, 8))
    cargo(p, (9, 67, 8), 12)
    # Change the manifest on the Moon. A reconstructed template would lose it.
    p.send("chat /gamemode survival")
    until(p.status, lambda s: s["creative"] is False, "survival after reopening", 15)
    add_cargo(p, (9, 67, 8), before=12, amount=7)
    cargo(p, (9, 67, 8), 19)
    p.hand(CHART)
    p.click(cockpit, COCKPIT)
    x, y, z = pad
    p.dimension(HOME, (x+0.5, y+1, z+3.5))
    rocket_at(p, pad)
    cargo(p, (x+1, y+3, z), 19)
    p.gravity(0.08)
    p.send("look 180 -10")
    p.photo("rocket-home")


def manual_and_belt(p, pad):
    """Fly by hand, recharge through a real shaft, then use both tanks."""
    x, y, z = pad
    cockpit = x, y+4, z
    lower, upper = (x, y+2, z), (x, y+3, z)
    bay = x+1, y+3, z
    exit_point = x+0.5, y+1, z+3.5
    p.hand(CHARGED)
    p.click(lower, TANK)
    p.check_hand(EMPTY)
    p.hand(None)
    p.click(cockpit, COCKPIT)
    until(lambda: p.block(cockpit), lambda b: b == "minecraft:air", "manual pilot seat", 15)
    p.send("key space down")
    try:
        until(p.status, lambda s: s["player"]["position"][1] > y+10,
              "manual thrust", 60, 0.15)
    finally:
        p.send("key space up")
    p.send("key f5 tap")
    p.send("look 150 22")
    p.landscape("manual")
    p.send("key f5 tap")
    p.send("key f5 tap")
    p.send("key c down")
    try:
        until(p.status, lambda s: s["player"]["position"][1] <= y+4.7,
              "manual descent", 90, 0.2)
        p.wait_ticks(12)
    finally:
        p.send("key c up")
    # Exercise the same native InputKeyEvent as a normal window press.
    p.send("key x tap")
    p.dimension(HOME, exit_point, 20)
    until(lambda: p.block(lower), lambda b: b == TANK + "[fuel=partial]",
          "manual flight should spend some but not all of a cell", 15)
    cargo(p, bay, 19)

    # The drive is under the pad. The shaft and motor are below the floor.
    drive, motor = (x, y-1, z), (x-2, y-1, z)
    p.send(f"setblock {coords(drive)} {DRIVE}[axis=x,charge=empty]")
    p.hand("create:wrench")
    p.click(lower, TANK)
    if p.block(lower) != TANK + "[fuel=partial]":
        raise AssertionError("empty drive changed a partial tank")
    p.send(f"setblock {coords(motor)} create:creative_motor[facing=east]")
    p.send(f"setblock {x-1} {y-1} {z} create:shaft[axis=x]")
    p.send(f"chat /data merge block {coords(motor)} {{ScrollValue:256}}")
    p.charge(drive, "full")
    p.send(f"setblock {coords(motor)} minecraft:air")
    p.wait_ticks(5)
    for at, gauge in [(lower, "three"), (upper, "one")]:
        p.click(at, TANK)
        until(lambda: p.block(at), lambda b: b == TANK + "[fuel=full]", "pad refuel", 15)
        until(lambda: p.block(drive), lambda b: "charge=" + gauge in b, "refuel debit", 15)
        p.check_hand("create:wrench")
    p.photo("refuel")
    p.hand("create_quantum:belt_chart")
    p.click(cockpit, COCKPIT)
    p.dimension(BELT, (8.5, 65, 11.5))
    seat = rocket_at(p, (8, 64, 8))
    cargo(p, (9, 67, 8), 19)
    p.gravity(0.08 / 10)
    p.send("chat /tp @s 10.5 65 4.5")
    p.dimension(BELT, (10.5, 65, 4.5))
    look_at(p, (10.5, 66.62, 4.5), (8, 66, 8))
    p.landscape("rocket-belt")
    p.send("chat /tp @s 8.5 65 10.5")
    p.dimension(BELT, (8.5, 65, 10.5))
    p.click(seat, COCKPIT)
    p.dimension(HOME, exit_point)
    rocket_at(p, pad)
    cargo(p, bay, 19)
    p.gravity(0.08)


def scratch():
    home = Path(tempfile.mkdtemp(prefix="quantum-")).resolve()
    print("Test home", home, flush=True)
    env = dict(os.environ, HORIZON_HOME=str(home), HORIZON_NO_AUDIO="1",
               HORIZON_LAUNCHER_NO_SELF_UPDATE="1", HORIZON_NO_HEARTBEAT="1", HORIZON_NO_DISCORD="1")
    for name in ("HORIZON_LAUNCHER_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME",
                 "HORIZON_LAUNCHER_TRASH", "HORIZON_LAUNCHER_CLIPBOARD", "HORIZON_LAUNCHER_DESKTOP"):
        env[name] = str(home / name)
    for key in ("TACHYON_GAME", "TACHYON_FETCH", "TACHYON_IMPORT", "TACHYON_SNAPSHOTS"):
        env.pop(key, None)
    # Keep the first-run movement tutorial clear of the flight instruments.
    (home / "options.txt").write_text("tutorialStep:none\n", encoding="utf-8")
    return home, env


def lan_returns(exe, home, env, out):
    guest_home, guest_env = scratch()
    for folder in ("resources", "horizon-mods"):
        shutil.copytree(home / folder, guest_home / folder)
    with world(exe, home, env, out, "lan-host", "LanVoyage") as host:
        base, drive = workshop(host)
        port = host.send("lan open 0 commands")["port"]

        def guest_record():
            return next((g for g in host.send("lan status")["guests"] if g["name"] == GUEST), None)

        with world(exe, guest_home, guest_env, out, "lan-guest", join_port=port) as guest:
            # Change sides on the second trip: a stale saved departure must not pass.
            for rejoin, dx, after_guest, after_both in [
                (False, -2, "three", "two"),
                (True, 2, "one", "empty"),
            ]:
                if rejoin:
                    host.wait_ticks(31)  # The guest's last return also starts a cooldown.
                other = (base[0] + dx, base[1], base[2])
                guest.send("chat /tp @s " + coords(other))
                guest.dimension(HOME, other)
                guest.hand(CHART)
                guest.click(drive, DRIVE)
                guest.dimension(MOON, (8.5, 65, 8.5))
                guest.gravity(0.08 / 6)
                # Keep the landing tile clear so the two players cannot push each other.
                guest.send("chat /tp @s 10.5 65 8.5")
                guest.dimension(MOON, (10.5, 65, 8.5))
                host.dimension(HOME, base)
                host.gravity(0.08)
                host.charge(drive, after_guest)
                host.hand(CHART)
                host.click(drive, DRIVE)
                host.dimension(MOON, (8.5, 65, 8.5))
                host.gravity(0.08 / 6)
                host.wait_ticks(31)
                if rejoin:
                    guest.send("disconnect")
                    until(guest_record, lambda g: g is None, "guest leaving the server")
                else:
                    host.photo("lan-moon")
                lunar_relay(host, base)
                host.charge(drive, after_both)
                if rejoin:
                    guest.send(f"connect 127.0.0.1:{port} {GUEST}")
                    until(guest_record, lambda g: g and g["loaded"], "guest rejoining the server", 160)
                    guest.send("resume")
                guest.dimension(MOON, (10.5, 65, 8.5))
                guest.gravity(0.08 / 6)
                if rejoin:
                    guest.photo("lan-rejoin")
                lunar_relay(guest, other)
                host.dimension(HOME, base)
                host.gravity(0.08)
                host.charge(drive, after_both)
                print("LAN pilots returned to distinct origins", base, other, flush=True)
            host.photo("lan-return")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    route = parser.add_mutually_exclusive_group()
    route.add_argument("--rockets-only", action="store_true")
    route.add_argument("--large", action="store_true", help="Fly the large block-by-block test drawing")
    route.add_argument("--modular", action="store_true", help="Fly and re-stack a two-stage vehicle with a new payload")
    route.add_argument("--lan", action="store_true", help="Check LAN return sites, lunar rejoin and shared energy")
    for arg in ("exe", "resources", "out", "--jar", "--aero-jar"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    out.mkdir(exist_ok=True, parents=True)
    home, env = scratch()
    resources = home / "resources"
    shutil.copytree(args.resources, resources, ignore=shutil.ignore_patterns("tachyon-mods"))
    shutil.copytree(exe.parent / "resources/tachyon-mods", resources / "tachyon-mods")
    (home / "cache").mkdir()
    if args.jar:
        shutil.copyfile(args.jar, home / "cache/create-1.21.1-6.0.10.jar")
    if args.aero_jar:
        shutil.copyfile(args.aero_jar, home / "cache/create-aeronautics-bundled-1.21.1-1.3.3.jar")
    try:
        subprocess.run([str(exe), "--game-dir", str(home), "--resources", str(resources)], cwd=home,
                       env=dict(env, TACHYON_FETCH="create"), check=True, timeout=300)
        if args.lan:
            lan_returns(exe, home, env, out)
            return
        if not (args.rockets_only or args.large or args.modular):
            with world(exe, home, env, out, "depart") as p:
                base, drive = depart(p)
            with world(exe, home, env, out, "reopen") as p:
                finish(p, base, drive)
        subprocess.run([str(exe), "--game-dir", str(home), "--resources", str(resources)], cwd=home,
                       env=dict(env, TACHYON_FETCH="aeronautics"), check=True, timeout=300)
        for package in ("create", "simulated", "aeronautics", "offroad"):
            if not (home / "horizon-mods" / package / "horizon-mod.toml").is_file():
                raise RuntimeError(f"Missing imported package {package}")
        if args.large or args.modular:
            import garuda

            phase, save, drawing = (("modular", "Cakra", "Cakra-42.json") if args.modular
                                    else ("heavy", "Garuda", "Garuda-36.json"))
            with world(exe, home, env, out, phase, save) as p:
                pad = garuda.run(sys.modules[__name__], p, exe.parent / drawing)
            print("Large vehicle returned with its cargo and both recovery stages", pad)
            return
        with world(exe, home, env, out, "launch", "Rocket") as p:
            pad = tower(p)
        with world(exe, home, env, out, "touchdown", "Rocket") as p:
            fly_home(p, pad)
            manual_and_belt(p, pad)
    except Exception:
        for path in ("tachyon-import.txt", "tachyon-last-error.txt", "logs/latest.log"):
            log = home / path
            if log.exists():
                lines = log.read_text(encoding="utf-8", errors="replace").splitlines()
                for line in lines:
                    if any(needle in line for needle in ("Aeronautics:", "Integrated connection ended",
                                                        "panic", "disconnected:", "vessel save")):
                        print(line[:350])
                print("\n".join(lines[-22:]))
        for path in home.glob("saves/**/vessels-v1.json"):
            state = json.loads(path.read_text(encoding="utf-8"))
            for ship in state.get("vessels", {}).values():
                print("Saved rocket", ship.get("dimension"), ship["body"].get("position"),
                      (ship.get("guidance") or {}).get("phase"))
        raise
    print("Quantum checks passed: saved lunar cargo, manual flight, pad charging and asteroid cargo.")


if __name__ == "__main__":
    main()
