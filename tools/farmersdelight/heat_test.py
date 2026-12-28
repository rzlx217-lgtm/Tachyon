"""Exercise SkilletItem and HeatableBlockEntity on an isolated Windows world."""

import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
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
    send("fill -5 104 -5 5 104 5 minecraft:stone")
    send("fill -5 105 -5 5 110 5 minecraft:air")
    send("tp 0.5 105 -0.65")
    send("look 180 0")
    send("command clear @s")
    send("hotbar 1")
    send("command item replace entity @s weapon.mainhand with farmersdelight:skillet")
    send('command item replace entity @s weapon.offhand with minecraft:beef[minecraft:custom_name={text:"Sample"}] 2')
    wait_for(lambda: count(send, "minecraft:beef") == 2)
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
                assert count(send, "minecraft:beef") == 2
            else:
                wait_for(lambda: (send("status")["using"] or [None])[0] == 0 and count(send, "minecraft:beef") == 1, 4)
                assert "Sample" in send("inventory")["held"]["components"]
        finally:
            send("mouse right up")
        wait_for(lambda: not send("status")["using"] and count(send, "minecraft:beef") == 2)
        assert count(send, "minecraft:cooked_beef") == 0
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


def count(send, item):
    inv = send("inventory")
    return sum(s.get("count", 0) for s in inv["hotbar"] + inv["main"] + [inv["offhand"]]
               if s.get("item") == item)


def check_flips(host, guest, gallery):
    def equipment():
        others = guest("status")["server"]["player_equipment"]
        return others[0] if len(others) == 1 else {}

    def observed():
        return equipment().get("skillet") or {}

    def flipping():
        elapsed = observed().get("elapsed")
        return isinstance(elapsed, int) and 0 <= elapsed <= 12

    def turned():
        pan = observed()
        return pan.get("flipped") and pan.get("elapsed") is None

    host("command tp PantryGuest 1.65 105 -3.4 23 13")
    time.sleep(1.4)
    guest("look 23 13")
    guest("key f1 tap")
    for hand, other in (("main", "off"), ("off", "main")):
        # A creative player can eat the beef before the offhand receives the click.
        if hand == "off":
            host("command gamemode survival @s")
            wait_for(lambda: not host("status")["creative"])
        host("command clear @s")
        host("hotbar 1")
        host(f"command item replace entity @s weapon.{hand}hand with farmersdelight:skillet")
        host(f"command item replace entity @s weapon.{other}hand with minecraft:beef")
        wait_for(lambda: equipment().get(hand + "_hand") == "farmersdelight:skillet"
                 and equipment().get(other + "_hand") == "minecraft:beef" and not observed())
        host("mouse right down")
        try:
            wait_for(lambda: observed().get("ingredient") == "minecraft:beef", 4)
            assert count(host, "minecraft:beef") == 0 and not observed().get("flipped")
            guest(f"screenshot {gallery / (hand + '-start.png')}")
            host("mouse left down")
            try:
                wait_for(flipping, 2)
            finally:
                host("mouse left up")
            guest(f"screenshot {gallery / (hand + '-flip.png')}")
            wait_for(turned, 3)
            guest(f"screenshot {gallery / (hand + '-turned.png')}")
            if hand == "main":
                wait_for(lambda: count(host, "minecraft:cooked_beef") == 1, 16)
        finally:
            host("mouse right up")
        wait_for(lambda: bool(equipment()) and not observed() and not host("status")["using"])
        wait_for(lambda: count(host, "minecraft:beef") == int(hand == "off"))
        assert count(host, "minecraft:cooked_beef") == int(hand == "main")
        guest(f"screenshot {gallery / (hand + '-after.png')}")
        print("PASS guest observed ingredient, flip and cleanup", hand, flush=True)


def check_lan(args, host, home):
    host("fill -5 104 -6 5 104 2 minecraft:spruce_planks")
    host("fill -5 105 -6 5 109 2 minecraft:air")
    host("setblock 0 105 0 farmersdelight:stove[lit=true]")
    host("tp 0.5 105 -0.65")
    host("look 180 3")
    wait_for(lambda: host("block 0 105 0").get("block") == "farmersdelight:stove")
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    host(f"command publish true {port}")
    try:
        with instance(args, port) as (guest, _):
            check_flips(host, guest, home)
            guest("disconnect")
    finally:
        host("command unpublish")


