"""Run the existing rocket test, retaining a short server-side diagnostic on failure."""
import contextlib
import json
import time

import quantum


original = quantum.world


def diagnose(home):
    for path in [home / "logs/latest.log", *home.glob("crash-reports/*.txt")]:
        if path.is_file():
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
            print(path.name, len(lines), "lines")
            if path.parent.name == "crash-reports":
                print("\n".join(lines[:25]))
            for line in lines:
                if any(word in line.lower() for word in (
                    "disconnect", "integrated server", "integrated connection ended",
                    "payload", "channel", "link closed", "pressure", "duration",
                    "timeout", "timed out", "exception", "queue full", "crash", "panic",
                    "aeronautics:", "vessel", "falling too", "moved too", "server stopped",
                )) and "unknown load conditions" not in line:
                    print(line[:250])
    for path in home.glob("saves/**/vessels-v1.json"):
        vessels = json.loads(path.read_text(encoding="utf-8")).get("vessels", {})
        for vid, v in vessels.items():
            g = v.get("guidance") or {}
            print("Vessel", vid, v.get("dimension"), "pos", v["body"].get("position"),
                  "phase", g.get("phase"), "ticks", g.get("ticks"), "dest", g.get("destination"))


@contextlib.contextmanager
def world(exe, home, env, out, phase, save):
    try:
        with original(exe, home, dict(env, RUST_BACKTRACE="1"), out, phase, save) as pilot:
            start = time.monotonic()
            send = pilot.send

            def trace(cmd):
                result = send(cmd)
                if cmd == "status":
                    where = (result.get("player") or {}).get("position", [])
                    print(f"{time.monotonic()-start:.2f}s", "client tick", result.get("ticks"),
                          result.get("dimension"), result.get("screen"), where, flush=True)
                return result

            pilot.send = trace
            try:
                yield pilot
            except AssertionError:
                if phase in ("heavy", "modular"):
                    pilot.send("chat-log 6")
                    dim = pilot.status()["dimension"]
                    if dim == quantum.MOON:
                        pilot.hand(quantum.CHART)
                        pilot.send("chat /execute in minecraft:overworld run tp @s 0 100 0")
                        quantum.until(pilot.status, lambda s: s["dimension"] == quantum.HOME, "inspect pad", 45)
                    pad = next(cmd.split()[1:4] for cmd, _ in pilot.log if cmd.startswith("setblock ")
                               and cmd.endswith(" " + quantum.PAD))
                    x, y, z = map(int, pad)
                    for dx in (-6, 0, 6):
                        for dy in range(0, 76, 5):
                            point = (x+dx, y+dy, z)
                            print("Pad sample", point, pilot.block(point))
                    for dy in range(8, 76, 10):
                        pilot.send(f"simulation blocks {x-7} {y+dy-7} {z-7} {x+7} {y+dy+2} {z+7}")
                raise
    except RuntimeError:
        diagnose(home)
        if phase == "launch":
            # Is it a connection failure, or did the server fail to persist the transfer?
            with original(exe, home, env, out, "recovery", save) as pilot:
                print("Reopened", pilot.status())
                pilot.send("chat /aero status")
                pilot.send("chat-log 3")
                pilot.photo("recovery")
                for pos in ((8, 64, 8), (8, 68, 8), (9, 67, 8)):
                    print(pos, pilot.block(pos))
        raise
    finally:
        diagnose(home)


if __name__ == "__main__":
    quantum.world = world
    quantum.main()
