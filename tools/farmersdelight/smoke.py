"""Smoke-test the Windows draft with the tester's own JAR and prepared resources."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


JAR_SHA256 = "139ad7696462c89c03eea463f805abffa552526c5dadaadae221dd9624cb197c"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jar", type=Path, help="Farmer's Delight 1.21.1-1.3.4 NeoForge")
    parser.add_argument("resources", type=Path, help="prepared Tachyon 26.3 resources")
    parser.add_argument("--exe", type=Path, default=Path(__file__).with_name("Tachyon.exe"))
    parser.add_argument("--play", action="store_true", help="keep the creative world open")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    jar = args.jar.resolve(strict=True)
    resources = args.resources.resolve(strict=True)
    if hashlib.sha256(jar.read_bytes()).hexdigest() != JAR_SHA256:
        parser.error("expected Farmer's Delight 1.21.1-1.3.4 (NeoForge)")
    if not (resources / "horizon-resources.json").is_file():
        parser.error("missing horizon-resources.json")

    home = Path(tempfile.mkdtemp(prefix="TachyonKitchen-"))
    print(f"Test profile and logs: {home}", flush=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith(("TACHYON_", "HORIZON_"))}
    for key, folder in {
        "HORIZON_HOME": "", "HORIZON_LAUNCHER_HOME": "launcher",
        "HORIZON_LAUNCHER_TRASH": "launcher/trash", "HORIZON_LAUNCHER_CLIPBOARD": "launcher/clipboard",
        "HORIZON_LAUNCHER_DESKTOP": "launcher/desktop", "XDG_DATA_HOME": "data",
        "XDG_CONFIG_HOME": "config", "APPDATA": "roaming", "LOCALAPPDATA": "local",
        "TEMP": "tmp", "TMP": "tmp",
    }.items():
        (home / folder).mkdir(parents=True, exist_ok=True)
        env[key] = str(home / folder)
    env.update(HORIZON_LAUNCHER_NO_SELF_UPDATE="1", HORIZON_NO_AUDIO="1",
               HORIZON_NO_DISCORD="1", HORIZON_NO_HEARTBEAT="1", TACHYON_RESOURCES=str(resources))
    subprocess.run([exe], cwd=home, env=dict(env, TACHYON_IMPORT=str(jar)), check=True, timeout=120)
    if not (home / "horizon-mods/farmersdelight.hmod").is_file():
        raise SystemExit("Import failed. Check tachyon-import.txt in the test profile.")
    command = [exe, "--resources", resources, "--game-dir", home, "--world", "Kitchen",
               "--creative", "--test-terrain", "--seed", "5", "--render-distance", "3",
               "--name", "HarvestLab", "--width", "1280", "--height", "800"]
    report = home / "report.json"
    if not args.play:
        command.extend(["--offscreen", "--world-frames", "20", "--smoke-report", report])
    subprocess.run(command, cwd=home, env=dict(env, TACHYON_GAME="1"), check=True,
                   timeout=None if args.play else 600)
    if not args.play:
        result = json.loads(report.read_bytes())
        if result["error"] or not result["player"] or result["frames"] < 20 or not result["chunks"]:
            raise SystemExit(result)
        print(f"PASS: imported Farmer's Delight and rendered Kitchen ({result['frames']} frames)")


if __name__ == "__main__":
    main()
