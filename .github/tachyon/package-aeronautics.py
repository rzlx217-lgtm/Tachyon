"""Package only the Windows binary, instructions and native Aeronautics support files."""

import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def package(exe: Path, dist: Path, content: Path) -> None:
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
    archive = dist / "Tachyon-Aeronautics-windows.zip"
    with ZipFile(archive, "w", ZIP_DEFLATED, compresslevel=5) as output:
        for name, path in files.items():
            output.write(path, name)
    with ZipFile(archive) as result:
        if result.namelist() != list(files) or result.testzip() is not None:
            raise ValueError("Unexpected or corrupted test package")
        for entry in result.infolist():
            if not entry.file_size or entry.filename.lower().endswith(".jar"):
                raise ValueError(f"Invalid test package entry {entry.filename}")
            print(entry.filename, entry.file_size)


if __name__ == "__main__":
    package(Path(sys.argv[1]), Path("dist"), Path("tachyon/content/tachyon_aeronautics"))
