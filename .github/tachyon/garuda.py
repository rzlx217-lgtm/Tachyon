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
    expected = {"Cakra-42": 1178, "Garuda-36": 1055}[drawing["name"]]
    if len(grid) != expected or grid.pop((0, 2, 3)) != COMPUTER:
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
    drawing = json.loads(path.read_text(encoding="utf-8"))
    tandem = drawing["name"] == "Cakra-42"
    height, split = (42, 22) if tandem else (36, 0)
    full_size, after_sides, orbital = (1180, 890, 349) if tandem else (1055, 765, 765)
    charges = 5 if tandem else 4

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
        # A stage cannot draw from the tanks of the other stage.
        heights = range(3, 11)
        if tandem:
            heights = range(3, 7) if base == BERTH else (3, 4, 5, 25, 26, 27, 28)

        def read():
            return [get(at(base, 0, y, 0)) for y in heights]

        def filled(s):
            full, empty = q.TANK + "[fuel=full]", q.TANK + "[fuel=empty]"
            if tandem and base != BERTH and s[:3].count(full) != min(count, 3):
                return False
            return s.count(full) == count and s.count(empty) == len(heights) - count

        q.until(read, filled, f"exactly {count} full tanks", 35)

    def boxes_at(pad, y, swap=False):
        for dz in (-3, 3):
            pos = at(pad, 0, y, dz)
            color = "white" if dz < 0 else "cyan" if swap else "gray"
            exact(pos, f"minecraft:{color}_shulker_box[facing=up]")
        q.cargo(p, at(pad, 0, y, 3), 17 if swap else 11)

    x, y, z = map(math.floor, p.dimension(q.HOME))
    base = (x, y + 12, z)

    def loc(*delta):
        return at(base, *delta)

    pad, computer, hatch = base, loc(0, 2, 3), loc(0, 3, 3)
    bay, seat, chamber = loc(1, split + 3, 3), loc(0, height, 0), loc(0, 2, 2)
    floor = loc(0.5, 1, 6.5)
    drive = loc(0, -1, 0)
    motor = loc(-2, -1, 0)
    print("Heavy pad", base)
    fill(loc(-10, 0, -10), loc(10, 0, 10), "minecraft:polished_andesite")
    fill(loc(-8, 1, -8), loc(8, height + 52, 8), "minecraft:air")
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
    for lo, hi, state in boxes(drawing):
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
    if tandem:
        exact(loc(0, 22, 0), "create_quantum:interstage")
        for dz, color in [(-3, "white"), (3, "gray")]:
            exact(loc(0, 26, dz), "create_quantum:payload_rack")
            block(loc(0, 27, dz), f"minecraft:{color}_shulker_box[facing=up]")
        p.send(f"chat /item replace block {q.coords(loc(0, 27, 3))} container.26 with minecraft:gold_ingot 11")
        boxes_at(base, 27)
    camera = loc(14.5, 9, 31.5)
    fill(loc(12, 8, 29), loc(16, 8, 33), "minecraft:polished_andesite")
    tp(q.HOME, camera)
    look_at(p, at(camera, 0, 1.62, 0), loc(0, 17, 0))
    p.landscape("cakra" if tandem else "garuda")
    tp(q.HOME, floor)
    p.send("chat /gamemode survival")
    q.until(p.status, lambda s: s["creative"] is False, "survival", 20)
    p.hand(COMPUTER)
    p.click(chamber, CHAMBER)
    exact(computer, COMPUTER)
    p.check_hand(None)
    p.photo("computer")
    p.click(computer, COMPUTER)
    wait_chat(fr"{full_size} blocks")
    wait_chat(r"20000 QE.*28000 QE" if tandem else r"16000 QE.*32000 QE")
    p.photo("survey")
    tap("escape")
    p.charge(drive, "full")
    p.hand("create:wrench")
    for i in range(charges):
        if i in (2, 4):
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
    tanks(base, charges)
    block(loc(0, 2, 0), CHAMBER)
    exact(loc(0, 2, 0), CHAMBER)

    # Board from the actual low hatch. Space starts the clock, not an automatic trip.
    p.click(hatch, HATCH)
    exact(seat, "minecraft:air")
    exact(pad, q.PAD)
    deck = seat[1] - 7.61
    altitude(q.HOME, deck - 0.25)
    status(fr"READY.*Manual.*{full_size} blocks.*2 boosters")
    tap("f5")
    p.send("look 155 24")
    p.photo("armed")
    tap("space")
    p.photo("countdown")
    altitude(q.HOME, deck+12.1)
    status(r"SEPARATE.*Manual")
    p.landscape("liftoff")
    tap("y")
    status(fr"{after_sides} blocks.*0 boosters")
    p.photo("separation")
    p.send("key space down")
    try:
        altitude(q.HOME, deck+27)
    finally:
        p.send("key space up")
    if tandem:
        status(r"STAGE II.*Manual.*890 blocks")
        p.photo("interstage")
        tap("y")
        # The first /status can reach the server one tick before separation.
        # Sample fresh telemetry instead of rereading the same stale chat entry.
        def recovery():
            p.send("chat /aero status")
            return p.send("chat-log 6")["chat"]
        q.until(recovery, lambda lines: re.search(r"RECOVERY.*349 blocks.*8000 QE", str(lines)),
                "waiting for upper stack and recovering first stage", 25, 0.6)
        p.photo("lower-release")
    altitude(q.HOME, deck + 76)
    p.landscape("climb")
    altitude(ORBIT, 120)
    p.send("look 178 18")
    status(fr"ORBIT.*Manual.*{orbital} blocks")
    p.photo("orbit")
    p.landscape("earth")
    p.send("key w down")
    try:
        time.sleep(0.9)
    finally:
        p.send("key w up")
    status(r"Ap [3-9][0-9][0-9] m|Ap [1-9][0-9]{3,} m|Ap 2[1-9][0-9] m")
    tap("r")
    status(r"×4")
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
    altitude(q.MOON, BERTH[1] + height - split + 1)
    p.send("look 155 29")
    p.photo("approach")
    p.dimension(q.MOON, at(BERTH, 0.5, 1, 5.5), 180)
    exact(at(BERTH, 0, height - split, 0), q.COCKPIT)
    exact(at(BERTH, 6, 1, 0), "minecraft:air")
    q.cargo(p, at(BERTH, 1, 3, 3), 23)
    tanks(BERTH, 0)
    tap("f5")
    tap("f5")
    p.send("look 180 -45")
    p.landscape("lunar-deck")
    p.gravity(0.08/6)
    if tandem:
        boxes_at(BERTH, 5)
        rack = at(BERTH, 0, 5, 3)
        block(rack, "minecraft:air")
        exact(rack, "minecraft:air")
        block(rack, "minecraft:cyan_shulker_box[facing=up]")
        p.send(f"chat /item replace block {q.coords(rack)} container.26 with minecraft:gold_ingot 17")
        boxes_at(BERTH, 5, True)
        p.photo("payload-swap")
    # The paid return must work with an empty tank and no chart.
    p.hand(None if tandem else q.CHART)
    p.click(at(BERTH, 0, 3, 3), HATCH)
    exact(at(BERTH, 0, height - split, 0), "minecraft:air")
    altitude(q.MOON, BERTH[1] + height - split - 8)
    status(fr"READY.*Manual.*{orbital} blocks")
    tap("g")
    altitude(ORBIT, 120)
    status(r"ORBIT.*Assisted.*0 QE")
    p.photo("orbit-home")
    p.dimension(q.HOME, loc(0.5, 1, 5.5), 260)
    exact(seat, q.COCKPIT)
    for dx in (-6, 6):
        exact(loc(dx, 1, 0), q.ENGINE, 90)
    q.cargo(p, bay, 23)
    tanks(base, 0)
    if tandem:
        exact(loc(0, 22, 0), "create_quantum:interstage")
        boxes_at(base, 27, True)
    p.gravity(0.08)
    p.hand(None)
    p.click(computer, COMPUTER)
    wait_chat(fr"{full_size} blocks")
    tap("escape")
    tp(q.HOME, camera)
    look_at(p, at(camera, 0, 1.62, 0), loc(0, 17, 0))
    p.landscape("recovered")
    return base
