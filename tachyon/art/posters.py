"""Typeset the two printed guides from the live recipes, names and block models.

python tachyon/art/posters.py --browser PATH_TO_CHROMIUM_OR_EDGE

Writes docs/tachyon/Panduan-cepat.png and docs/tachyon/Resep-roket.png. Run it
after a model, name or recipe changes. Needs Pillow, numpy and a browser.
"""

import argparse
import base64
import html
import io
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image

import preview

ROOT = Path(__file__).resolve().parents[2]
PACK = ROOT / "tachyon/content/_create_addons/create_quantum"
ASSET = PACK / "assets/create_quantum"
DOCS = ROOT / "docs/tachyon"
LANG = json.loads((ASSET / "lang/id_id.json").read_text(encoding="utf-8"))
VANILLA = {
    "amethyst_shard": "Serpihan Kecubung", "barrel": "Tong", "basalt": "Basal", "clay_ball": "Bola Tanah Liat",
    "compass": "Kompas", "glass": "Kaca", "iron_door": "Pintu Besi", "leather": "Kulit", "magma_block": "Balok Magma",
    "obsidian": "Obsidian", "paper": "Kertas", "piston": "Piston", "red_sand": "Pasir Merah",
    "redstone": "Serbuk Redstone", "redstone_block": "Balok Redstone", "repeater": "Repeater",
    "smooth_stone": "Batu Halus", "tinted_glass": "Kaca Film",
}
SECTIONS = [
    ("Energi kuantum", ["quantum_drive", "quantum_cell", "quantum_motor", "accelerator_coil"]),
    ("Roket ringan", ["launch_pad", "rocket_engine", "rocket_tank", "rocket_cockpit", "cargo_module", "rocket_fin"]),
    ("Badan roket besar", ["hull_panel", "thrust_frame", "heat_shield", "cabin_glass", "rocket_fairing",
                           "pressure_chamber", "booster_clamp", "interstage", "payload_rack"]),
    ("Kabin dan mesin besar", ["boarding_hatch", "flight_computer", "crew_seat", "heavy_thruster", "engine_bell"]),
    ("Perangkat pendukung", ["fuel_manifold", "reaction_control_unit", "landing_leg", "thermal_radiator",
                             "navigation_beacon"]),
    ("Peta tujuan", ["lunar_chart", "belt_chart"]),
]
MODELS = {"quantum_drive": "quantum_drive_full", "quantum_motor": "quantum_motor_full", "rocket_tank": "rocket_tank_full"}
# Parts with a front turn it towards the reader.
CAMERAS = {"crew_seat": {"yaw": 212, "pitch": 24}, "rocket_fin": {"yaw": 118, "pitch": 20},
           "rocket_fairing": {"yaw": 140, "pitch": 26}, "boarding_hatch": {"yaw": 28, "pitch": 18}}
STYLE = """
*{box-sizing:border-box;margin:0}body{background:#0f1315;color:#eef0ee;font:15px/1.45 'Segoe UI',sans-serif;width:1080px}
.mono{font-family:Consolas,monospace}.gold{color:#f4a55a}.cyan{color:#74dfec}.dim{color:#97a2a9}
header{display:flex;align-items:center;gap:13px;padding:16px 29px 13px;border-bottom:1px solid #303a40;position:relative}
header:after{content:'';position:absolute;left:29px;bottom:-1px;width:74px;height:2px;background:#f4a55a}
header img{width:50px;height:50px}header h1{font-size:27px;line-height:1.1;font-weight:650}
header .tag{font:700 11.5px Consolas,monospace;color:#f4a55a;letter-spacing:.03em}
header aside{margin-left:auto;text-align:right;font-size:13px}
"""


def url(image):
    data = io.BytesIO()
    image.save(data, "PNG")
    return "data:image/png;base64," + base64.b64encode(data.getvalue()).decode("ascii")


def file_url(path):
    return url(Image.open(path).convert("RGBA"))


def title(item):
    space, name = item.split(":")
    if space == "create_quantum":
        return LANG.get(f"block.{space}.{name}") or LANG[f"item.{space}.{name}"]
    if space == "minecraft":
        return VANILLA[name]
    return name.replace("_", " ").title()


