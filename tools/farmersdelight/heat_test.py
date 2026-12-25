"""Exercise SkilletItem and HeatableBlockEntity on an isolated Windows world."""

import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time


def wait_for(predicate, seconds=10):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.08)
    raise TimeoutError(f"condition not met after {seconds}s")


def check_heat(send):
    def count(item):
        inv = send("inventory")
        return sum(s.get("count", 0) for s in inv["hotbar"] + inv["main"] + [inv["offhand"]]
                   if s.get("item") == item)

    send("fill -5 104 -5 5 104 5 minecraft:stone")
    send("fill -5 105 -5 5 110 5 minecraft:air")
    send("tp 0.5 105 -0.65")
    send("look 180 0")
    send("command clear @s")
    send("hotbar 1")
    send("command item replace entity @s weapon.mainhand with farmersdelight:skillet")
    send('command item replace entity @s weapon.offhand with minecraft:beef[minecraft:custom_name={text:"Sample"}] 2')
    wait_for(lambda: count("minecraft:beef") == 2)
    for source in ("minecraft:stone", "minecraft:campfire[lit=false]", "farmersdelight:stove[lit=false]"):
        send("setblock 0 105 0 " + source)
        wait_for(lambda: send("block 0 105 0").get("block") == source.split("[")[0])
        send("mouse right down")
        try:
            if source == "minecraft:stone":
                time.sleep(0.7)
                # SkilletItem.use passes this click to the other hand. Creative
                # players may start eating the beef in slot 40 without cooking.
                using = send("status")["using"]
                assert using is None or using[0] == 40, using
                assert "skillet_ingredient" not in send("inventory")["held"].get("components", "")
                assert count("minecraft:beef") == 2
            else:
                wait_for(lambda: (send("status")["using"] or [None])[0] == 0 and count("minecraft:beef") == 1, 4)
                assert "Sample" in send("inventory")["held"]["components"]
        finally:
            send("mouse right up")
        wait_for(lambda: not send("status")["using"] and count("minecraft:beef") == 2)
        assert count("minecraft:cooked_beef") == 0
        print("PASS handheld", source)
    send("command clear @s")
    send("setblock 0 106 0 farmersdelight:cooking_pot")
    send("command tp @s 0.5 105 -2.95 0 9")
    send("look 0 9")
    wait_for(lambda: (send("status").get("target") or {}).get("pos") == [0, 106, 0])
    send("give farmersdelight:rice 1")
    send("give minecraft:bowl 1")
    time.sleep(0.5)
    send("mouse right click")
    wait_for(lambda: send("status")["screen"] == "inventory")

    def slots():
        return {v["slot"]: v["stack"]["item"] for v in send("menu")["slots"]}

    for slot, item in slots().items():
        if slot < 36 and item in ("farmersdelight:rice", "minecraft:bowl"):
            send(f"click-slot {slot} shift")
            time.sleep(0.3)
    wait_for(lambda: slots().get(300) == "farmersdelight:rice" and slots().get(307) == "minecraft:bowl")
    time.sleep(8)
    assert slots().get(300) == "farmersdelight:rice" and 308 not in slots()
    send("setblock 0 105 0 farmersdelight:stove[lit=true]")
    wait_for(lambda: slots().get(308) == "farmersdelight:cooked_rice", 20)
    print("PASS pot waits for lit stove")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    home = Path(tempfile.mkdtemp(prefix="KitchenHeat-"))
    print(home, flush=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("TACHYON_", "HORIZON_"))}
    for key in ("HORIZON_HOME", "HORIZON_LAUNCHER_HOME", "HORIZON_LAUNCHER_TRASH",
                "HORIZON_LAUNCHER_CLIPBOARD", "HORIZON_LAUNCHER_DESKTOP", "XDG_DATA_HOME",
                "XDG_CONFIG_HOME", "APPDATA", "LOCALAPPDATA", "TMP", "TEMP"):
        (home / key).mkdir()
        env[key] = str(home / key)
    resources = args.resources.resolve(strict=True)
    env.update(HORIZON_LAUNCHER_NO_SELF_UPDATE="1", HORIZON_NO_AUDIO="1", HORIZON_NO_DISCORD="1",
               HORIZON_NO_HEARTBEAT="1", TACHYON_GAME="1", TACHYON_RESOURCES=str(resources))
    endpoint = home / "control.json"
    command = [args.exe.resolve(strict=True), "--resources", resources, "--game-dir", home,
               "--world", "Heat", "--test-terrain", "--seed", "5", "--creative", "--offscreen",
               "--no-pause", "--render-distance", "2", "--name", "HeatTest", "--control-socket",
               endpoint, "--dev-mod", args.hmod.resolve(strict=True), "--timeout-seconds", "360"]
    with (home / "game.log").open("w") as log, subprocess.Popen(
            command, cwd=home, env=env, stdout=log, stderr=subprocess.STDOUT,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)) as game:
        try:
            wait_for(lambda: endpoint.exists() or game.poll() is not None, 180)
            info = json.loads(endpoint.read_bytes())
            with socket.create_connection(("127.0.0.1", info["port"]), timeout=40) as sock, sock.makefile("rb") as stream:
                def send(line):
                    sock.sendall((line + "\n").encode())
                    reply = json.loads(stream.readline())
                    if "error" in reply:
                        raise RuntimeError(reply["error"])
                    return reply

                send("auth " + info["token"])
                try:
                    wait_for(lambda: send("status").get("screen") == "playing", 120)
                    time.sleep(2)
                    check_heat(send)
                finally:
                    send("quit")
            assert game.wait(timeout=60) == 0
        finally:
            if game.poll() is None:
                try:
                    game.wait(timeout=25)
                except subprocess.TimeoutExpired:
                    game.terminate()


if __name__ == "__main__":
    main()
