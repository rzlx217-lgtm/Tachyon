"""Exercise a custom large build in a disposable test level. This file is never shipped."""

import itertools
import json
import math
import re
import time

from scene import look_at


ORBIT = "create_quantum:orbit"
COMPUTER = "create_quantum:flight_computer"
HATCH = "create_quantum:boarding_hatch"
CHAMBER = "create_quantum:pressure_chamber"
BERTH = (8, 64, -24)


def at(base, *d):
    return tuple(a + b for a, b in zip(base, d, strict=True))


def boxes(drawing):
    """Coalesce identical adjacent test cells for the control socket."""
    grid = {}
    for y, layer in enumerate(drawing["layers"], 1):
        for z, row in enumerate(layer, -7):
            for x, symbol in enumerate(row, -7):
                if symbol != ".":
                    grid[x, y, z] = "create_quantum:" + drawing["parts"][symbol]
    if len(grid) != 1055 or grid.pop((0, 2, 3)) != COMPUTER:
        raise AssertionError("Unexpected airframe drawing")
    while grid:
        lo = min(grid)
        hi = list(lo)
        state = grid[lo]

        def cells():
            return itertools.product(*(range(a, b + 1) for a, b in zip(lo, hi, strict=True)))

        for axis in (1, 0, 2):
            hi[axis] += 1
            while all(grid.get(k) == state for k in cells()):
                hi[axis] += 1
            hi[axis] -= 1
        for k in cells():
            del grid[k]
        yield lo, tuple(hi), state


