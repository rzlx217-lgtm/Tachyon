"""Package a private Windows playtest with prepared Minecraft 26.3 resources."""

import json
import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def package(exe: Path, dist: Path, content: Path, vanilla: Path) -> None:
    manifest = json.loads((vanilla / "horizon-resources.json").read_text(encoding="utf-8"))
    if manifest.get("minecraft") != "26.3":
        raise ValueError("Expected Minecraft 26.3 resources")
    for name in ("facts.json", "model-states.json", "block-tags.json", "assets/minecraft/sounds.json"):
        if not (vanilla / name).stat().st_size:
            raise ValueError(f"Empty resource: {name}")
    files = {"Tachyon.exe": exe, "README.md": dist / "testing.md"}
    for name in (
        "horizon-mod.toml",
        "assets/tachyon_aeronautics/lang/en_us.json",
        "assets/tachyon_aeronautics/lang/id_id.json",
        "assets/tachyon_aeronautics/shaders/pipeline/honey_glue.wgsl",
        "assets/tachyon_aeronautics/shaders/pipeline/spring.wgsl",
        "assets/tachyon_aeronautics/shaders/pipeline/symmetric_sail_preview.wgsl",
    ):
        files[f"resources/tachyon-mods/tachyon_aeronautics/{name}"] = content / name
    for path in vanilla.rglob("*"):
        if path.is_file():
            name = f"resources/{path.relative_to(vanilla).as_posix()}"
            if name in files or path.suffix.lower() == ".jar":
                raise ValueError(f"Unexpected resource: {name}")
            files[name] = path
    archive = dist / "Tachyon-Aeronautics-windows.zip"
    with ZipFile(archive, "w", ZIP_DEFLATED, compresslevel=5) as output:
        for name, path in files.items():
            output.write(path, name)
    with ZipFile(archive) as result:
        if result.namelist() != list(files) or result.testzip() is not None:
            raise ValueError("Unexpected or corrupted test package")
        for entry in result.infolist():
            if not entry.file_size and not entry.filename.startswith("resources/"):
                raise ValueError(f"Invalid test package entry {entry.filename}")
        print(f"Verified {len(files)} entries in {archive}")


if __name__ == "__main__":
    vanilla = Path(sys.argv[2])
    package(Path(sys.argv[1]), Path("dist"), Path("tachyon/content/tachyon_aeronautics"), vanilla)
