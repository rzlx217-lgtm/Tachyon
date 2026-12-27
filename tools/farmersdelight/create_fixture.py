"""Prepare a local, declaration-only Create fixture for pot_test.py --create.

The native machinery comes from Tachyon.exe. This does not provide Create's
art, test its importer, or replace a player's installed mod package.
"""
import argparse
import json
from pathlib import Path
import shutil


CONTENT = Path(__file__).resolve().parents[2] / "tachyon" / "content"


def stage(target):
    target.mkdir(parents=True, exist_ok=False)
    source = CONTENT / "_create_decl"
    for folder in ("assets", "data"):
        shutil.copytree(source / folder, target / folder)
    shutil.copyfile(source / "manifest.toml.template", target / "horizon-mod.toml")

    # Old declaration names rejected by the desktop content parser. Only
    # translate in this scratch copy. Fluid blocks and buckets exist separately.
    declarations = target / "data" / "create" / "horizon"
    for name in ("copper_backtank", "netherite_backtank", "empty_blaze_burner", "vertical_gearbox"):
        path = declarations / "item" / f"{name}.json"
        data = json.loads(path.read_bytes())
        if "place_block" in data:
            data["block"] = data.pop("place_block")
            path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    for name in ("honey", "chocolate"):
        path = declarations / "fluid" / f"{name}.json"
        data = json.loads(path.read_bytes())
        if "still" in data:
            path.write_text(json.dumps({"sprite": data["still"]}) + "\n", encoding="utf-8")
    (target / ".tachyon-create-horizon-v3").write_text(
        "Local test fixture with declarations only, no Create art.\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", type=Path, help="New scratch directory outside the game profile")
    args = parser.parse_args()
    stage(args.target)
    print(f"Create transfer fixture at {args.target.resolve()}")


if __name__ == "__main__":
    main()