def run(q, p, path):
    def get(pos):
        return p.block(pos)

    def exact(pos, state, seconds=30):
        q.until(lambda: get(pos), lambda s: s == state, f"{state} at {pos}", seconds)

    def tp(dimension, point):
        p.send("chat /tp @s " + q.coords(point))
        p.dimension(dimension, point)

    def block(pos, name):
        p.send(f"setblock {q.coords(pos)} {name}")

    def fill(lo, hi, name):
        p.send(f"fill {q.coords(lo)} {q.coords(hi)} {name}")

    def wait_chat(pattern):
        return q.until(lambda: p.send("chat-log 6")["chat"], lambda lines: re.search(pattern, str(lines), re.I),
                       f"waiting for {pattern}", 25, 0.8)

    def status(pattern):
        p.send("chat /aero status")
        return wait_chat(pattern)

    def altitude(dim, y):
        q.until(p.status, lambda s: s.get("dimension") == dim and s.get("player")
                and s["player"]["position"][1] > y, f"pilot above {y} in {dim}", 165, 0.24)

    def tap(key):
        p.send("key " + key + " tap")

    def tanks(base, count):
        def read():
            return [get(at(base, 0, y, 0)) for y in range(3, 11)]

        q.until(read, lambda s: s.count(q.TANK + "[fuel=full]") == count
                and s.count(q.TANK + "[fuel=empty]") == 8 - count,
                f"exactly {count} full tanks", 35)

    x, y, z = map(math.floor, p.dimension(q.HOME))
    base = (x, y + 12, z)

    def loc(*delta):
        return at(base, *delta)

    pad, computer, hatch = base, loc(0, 2, 3), loc(0, 3, 3)
    bay, seat, chamber = loc(1, 3, 3), loc(0, 36, 0), loc(0, 2, 2)
    floor = loc(0.5, 1, 6.5)
    drive = loc(0, -1, 0)
    motor = loc(-2, -1, 0)
    print("Heavy pad", base)
    fill(loc(-10, 0, -10), loc(10, 0, 10), "minecraft:polished_andesite")
    fill(loc(-8, 1, -8), loc(8, 88, 8), "minecraft:air")
    fill(loc(-8, 0, -8), loc(8, 0, 8), "create_quantum:landing_tile")
    for dx, dz in itertools.product([-8, 8], repeat=2):
        block(loc(dx, 0, dz), "create_quantum:apron_light")
    block(pad, q.PAD)
    p.send("chat /time set noon")
    p.send("chat /weather clear")
    tp(q.HOME, floor)
    block(drive, q.DRIVE + "[axis=x,charge=empty]")
    block(motor, "create:creative_motor[facing=east]")
    block(loc(-1, -1, 0), "create:shaft[axis=x]")
    p.send(f"chat /data merge block {q.coords(motor)} {{ScrollValue:256}}")
    for lo, hi, state in boxes(json.loads(path.read_text(encoding="utf-8"))):
        if state == q.TANK:
            state += "[fuel=empty]"
        if lo == hi:
            block(loc(*lo), state)
        else:
            fill(loc(*lo), loc(*hi), state)
    exact(seat, q.COCKPIT)
    exact(hatch, HATCH)
    exact(computer, "minecraft:air")
    p.send(f"chat /item replace block {q.coords(bay)} container.26 with minecraft:gold_ingot 23")
    q.cargo(p, bay, 23)
    camera = loc(14.5, 9, 31.5)
    fill(loc(12, 8, 29), loc(16, 8, 33), "minecraft:polished_andesite")
    tp(q.HOME, camera)
    look_at(p, at(camera, 0, 1.62, 0), loc(0, 17, 0))
    p.landscape("garuda")
    tp(q.HOME, floor)
    p.send("chat /gamemode survival")
    q.until(p.status, lambda s: s["creative"] is False, "survival", 20)
    p.hand(COMPUTER)
    p.click(chamber, CHAMBER)
    exact(computer, COMPUTER)
    p.check_hand(None)
    p.photo("computer")
    p.click(computer, COMPUTER)
    wait_chat(r"1055 blocks")
    wait_chat(r"16000 QE.*32000 QE")
    p.charge(drive, "full")
    p.hand("create:wrench")
    for i in range(4):
        if i == 2:
            p.charge(drive, "full")
        p.click(computer, COMPUTER)
        tanks(base, i + 1)
    p.hand(q.CHART)
    block(loc(0, 2, 0), "minecraft:air")
    p.click(hatch, HATCH)
    wait_chat(r"loose hardware|chamber|engine deck|feed interrupted")
    exact(seat, q.COCKPIT)
    exact(loc(0, 1, 0), q.ENGINE)
    q.cargo(p, bay, 23)
    tanks(base, 4)
    block(loc(0, 2, 0), CHAMBER)
    exact(loc(0, 2, 0), CHAMBER)

    # Board from the actual low hatch. Space starts the clock, not an automatic trip.
    p.click(hatch, HATCH)
    exact(seat, "minecraft:air")
    exact(pad, q.PAD)
    altitude(q.HOME, seat[1] - 1)
    status(r"READY.*Manual.*1055 blocks.*2 boosters")
    tap("f5")
    p.send("look 155 24")
    p.photo("armed")
    tap("space")
    p.photo("countdown")
    altitude(q.HOME, seat[1]+12.1)
    status(r"SEPARATE.*Manual")
    p.landscape("liftoff")
    tap("j")
    status(r"765 blocks.*0 boosters")
    p.photo("separation")
    p.send("key space down")
    try:
        altitude(q.HOME, seat[1]+27)
    finally:
        p.send("key space up")
    altitude(ORBIT, 124)
    p.send("look 178 18")
    status(r"ORBIT.*Manual.*765 blocks")
    p.photo("orbit")
    p.landscape("earth")
    p.send("key w down")
    try:
        time.sleep(0.9)
    finally:
        p.send("key w up")
    status(r"Ap [3-9][0-9][0-9] m|Ap [1-9][0-9]{3,} m|Ap 2[1-9][0-9] m")
    tap("r")
    status(r"×8")
    tap("r")
    tap("g")
    status(r"ORBIT.*Assisted")
    p.photo("transfer")
    tap("g")
    p.send("chat /aero status")
    p.send("chat /aero status")
    q.until(lambda: p.send("chat-log 2")["chat"], lambda text: "Manual" in str(text),
            "taking control back in orbit", 25)
    tap("g")
    altitude(q.MOON, 101)
    p.send("look 155 29")
    p.photo("approach")
    p.dimension(q.MOON, at(BERTH, 0.5, 1, 5.5), 180)
    exact(at(BERTH, 0, 36, 0), q.COCKPIT)
    exact(at(BERTH, 6, 1, 0), "minecraft:air")
    q.cargo(p, at(BERTH, 1, 3, 3), 23)
    tanks(BERTH, 0)
    tap("f5")
    tap("f5")
    p.send("look 180 -45")
    p.landscape("lunar-deck")
    p.gravity(0.08/6)
    p.hand(q.CHART)
    p.click(at(BERTH, 0, 3, 3), HATCH)
    exact(at(BERTH, 0, 36, 0), "minecraft:air")
    altitude(q.MOON, 99)
    status(r"READY.*Manual.*765 blocks")
    tap("g")
    altitude(ORBIT, 124)
    status(r"ORBIT.*Assisted.*0 QE")
    p.photo("orbit-home")
    p.dimension(q.HOME, loc(0.5, 1, 5.5), 260)
    exact(seat, q.COCKPIT)
    for dx in (-6, 6):
        exact(loc(dx, 1, 0), q.ENGINE, 90)
    q.cargo(p, bay, 23)
    tanks(base, 0)
    p.gravity(0.08)
    p.hand(None)
    p.click(computer, COMPUTER)
    wait_chat(r"1055 blocks")
    tp(q.HOME, camera)
    look_at(p, at(camera, 0, 1.62, 0), loc(0, 17, 0))
    p.landscape("recovered")
    return base
