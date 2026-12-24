"""Check the Tachyon registry inventory against the pinned Aeronautics bundle."""

import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import tempfile
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
REPORT = ROOT / "docs/tachyon/aeronautics-registry-1.3.3.md"
FETCH = ROOT / "crates/horizon-client/src/tachyon/fetch.rs"
PACKAGES = {
    "aeronautics": ("dev.eriksonn.aeronautics", "Aero"),
    "simulated": ("dev.simulated_team.simulated", "Sim"),
    "offroad": ("dev.ryanhcode.offroad", "Offroad"),
}
KINDS = ("Block", "Item", "Block entity", "Entity")
DYES = "white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black".split()
DYED = {
    "aeronautics": {"DYED_ENVELOPE_BLOCKS": "envelope", "ENVELOPE_ENCASED_SHAFTS": "envelope_encased_shaft"},
    "simulated": {"DYED_HANDLES": "handle", "PORTABLE_ENGINES": "portable_engine",
                  "DYED_SYMMETRIC_SAILS": "symmetric_sail", "NAMEPLATES": "nameplate"},
    "offroad": {},
}


def require_equal(label, actual, expected):
    if actual != expected:
        raise ValueError(f"{label}: found only {sorted(actual - expected)}, missing {sorted(expected - actual)}")


def initializer(jar, class_name, executable):
    result = subprocess.run(
        [executable, "-p", "-c", "-classpath", str(jar), class_name],
        check=True, encoding="utf-8", capture_output=True,
    )
    return result.stdout.split("  static {};", 1)[1].splitlines()


def calls_with_id(lines, method):
    for index, line in enumerate(lines):
        if not re.search(method, line):
            continue
        for earlier in reversed(lines[max(index - 7, 0):index]):
            match = re.search(r"// String ([a-z][a-z0-9_]*)\s*$", earlier)
            if match:
                yield match[1], index
                break
        else:
            raise ValueError(f"no literal ID before {line.strip()}")


def asset_ids(jar, ns, directory):
    prefix = f"assets/{ns}/{directory}/"
    return {name[len(prefix):-5] for name in jar.namelist()
            if name.startswith(prefix) and name.endswith(".json")}


def registries(ns, jar, executable):
    package, prefix = PACKAGES[ns]
    code = {suffix: initializer(jar, f"{package}.index.{prefix}{suffix}", executable)
            for suffix in ("Blocks", "Items", "BlockEntityTypes", "EntityTypes")}
    blocks, block_items = set(), set()
    for name, index in calls_with_id(code["Blocks"], r"SimulatedRegistrate\.block:"):
        blocks.add(name)
        for line in code["Blocks"][index + 1:]:
            if re.search(r"BlockBuilder\.register:|SimulatedRegistrate\.block:", line):
                break
            if re.search(r"BlockBuilder\.(?:item|simpleItem):", line):
                block_items.add(name)
                break
    blocks_init = "\n".join(code["Blocks"])
    require_equal(f"{ns} dyed registrar fields", set(re.findall(
        r'DyedBlockList\."<init>":.*\n[^\n]*// Field (\w+):', blocks_init
    )), set(DYED[ns]))
    for suffix in DYED[ns].values():
        colors = {f"{dye}_{suffix}" for dye in DYES}
        blocks.update(colors)
        # SimBlocks registers a block item only for the white sail.
        if suffix != "symmetric_sail":
            block_items.update(colors)
    if ns == "simulated":
        require_equal("SimBlocks handle variants", set(re.findall(
            r"HandleBlock\$Variant\.(\w+):[^\n]*\n[^\n]*// Method createHandle:", blocks_init
        )), {"COPPER", "IRON"})
        blocks.update({"copper_handle", "iron_handle"})
        block_items.update({"copper_handle", "iron_handle"})

    items = {name for name, _ in calls_with_id(code["Items"], r"SimulatedRegistrate\.item:|// Method ingredient:")}
    extras = {name for name, _ in calls_with_id(code["Items"], r"SimulatedRegistrate\.addExtraItem:")}
    require_equal(f"{ns} creative extras", extras, {"slime_ball"} if ns == "simulated" else set())
    if ns == "aeronautics":
        fluid = initializer(jar, f"{package}.neoforge.index.AeroFluidsNeoForge", executable)
        fluids = {name for name, _ in calls_with_id(fluid, r"SimulatedRegistrate\.standardFluid:")}
        require_equal("Aeronautics fluid families", fluids, {"levitite_blend"})
        if not any("FluidBuilder.bucket:" in line for line in fluid):
            raise ValueError("Levitite Blend bucket registration missing")
        blocks.update(fluids)
        items.update(f"{name}_bucket" for name in fluids)

    with ZipFile(jar) as archive:
        states = asset_ids(archive, ns, "blockstates")
        models = asset_ids(archive, ns, "models/item")
    require_equal(f"{ns} blockstates and registered blocks", states, blocks)
    require_equal(f"{ns} top-level item models and registered items", {m for m in models if "/" not in m}, items | block_items)
    types = {name for name, _ in calls_with_id(code["BlockEntityTypes"], r"SimulatedRegistrate\.blockEntity:")}
    entities = {name for name, _ in calls_with_id(code["EntityTypes"], r"SimulatedRegistrate\.entity:")}
    return dict(zip(KINDS, (blocks, items | block_items, types, entities))), len(models - (items | block_items))