def picture(name, size):
    flat = ASSET / f"textures/item/{name}.png"
    if flat.exists():
        return Image.open(flat).convert("RGBA").resize((size, size), Image.Resampling.NEAREST)
    # Fit the drawn part, but keep a slim strut from growing as large as a full block.
    part = preview.icon(MODELS.get(name, name), size * 2, **CAMERAS.get(name, {}))
    part = part.crop(part.getbbox())
    scale = min((size - 8) / max(part.size), 0.62)
    part = part.resize([round(n * scale) for n in part.size], Image.Resampling.LANCZOS)
    tile = Image.new("RGBA", (size, size))
    tile.paste(part, ((size - part.width) // 2, (size - part.height) // 2))
    return tile


def masthead(tag, name, right):
    return (f'<header><img src="{file_url(PACK / "icon.png")}"><div><div class="tag">{tag}</div><h1>{name}</h1></div>'
            f"<aside>{right}</aside></header>")


def recipes():
    cards = []
    for section, names in SECTIONS:
        cards.append(f'<h2>{html.escape(section)}</h2><div class="grid">')
        for name in names:
            recipe = json.loads((PACK / f"data/create_quantum/recipe/{name}.json").read_text(encoding="utf-8"))
            rows = [row.ljust(3) for row in recipe["pattern"]]
            cells = "".join(f'<i class="{"" if c == " " or c == "." else "on"}">{"" if c in " ." else c}</i>'
                            for c in "".join(rows))
            legend = "".join(
                f'<li><b>{key}</b><span class="dim">×{"".join(rows).count(key)}</span>{html.escape(title(item))}</li>'
                for key, item in recipe["key"].items())
            count = recipe["result"].get("count", 1)
            extra = f'<em>×{count}</em>' if count > 1 else ""
            cards.append(f'<article><h3>{html.escape(title("create_quantum:" + name))}{extra}</h3><div class="body">'
                         f'<img src="{url(picture(name, 176))}"><div class="table">{cells}</div><ul>{legend}</ul></div></article>')
        cards.append("</div>")
    right = '<div>Gunakan meja kerja 3 × 3.</div><div class="dim">Cari item Create dengan nama Inggris.</div>'
    return f"""<style>{STYLE}
main{{padding:4px 29px 26px}}h2{{font:700 13px Consolas,monospace;color:#f4a55a;margin:22px 0 9px;letter-spacing:.04em}}
.grid{{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}}article{{background:#161c20;border-radius:6px;padding:10px 12px 11px}}
h3{{font-size:14.5px;font-weight:650;margin-bottom:6px}}h3 em{{font:700 13px Consolas,monospace;color:#74dfec;float:right}}
.body{{display:flex;align-items:center;gap:9px}}.body img{{width:80px;height:80px;margin:0 -6px 0 -8px}}
.table{{display:grid;grid-template-columns:repeat(3,24px);gap:2px}}
.table i{{height:24px;border-radius:3px;background:#1b2226;font:700 13px/24px Consolas,monospace;text-align:center;font-style:normal}}
.table i.on{{background:#2b363d}}ul{{list-style:none;padding:0;font-size:11.6px;line-height:1.38}}
li{{display:flex;gap:6px}}li b{{font:700 12px/1.38 Consolas,monospace;color:#f4a55a;width:8px;flex:none}}li span{{width:16px;flex:none}}
footer{{margin-top:20px;border-top:1px solid #303a40;padding-top:12px;font-size:13.5px}}
</style>{masthead("CREATE / QUANTUM VOYAGES", "Resep bengkel roket", right)}<main>{"".join(cards)}
<footer><b class="gold">Batangan Bintang</b>&ensp;Lebur satu Bijih Bintang di tungku atau tanur tiup.&emsp;
<b class="gold">Kristal Terakselerasi</b>&ensp;Pakai satu serpihan kecubung pada penggerak di tengah delapan kumparan,
4.000 QE.</footer></main>"""


def quick_guide():
    # A complete light rocket. Leader lines start from the projected parts.
    width, height = 505, 592
    view = preview.View(width, height, 5.35, centre=(13, 40, 8), yaw=33, pitch=17)
    parts = [("launch_pad", (0, 0, 0)), ("rocket_engine", (0, 1, 0)), ("rocket_tank_full", (0, 2, 0)),
             ("rocket_tank_full", (0, 3, 0)), ("rocket_cockpit", (0, 4, 0)), ("cargo_module", (1, 3, 0))]
    fins = [("rocket_fin", d, f) for d, f in (((0, 1, 1), "south"), ((1, 1, 0), "east"), ((-1, 1, 0), "west"),
                                              ((0, 1, -1), "north"))]
    quads = [q for name, at in parts for q in preview.faces(name, at)]
    quads += [q for name, at, facing in fins for q in preview.faces(name, at, facing)]
    rocket = preview.draw(quads, preview.View(width * 2, height * 2, 10.7, centre=(13, 40, 8), yaw=33, pitch=17))
    labels = [  # text, note, side, height of the label, point on the model
        ("Kokpit Roket", "Pasang paling atas", "right", 84, (14, 71, 16)),
        ("Modul Kargo", "Opsional, 27 slot", "right", 218, (32, 56, 12)),
        ("Mesin Roket", "Di atas landasan", "right", 340, (13, 20, 15)),
        ("Landasan", "Tetap di tempat", "right", 492, (16, 7, 12)),
        ("Tangki kedua", "Untuk sabuk asteroid", "left", 172, (6, 57, 15.5)),
        ("Tangki utama", "4.000 QE per tangki", "left", 294, (6, 41, 15.5)),
        ("Sirip Pendaratan", "Opsional, di sisi mesin", "left", 446, (-10, 18, 8)),
    ]
    lines, notes = [], []
    for name, note, side, y, point in labels:
        px, py, _ = view.place(point)
        left = side == "left"
        edge = 14 if left else width - 14
        bend = edge + 128 if left else edge - 128
        lines.append(f'<path d="M{edge} {y} H{bend} L{px:.1f} {py:.1f}"/><circle cx="{px:.1f}" cy="{py:.1f}" r="3.4"/>')
        place = f"left:{edge}px" if left else f"right:{width - edge}px;text-align:right"
        notes.append(f'<div class="label" style="top:{y - 25}px;{place}"><b>{name}</b><span>{note}</span></div>')
    steps = [
        ("Rakit dari bawah", "Siapkan lantai datar 5 × 5 di Dunia Utama. Tumpuk mesin, tangki, lalu kokpit di atas "
         "landasan tanpa celah atau lem. Sisakan 31 blok kosong di atas kokpit.", ""),
        ("Isi bahan bakar", "Hubungkan Penggerak Kuantum ke poros Create. Isi sel pada penggerak, lalu klik kanan tangki "
         "dengan sel terisi. Untuk isi ulang, pasang penggerak di sisi atau di bawah landasan. Klik kanan tangki dengan "
         "kunci pas Create.",
         f'<p class="cell"><img src="{url(picture("charged_cell", 64))}"><b class="cyan">1 sel = 4.000 QE</b>'
         '<span class="dim">50 detik pengisian pada 32 RPM</span></p>'),
        ("Terbang dengan peta", "Pegang peta tujuan dan klik kanan kokpit. Tekan B untuk membatalkan saat menanjak. "
         "Biaya sudah termasuk pulang.", "".join(
             f'<p class="trip"><img src="{url(picture(item, 64))}"><b>{name}</b><span class="dim">{tanks}</span>'
             f'<b class="cyan">{cost} QE</b></p>'
             for item, name, tanks, cost in (("lunar_chart", "Bulan", "1 tangki penuh", "4.000"),
                                             ("belt_chart", "Sabuk asteroid", "2 tangki penuh", "8.000")))),
        ("Bawa pulang hasil tambang", "Tunggu roket mendarat. Arahkan peta ke langit dan klik kanan untuk mencari bijih. "
         "Simpan hasil tambang di kargo. Klik kanan kokpit dengan peta yang sama untuk pulang.", ""),
    ]
    guide = "".join(f'<section><i class="gold mono">{n}</i><div><h3>{name}</h3><p>{text}</p>{extra}</div></section>'
                    for n, (name, text, extra) in enumerate(steps, 1))
    keys = "".join(f"<span><kbd>{key}</kbd>{text}</span>" for key, text in (
        ("Spasi / C", "Naik / turun"), ("W / S", "Maju / mundur"), ("A / D", "Putar"), ("B", "Rem"),
        ("X", "Mendarat"), ("F5", "Kamera"), ("V / Shift", "Keluar")))
    right = '<b class="mono">TACHYON 26.3</b><div class="dim">Create 6.0.10 dan Aeronautics 1.3.3</div>'
    return f"""<style>{STYLE}
main{{display:flex;gap:33px;padding:18px 29px 0}}.stage{{position:relative;width:{width}px;height:{height}px;background:#151b1f;
border-radius:8px;flex:none}}.stage>img,.stage svg{{position:absolute;inset:0;width:100%;height:100%}}
svg path{{fill:none;stroke:#7d8990;stroke-width:1}}svg circle{{fill:#f4a55a;stroke:#0f1315;stroke-width:1.5}}
.label{{position:absolute;line-height:1.3}}.label b{{display:block;font-size:14.5px}}.label span{{font-size:12.5px;color:#97a2a9;
display:block;margin-top:5px}}.size{{position:absolute;left:14px;bottom:13px;font-size:13px}}
section{{display:flex;gap:16px;padding:0 0 15px;margin-bottom:14px;border-bottom:1px solid #2a3338}}section:last-child{{border:0;margin:0}}
section>i{{font-style:normal;font-weight:700;font-size:16px;padding-top:3px}}h3{{font-size:18.5px;font-weight:650;line-height:1.3}}
section p{{color:#b9c1c5;margin-top:4px}}.cell,.trip{{display:flex;align-items:center;gap:11px;font-size:14px}}
.cell img{{width:26px;height:26px}}.trip{{background:#171e22;border-radius:5px;padding:5px 12px;margin-top:7px!important;color:#eef0ee!important}}
.trip img{{width:30px;height:30px}}.trip .dim{{margin-left:auto}}.trip .cyan{{width:78px;text-align:right}}
footer{{margin:16px 29px 0;border-top:1px solid #303a40;padding:14px 0 20px}}footer h3{{display:inline;margin-right:18px}}
.keys{{display:flex;justify-content:space-between;margin-top:13px;font-size:14px}}
kbd{{display:inline-block;background:#c9d1d6;color:#12171c;border-radius:4px;box-shadow:0 2px #87929a;font:700 13px Consolas,monospace;
padding:4px 9px;margin-right:9px}}
</style>{masthead("PENERBANGAN PERTAMA", "Create: Quantum Voyages", right)}<main><div class="stage"><img src="{url(rocket)}">
<svg viewBox="0 0 {width} {height}">{"".join(lines)}</svg>{"".join(notes)}
<div class="size"><b class="gold">Batas roket ringan</b><br>3 × 3 × 10 blok</div></div><div>{guide}</div></main>
<footer><h3>Kendali manual</h3><span class="dim">Klik kanan kokpit dengan tangan kosong untuk terbang dalam satu dimensi.</span>
<div class="keys">{keys}</div></footer>"""


def snap(browser, body, out):
    """Render twice: once to learn the page's height, once to photograph it."""
    page = ('<!doctype html><meta charset="utf-8">' + body
            + "<script>document.title='h'+Math.ceil(document.documentElement.getBoundingClientRect().height)</script>")
    with tempfile.TemporaryDirectory(prefix="poster-", ignore_cleanup_errors=True) as folder:
        root = Path(folder)
        (root / "page.html").write_text(page, encoding="utf-8")
        common = [browser, "--headless", "--disable-gpu", "--no-first-run", "--disable-extensions", "--hide-scrollbars",
                  f"--user-data-dir={root / 'profile'}", "--force-device-scale-factor=2"]
        link = (root / "page.html").as_uri()
        dom = subprocess.run([*common, "--window-size=1080,900", "--dump-dom", link], timeout=60, check=True,
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout.decode("utf-8", "replace")
        height = int(dom.split("<title>h", 1)[1].split("<", 1)[0])
        shot = root / "shot.png"
        subprocess.run([*common, f"--window-size=1080,{height}", f"--screenshot={shot}", link], timeout=60, check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        picture_ = Image.open(shot).convert("RGB").quantize(256, dither=Image.Dither.NONE)
        picture_.save(out, optimize=True)
        print(out.name, picture_.size, f"{out.stat().st_size // 1024} KB")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--browser", default=shutil.which("google-chrome") or shutil.which("chromium"))
    parser.add_argument("--out", type=Path, default=DOCS)
    args = parser.parse_args()
    if not args.browser:
        parser.error("Pass --browser with the path to Chromium, Chrome or Edge.")
    snap(args.browser, quick_guide(), args.out / "Panduan-cepat.png")
    snap(args.browser, recipes(), args.out / "Resep-roket.png")


if __name__ == "__main__":
    main()
