"""Prepare the 26.3 runtime for the private test and inspect the signed Android package."""
import argparse
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import shutil
import zipfile

CONTENT = Path("tachyon/content")
ADDON = "_create_addons/create_quantum/"
RUNTIME = "horizon-client/26.3/"
SOUND = "assets/minecraft/sounds/"
# The original add-on provides its own rocket audio. Include only game effects.
EFFECTS = frozenset(("ambient", "block", "damage", "dig", "enchant", "entity", "event", "fire",
                     "fireworks", "item", "liquid", "minecart", "mob", "note", "portal", "random",
                     "step", "tile", "ui"))


def require(valid, message):
    if not valid:
        raise ValueError(message)


def allowed(name):
    path = PurePosixPath(name)
    if not path.parts or name != path.as_posix() or path.is_absolute() or ".." in path.parts or "\\" in name:
        return False
    if name in {"assets/.mcassetsroot", "data/.mcassetsroot"}:
        return True
    if name.startswith(SOUND):
        return path.suffix == ".ogg" and path.parts[3] in EFFECTS
    if len(path.parts) == 1:
        return path.suffix in {".nbt", ".png", ".json"}
    return path.parts[0] in {"assets", "biome-parameters", "data", "worldgen"} and path.suffix in {
        ".json", ".png", ".nbt", ".mcmeta", ".fsh", ".vsh", ".glsl", ".zip", ".txt", ".ttf", ".otf"
    }


def prepare(source, output):
    root = (source / RUNTIME).resolve()
    require(json.loads((root / "horizon-resources.json").read_bytes())["minecraft"] == "26.3", "Wrong version")
    target = output / RUNTIME
    target.mkdir(parents=True)
    for path in root.rglob("*"):
        name = path.relative_to(root).as_posix()
        require(not path.is_symlink(), "Unexpected resource link")
        if path.is_file() and allowed(name):
            dest = target / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, dest)
    require((target / "assets/minecraft/sounds.json").is_file(), "Missing sound registry")
    print("Runtime prepared without build logs, game archives or music tracks.")


def verify_runtime(runtime):
    entries = [p for p in runtime.namelist() if not p.endswith("/")]
    require(len(entries) == len(set(entries)) and len(entries) > 20000, "Incomplete or duplicate runtime")
    require(json.loads(runtime.read(RUNTIME + "horizon-resources.json"))["minecraft"] == "26.3", "Wrong version")
    assets = json.loads(runtime.read(RUNTIME + "asset-index.json"))["objects"]
    effects = {RUNTIME + "assets/" + name: spec for name, spec in assets.items()
               if (name == "minecraft/sounds.json" or name.startswith("minecraft/sounds/"))
               and allowed("assets/" + name)}
    require(len(effects) > 4000 and effects.keys() <= set(entries), "Missing game effects")
    for path in entries:
        require(path.startswith(RUNTIME) and allowed(path[len(RUNTIME):]), "Unexpected resource")
        if path in effects:
            blob = runtime.read(path)
            require(len(blob) == effects[path]["size"] and hashlib.sha1(blob).hexdigest() == effects[path]["hash"],
                    "Sound resource mismatch")
    require(runtime.testzip() is None, "Bad runtime ZIP")
    print(f"Verified {len(entries)} resources, including {len(effects)} sound registry and effect files.")


def verify_apk(path):
    with zipfile.ZipFile(path) as apk:
        require(apk.testzip() is None and len(apk.namelist()) == len(set(apk.namelist())), "Bad APK")
        require(apk.getinfo("lib/arm64-v8a/libtachyon.so").file_size > 0, "Missing ARM64 client")
        data = apk.read("assets/resources.zip")
        require(hashlib.sha256(data).hexdigest()[:24] == apk.read("assets/resources.id").decode().strip(),
                "Wrong runtime ID")
        with zipfile.ZipFile(io.BytesIO(data)) as resources:
            verify_runtime(resources)
        with zipfile.ZipFile(io.BytesIO(apk.read("assets/content.zip"))) as content:
            names = set(content.namelist())
            require(len(names) == len(content.namelist()) and content.testzip() is None, "Bad content ZIP")
            require(not any(n.lower().endswith((".jar", ".class", ".keystore")) for n in names), "Unwanted files")
            expected = {p.relative_to(CONTENT).as_posix() for p in (CONTENT / ADDON).rglob("*") if p.is_file()}
            require(len(expected) > 100 and {n for n in names if n.startswith(ADDON)} == expected, "Wrong add-on")
            for name in expected:
                require(content.read(name) == (CONTENT / name).read_bytes(), f"Content mismatch in {name}")
            for block in ("interstage", "payload_rack", "flight_computer"):
                require(f"{ADDON}assets/create_quantum/models/block/{block}.json" in names, "Missing stage hardware")
            print(f"Verified all {len(expected)} Quantum Voyages files against the checked-out revision.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    cmd = parser.add_subparsers(dest="mode", required=True)
    stage = cmd.add_parser("prepare")
    stage.add_argument("source", type=Path)
    stage.add_argument("output", type=Path)
    cmd.add_parser("verify").add_argument("apk", type=Path)
    args = parser.parse_args()
    if args.mode == "prepare":
        prepare(args.source, args.output)
    else:
        verify_apk(args.apk)


if __name__ == "__main__":
    main()
