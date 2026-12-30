"""Run the existing rocket test, retaining a short server-side diagnostic on failure."""
import contextlib
import json

import quantum


original = quantum.world
read_status = quantum.Pilot.status


def observed(p):
    s = read_status(p)
    if s["screen"] == "title" and any(cmd == "resume" for cmd, _ in p.log):
        raise RuntimeError("Client left the world")
    return s


def diagnose(home):
    for path in [home / "logs/latest.log", *home.glob("crash-reports/*.txt")]:
        if path.is_file():
            lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
            print(path.name, len(lines), "lines")
            if path.parent.name == "crash-reports":
                print("\n".join(lines[:25]))
            for line in lines:
                if any(word in line.lower() for word in (
                    "disconnect", "integrated server", "payload", "channel", "link closed",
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
            yield pilot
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
    quantum.Pilot.status = observed
    quantum.world = world
    quantum.main()