def report_ids():
    ns = None
    rows = set()
    for line in REPORT.read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            ns = line.removeprefix("## ")
        if ns not in PACKAGES or not line.startswith("| "):
            continue
        kind, ids, content, native, evidence, gap = map(str.strip, line.strip("|").split("|"))
        if kind not in KINDS:
            continue
        if not all((ids, content, native, evidence, gap)):
            raise ValueError(f"incomplete {ns} row: {line}")
        for name in (part.strip(" `") for part in ids.split(",")):
            if name.startswith("<color>_"):
                names = [name.replace("<color>", dye) for dye in DYES]
            elif name.startswith("<dyed>_"):
                names = [name.replace("<dyed>", dye) for dye in DYES if dye != "white"]
            else:
                names = [name]
            for expanded in names:
                key = (ns, kind, expanded)
                if key in rows:
                    raise ValueError(f"duplicate report entry: {key}")
                rows.add(key)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path, help="local create-aeronautics-bundled-1.21.1-1.3.3.jar")
    parser.add_argument("--javap", default="javap", help="path to JDK javap")
    args = parser.parse_args()
    fetch = FETCH.read_text(encoding="utf-8").split("pub const AERONAUTICS: Fetch", 1)[1]
    pin = re.search(r'sha512: "([0-9a-f]{128})"', fetch)[1]
    with args.bundle.open("rb") as bundle:
        if hashlib.file_digest(bundle, "sha512").hexdigest() != pin:
            raise ValueError("bundle SHA-512 does not match the Aeronautics pin in fetch.rs")
    found = set()
    with ZipFile(args.bundle) as bundle, tempfile.TemporaryDirectory(prefix="tachyon-aero-registry-") as scratch:
        for ns in PACKAGES:
            (entry,) = [n for n in bundle.namelist() if n.startswith("META-INF/jarjar/")
                        and n.endswith(f".{ns}-neoforge-1.21.1-1.3.3.jar")]
            jar = Path(scratch) / f"{ns}.jar"
            jar.write_bytes(bundle.read(entry))
            counts, partials = registries(ns, jar, args.javap)
            found.update((ns, kind, name) for kind, ids in counts.items() for name in ids)
            print(ns, ", ".join(f"{len(ids)} {kind.lower()}" for kind, ids in counts.items()),
                  f"({partials} internal item models)")
    require_equal("registry inventory", found, report_ids())
    print(f"Verified all {len(found)} registry entries.")


if __name__ == "__main__":
    main()