def wait_for_endpoint(endpoint, game, seconds=180):
    # On Windows the file can be visible before the writer releases its handle.
    # Read and validate one snapshot instead of reopening after an existence test.
    info = None

    def ready():
        nonlocal info
        code = game.poll()
        if code is not None:
            raise RuntimeError(f"Game exited with code {code} before control startup. See {endpoint.parent / 'game.log'}")
        try:
            info = json.loads(endpoint.read_bytes())
        except (FileNotFoundError, PermissionError, json.JSONDecodeError, UnicodeDecodeError):
            return False
        return isinstance(info, dict) and isinstance(info.get("port"), int) and bool(info.get("token"))

    try:
        wait_for(ready, seconds)
    except TimeoutError as exc:
        raise TimeoutError(f"Control endpoint did not become readable at {endpoint}") from exc
    return info


@contextmanager
def instance(args, port=None):
    home = Path(tempfile.mkdtemp(prefix="KitchenHeat-"))
    print(home, flush=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("TACHYON_", "HORIZON_"))}
    for key in ("HORIZON_HOME", "HORIZON_LAUNCHER_HOME", "HORIZON_LAUNCHER_TRASH",
                "HORIZON_LAUNCHER_CLIPBOARD", "HORIZON_LAUNCHER_DESKTOP", "XDG_DATA_HOME",
                "XDG_CONFIG_HOME", "APPDATA", "LOCALAPPDATA", "TMP", "TEMP"):
        (home / key).mkdir()
        env[key] = str(home / key)
    # Only the world owner has the override. LAN guests keep the defaults.
    if port is None and getattr(args, "fd_common_toml", None) is not None:
        (home / "config").mkdir()
        (home / "config/farmersdelight-common.toml").write_text(args.fd_common_toml, encoding="utf-8")
    resources = args.resources.resolve(strict=True)
    env.update(HORIZON_TEST_LOOPBACK="1", HORIZON_LAUNCHER_NO_SELF_UPDATE="1", HORIZON_NO_AUDIO="1", HORIZON_NO_DISCORD="1",
               HORIZON_NO_HEARTBEAT="1", TACHYON_GAME="1", TACHYON_RESOURCES=str(resources))
    create_package = getattr(args, "create_package", None)
    if create_package is not None:
        source = create_package.resolve(strict=True)
        if not source.is_dir():
            raise ValueError(f"Create package must be a staged directory: {source}")
        # Desktop installs the native hooks from logging::game_home() before
        # game startup processes --game-dir. Keep saves in the scratch game dir.
        shutil.copytree(source, Path(env["HORIZON_HOME"]) / "horizon-mods" / "create")
    endpoint = home / "control.json"
    command = [args.exe.resolve(strict=True), "--resources", resources, "--game-dir", home,
               "--headless" if getattr(args, "headless", False) else "--offscreen",
               "--width", "640", "--height", "400", "--no-pause", "--render-distance", "2",
               "--name", "PantryGuest" if port else "HeatTest", "--control-socket", endpoint,
               "--dev-mod", args.hmod.resolve(strict=True), "--timeout-seconds", "420"]
    for package in getattr(args, "extra_packages", ()):
        command.extend(["--dev-mod", package.resolve(strict=True)])
    if port:
        command.extend(["--server", f"127.0.0.1:{port}"])
    else:
        command.extend(["--world", "Heat", "--test-terrain", "--seed", "5", "--creative"])
    with (home / "game.log").open("w") as log, subprocess.Popen(
            command, cwd=home, env=env, stdout=log, stderr=subprocess.STDOUT,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)) as game:
        try:
            info = wait_for_endpoint(endpoint, game)
            with socket.create_connection(("127.0.0.1", info["port"]), timeout=180) as sock, sock.makefile("rb") as stream:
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
                    yield send, home
                finally:
                    send("quit")
            result = game.wait(timeout=60)
            assert result == 0, result
        finally:
            if game.poll() is None:
                try:
                    game.wait(timeout=25)
                except subprocess.TimeoutExpired:
                    game.terminate()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "resources", "hmod"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--lan", action="store_true", help="Check skillet flips with a second loopback client")
    args = parser.parse_args()
    with instance(args) as (host, home):
        if args.lan:
            check_lan(args, host, home)
        else:
            check_heat(host)


if __name__ == "__main__":
    main()
