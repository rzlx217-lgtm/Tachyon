"""Play Quantum Voyages in a throwaway Tachyon world via its local control socket.

python .github/tachyon/quantum.py DIST/Tachyon.exe RESOURCES OUT [--jar CREATE_JAR]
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
import tempfile
import time

from scene import Control, look_at


HOME = "minecraft:overworld"
MOON = "create_quantum:moon"
BELT = "create_quantum:asteroid_belt"
DRIVE = "create_quantum:quantum_drive"
MOTOR = "create_quantum:quantum_motor"
EMPTY = "create_quantum:quantum_cell"
CHARGED = "create_quantum:charged_cell"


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
            keep = ("player", "ticks", "screen", "held", "target", "dimension", "chunks", "creative")
            reply = {k: reply.get(k) for k in keep}
        if line.startswith("simulation blocks"):
            reply = reply["counts"]
        self.log.append([line, reply])
        if line not in ("status", "chat-log 1") and not line.startswith("getblock"):
            print(line, str(reply)[:200], flush=True)
        return reply

    def status(self):
        return self.send("status")

    def wait_ticks(self, ticks):
        target = self.send("simulation")["game_time"] + ticks
        until(lambda: self.send("simulation")["game_time"], lambda t: t >= target,
              f"server tick {target}", 40, 0.4)

    def dimension(self, dim, expected=None, seconds=100):
        def landed(s):
            player = s.get("player") or {}
            return (s["dimension"] == dim and player.get("on_ground")
                    and (not expected or math.dist(player["position"], expected) < 0.2))

        s = until(self.status, landed, f"landing in {dim} at {expected}", seconds, 1)
        print("Landed", dim, s["player"]["position"], flush=True)
        return s["player"]["position"]

    def gravity(self, expected):
        self.send("chat /attribute @s minecraft:gravity get")
        until(lambda: self.send("chat-log 1").get("chat"),
              lambda lines: any(abs(float(v) - expected) < 1e-6
                                for v in re.findall(r"\d+\.\d+", str(lines))),
              f"expected gravity {expected}", 12)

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
        until(self.status, lambda s: (s["target"] or {}).get("block") == block,
              f"target {block}", 20)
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
def world(exe, home, env, out, phase):
    endpoint = home / (phase + ".json")
    args = [str(exe), "--game-dir", str(home), "--resources", str(home / "resources"),
            "--name", "QuantumPilot", "--world", "Voyage", "--creative", "--seed", "5",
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


def depart(p):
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
    p.hand(EMPTY)
    p.click(drive, DRIVE)
    p.check_hand(CHARGED)
    p.click(motor, MOTOR)
    p.check_hand(EMPTY)
    until(lambda: p.block(motor), lambda b: "charge=empty" not in b, "motor did not start", 10)
    p.hand("create_quantum:lunar_chart")
    p.charge(drive, "full")
    p.send(f"setblock {coords(source)} minecraft:air")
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


def finish(p, base, drive):
    p.dimension(MOON, (8.5, 65, 8.5))
    p.gravity(0.08 / 6)
    p.hand(None)
    p.click((8, 65, 5), "create_quantum:return_relay")
    p.dimension(HOME, base)
    p.gravity(0.08)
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("exe", "resources", "out", "--jar"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    out.mkdir(exist_ok=True, parents=True)
    home = Path(tempfile.mkdtemp(prefix="quantum-")).resolve()
    print("Test home", home, flush=True)
    env = dict(os.environ, HORIZON_HOME=str(home), HORIZON_NO_AUDIO="1",
               HORIZON_LAUNCHER_NO_SELF_UPDATE="1", HORIZON_NO_HEARTBEAT="1", HORIZON_NO_DISCORD="1")
    for name in ("HORIZON_LAUNCHER_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME",
                 "HORIZON_LAUNCHER_TRASH", "HORIZON_LAUNCHER_CLIPBOARD", "HORIZON_LAUNCHER_DESKTOP"):
        env[name] = str(home / name)
    for key in ("TACHYON_GAME", "TACHYON_FETCH", "TACHYON_IMPORT", "TACHYON_SNAPSHOTS"):
        env.pop(key, None)
    resources = home / "resources"
    shutil.copytree(args.resources, resources, ignore=shutil.ignore_patterns("tachyon-mods"))
    shutil.copytree(exe.parent / "resources/tachyon-mods", resources / "tachyon-mods")
    if args.jar:
        (home / "cache").mkdir()
        shutil.copyfile(args.jar, home / "cache/create-1.21.1-6.0.10.jar")
    try:
        subprocess.run([str(exe), "--resources", str(resources)], cwd=home,
                       env=dict(env, TACHYON_FETCH="create"), check=True, timeout=300)
        with world(exe, home, env, out, "depart") as p:
            base, drive = depart(p)
        with world(exe, home, env, out, "reopen") as p:
            finish(p, base, drive)
    except Exception:
        for path in ("tachyon-import.txt", "tachyon-last-error.txt", "logs/latest.log"):
            log = home / path
            if log.exists():
                print(log.read_text(encoding="utf-8", errors="replace")[-4500:])
        raise
    print("Both journeys and a saved-world round trip passed.")


if __name__ == "__main__":
    main()
