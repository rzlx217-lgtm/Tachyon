"""Verify a locally imported Ars Nouveau 5.13.3 content port.

The input JAR belongs to the user and is read-only.  This check compares the
custom recipe JSON that the importer carries with the same JSON in the JAR,
then checks that every Ars blockstate and item has a Horizon declaration.  It
never copies or commits the JAR or its assets.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
import zipfile
from collections import Counter
from pathlib import Path

EXPECTED_VERSION = "5.13.3"
EXPECTED_CUSTOM_RECIPES = 404
FALLBACK_STATES = {
    "drygmy_stone", "portal", "source_jar", "potion_jar", "creative_source_jar",
    "wixie_cauldron", "bastion_pod", "magelight_torch", "planarium",
    "bookwyrm_lectern", "spell_sensor", "bombegranate_pod", "frostaya_pod",
    "scryers_crystal", "magic_fire", "mendosteen_pod",
}


def read_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def find_jar(instance: Path) -> Path:
    jars = sorted((instance / "mods").glob("*.jar"))
    for jar in jars:
        with zipfile.ZipFile(jar) as archive:
            if "META-INF/neoforge.mods.toml" not in archive.namelist():
                continue
            metadata = archive.read("META-INF/neoforge.mods.toml").decode("utf-8", "replace")
            if "modId='ars_nouveau'" in metadata or 'modId = "ars_nouveau"' in metadata:
                return jar
    raise ValueError("No Ars Nouveau JAR found under instance/mods")


def verify(cli: Path, jar: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="ars-nouveau-check-") as tmp:
        out = Path(tmp) / "out"
        # The CLI writes check.json and carries the content folder.  Its stdout
        # is intentionally ignored because older binaries did not print JSON.
        subprocess.run([str(cli), "check", str(jar), str(out)], check=True,
                       stdout=subprocess.DEVNULL)
        report = read_json(out / "check.json")
        if report["mod_id"] != "ars_nouveau":
            raise ValueError(f"wrong mod id: {report['mod_id']!r}")
        if report["version"] != EXPECTED_VERSION:
            raise ValueError(f"expected Ars Nouveau {EXPECTED_VERSION}, got {report['version']!r}")

        carried = out / "carry"
        if not (carried / "horizon-mod.toml").is_file():
            raise ValueError("missing carried horizon-mod.toml")
        with zipfile.ZipFile(jar) as archive:
            names = set(archive.namelist())
            source_recipes = {}
            for name in names:
                if not (name.startswith("data/ars_nouveau/recipe/") and name.endswith(".json")):
                    continue
                value = json.loads(archive.read(name))
                if value.get("type", "").startswith("ars_nouveau:"):
                    source_recipes[name] = value
            if len(source_recipes) != EXPECTED_CUSTOM_RECIPES:
                raise ValueError(f"expected {EXPECTED_CUSTOM_RECIPES} custom recipes, got {len(source_recipes)}")
            carried_recipes = {}
            recipe_root = carried / "data/ars_nouveau/recipe"
            for path in recipe_root.rglob("*.json"):
                value = read_json(path)
                if value.get("type", "").startswith("ars_nouveau:"):
                    carried_recipes["data/ars_nouveau/recipe/" + path.relative_to(recipe_root).as_posix()] = value
            if source_recipes != carried_recipes:
                missing = sorted(set(source_recipes) - set(carried_recipes))
                changed = sorted(k for k in set(source_recipes) & set(carried_recipes)
                                 if source_recipes[k] != carried_recipes[k])
                raise ValueError(f"custom recipe payload mismatch, missing={missing[:3]}, changed={changed[:3]}")

            # Every blockstate gets a native content declaration.  The 16
            # custom-state blocks also carry state_properties in their fallback
            # declaration, allowing the engine to address fill/ritual states.
            blockstates = [n for n in names
                           if n.startswith("assets/ars_nouveau/blockstates/") and n.endswith(".json")]
            for name in blockstates:
                stem = Path(name).stem
                declaration = carried / "data/ars_nouveau/horizon/block" / f"{stem}.json"
                if not declaration.is_file():
                    raise ValueError(f"missing block declaration for {stem}")
                if stem in FALLBACK_STATES and "state_properties" not in read_json(declaration):
                    raise ValueError(f"missing custom state properties for {stem}")

            item_models = [n for n in names
                           if n.startswith("assets/ars_nouveau/models/item/") and n.endswith(".json")]
            blockstate_stems = {Path(name).stem for name in blockstates}
            variants = set()
            for name in item_models:
                value = json.loads(archive.read(name))
                for override in value.get("overrides", []):
                    target = override.get("model", "")
                    if target.startswith("ars_nouveau:item/"):
                        variants.add(target.removeprefix("ars_nouveau:item/"))
            for name in item_models:
                stem = Path(name).stem
                # Variant models are implementation details of a parent model,
                # and block items use their block declaration instead.
                if stem in variants or stem in blockstate_stems:
                    continue
                if not (carried / "data/ars_nouveau/horizon/item" / f"{stem}.json").is_file():
                    raise ValueError(f"missing item declaration for {stem}")

        types = Counter(value["type"] for value in source_recipes.values())
        return {"version": EXPECTED_VERSION, "custom_recipes": len(source_recipes),
                "recipe_types": dict(sorted(types.items())), "blockstates": len(blockstates),
                "item_models": len(item_models), "verdict": report["verdict"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("instance", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(verify(args.cli.resolve(), find_jar(args.instance.resolve())), indent=2))
    except (OSError, KeyError, ValueError, zipfile.BadZipFile, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Ars Nouveau: {error}\n")
