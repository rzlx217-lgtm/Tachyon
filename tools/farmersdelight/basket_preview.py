"""Create a standalone six-way basket collection-area preview from an .hmod package."""

import argparse
import base64
from pathlib import Path
from zipfile import ZipFile


def image_uri(package: ZipFile, name: str) -> str:
    data = base64.b64encode(package.read(name)).decode("ascii")
    return f"data:image/png;base64,{data}"


def render(package: ZipFile) -> str:
    textures = {
        "wood_side": image_uri(package, "assets/farmersdelight/textures/block/wooden_basket_side.png"),
        "wood_top": image_uri(package, "assets/farmersdelight/textures/block/wooden_basket_top.png"),
        "wood_bottom": image_uri(package, "assets/farmersdelight/textures/block/wooden_basket_bottom.png"),
        "bamboo_side": image_uri(package, "assets/farmersdelight/textures/block/bamboo_basket_side.png"),
        "bamboo_top": image_uri(package, "assets/farmersdelight/textures/block/bamboo_basket_top.png"),
        "bamboo_bottom": image_uri(package, "assets/farmersdelight/textures/block/bamboo_basket_bottom.png"),
    }
    cards = "".join(
        f'<button class="direction" type="button" data-face="{face}" aria-pressed="{str(face == "north").lower()}">{label}</button>'
        for face, label in (("down", "Bawah"), ("up", "Atas"), ("north", "Utara"),
                            ("south", "Selatan"), ("west", "Barat"), ("east", "Timur"))
    )
    return f'''<!doctype html>
<html lang="id"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Keranjang Farmer's Delight · Tachyon</title>
<style>
:root{{color-scheme:light;--ink:#21382e;--muted:#647468;--paper:#f4f0e5;--panel:#fffdf7;--line:#dad3c0;--green:#276849;--gold:#d09b44;--shade:#30392f}}
*{{box-sizing:border-box}}body{{margin:0;background:radial-gradient(ellipse at 15% 0,#e5eddb,transparent 35rem),var(--paper);color:var(--ink);font:16px/1.5 system-ui,"Segoe UI",sans-serif}}main{{width:min(1060px,92vw);margin:42px auto 70px}}header{{display:flex;align-items:end;justify-content:space-between;gap:18px;border-bottom:1px solid var(--line);padding-bottom:23px}}.eyebrow{{color:#8b5826;text-transform:uppercase;letter-spacing:.14em;font:700 .72rem ui-monospace,monospace}}h1{{margin:.2em 0;font:600 clamp(2.4rem,6vw,4.5rem)/1 Georgia,serif;letter-spacing:-.045em}}h2,p{{margin:0}}header p,.muted{{color:var(--muted)}}.badge{{border:1px solid #b8cdb5;background:#f5fbef;border-radius:2rem;padding:.38rem .78rem;color:#28583b;font-size:.82rem;white-space:nowrap}}.layout{{display:grid;grid-template-columns:1.15fr .85fr;gap:18px;margin-top:22px}}.panel{{background:var(--panel);border:1px solid var(--line);border-radius:18px;padding:21px;box-shadow:0 14px 42px #35402b12}}.scene{{display:grid;grid-template-columns:minmax(220px,1fr) minmax(160px,.7fr);align-items:center;gap:17px;min-height:290px;background:linear-gradient(150deg,#edf0df,#e1e8d6);border-radius:15px;padding:19px}}.block{{width:158px;height:158px;margin:0 auto;position:relative;transform:rotate(-8deg) rotateY(-12deg);filter:drop-shadow(9px 17px 10px #27382d35)}}.side{{position:absolute;inset:42px 0 0;background-image:url("{textures['wood_side']}");background-size:32px 32px;image-rendering:pixelated;border:4px solid #4b4638;border-radius:12px 12px 18px 18px;display:grid;place-items:center;overflow:hidden}}.side:after{{content:"";position:absolute;inset:17px 15px 23px;background:#302d24;border:5px solid #986e43;border-radius:48% 48% 12px 12px;box-shadow:inset 0 0 18px #171813}}.top{{position:absolute;z-index:2;left:2px;top:3px;width:154px;height:52px;border:4px solid #514838;border-radius:50%;background-image:url("{textures['wood_top']}");background-size:32px 32px;image-rendering:pixelated;box-shadow:inset 0 0 0 12px #624d38,0 5px 7px #1f261d35}}.bottom{{position:absolute;z-index:1;left:2px;bottom:-4px;width:154px;height:49px;border:4px solid #514838;border-radius:50%;background-image:url("{textures['wood_bottom']}");background-size:32px 32px;image-rendering:pixelated}}.bamboo .side{{background-image:url("{textures['bamboo_side']}")}}.bamboo .top{{background-image:url("{textures['bamboo_top']}")}}.bamboo .bottom{{background-image:url("{textures['bamboo_bottom']}")}}.range-title{{font-weight:700;margin-bottom:9px}}.grid{{display:grid;grid-template-columns:repeat(5,1fr);gap:5px;max-width:220px}}.cell{{aspect-ratio:1;border:1px solid #c5ccb9;background:#f9f8ef;border-radius:7px;display:grid;place-items:center;color:#8b9687;font-size:.68rem}}.cell.center{{background:#2b6849;color:white;border-color:#225539;font-weight:700}}.cell.active{{background:#e6bd68;color:#4a3816;border-color:#c69537;font-weight:650}}.legend{{display:flex;gap:14px;margin-top:10px;color:var(--muted);font-size:.76rem}}.dot{{display:inline-block;width:10px;height:10px;border-radius:3px;margin-right:5px;background:#2b6849}}.dot.active{{background:#e6bd68}}.directions{{display:grid;grid-template-columns:repeat(3,1fr);gap:8px;margin:15px 0}}button{{font:650 .86rem system-ui;color:var(--ink);background:white;border:1px solid #c8c7b9;border-radius:9px;padding:9px 12px;cursor:pointer}}button[aria-pressed=true],button:hover{{background:var(--green);border-color:var(--green);color:white}}button:focus-visible,select:focus-visible{{outline:3px solid var(--gold);outline-offset:2px}}.field{{display:grid;gap:6px;margin-bottom:13px}}label{{font-weight:650;font-size:.82rem;color:var(--muted)}}select{{width:100%;background:white;border:1px solid #c8c7b9;border-radius:9px;padding:10px;color:var(--ink);font:inherit}}.readout{{margin-top:15px;padding:13px;border-radius:11px;background:#f0f1e6;color:var(--muted);font-size:.88rem}}.readout strong{{color:var(--ink)}}.rules{{display:grid;grid-template-columns:repeat(3,1fr);gap:13px;margin-top:17px}}.rule{{border-top:2px solid #a4b898;padding:12px 3px;color:var(--muted);font-size:.84rem}}.rule strong{{display:block;color:var(--ink);margin-bottom:3px}}footer{{margin-top:19px;color:var(--muted);font-size:.78rem}}@media(max-width:760px){{main{{margin-top:25px}}.layout{{grid-template-columns:1fr}}.scene{{grid-template-columns:1fr 1fr;min-height:240px}}header{{align-items:start;flex-direction:column}}.badge{{white-space:normal}}.rules{{grid-template-columns:1fr}}}}@media(max-width:420px){{.panel{{padding:15px}}.scene{{gap:7px;padding:10px}}.block{{transform:scale(.82) rotate(-8deg)}}.directions{{gap:5px}}button{{padding:8px 5px}}}}
</style>
<main><header><div><div class="eyebrow">Farmer's Delight 1.3.4 · Tachyon</div><h1>Keranjang pengumpul</h1><p>Simulasi enam arah bukaan, jangkauan dua blok, dan status redstone.</p></div><span class="badge">Preview offline · bukan simulasi game</span></header>
<div class="layout"><section class="panel"><div class="scene"><div class="block" id="block"><div class="top"></div><div class="side"></div><div class="bottom"></div></div><div><div class="range-title" id="plane">Area pengumpulan</div><div class="grid" id="grid" role="img" aria-label="Diagram area pengumpulan"></div><div class="legend"><span><i class="dot"></i>Keranjang</span><span><i class="dot active"></i>Jangkauan</span></div></div></div><div class="readout" id="description" aria-live="polite"></div></section>
<section class="panel"><h2>Arah dan perilaku</h2><div class="directions" aria-label="Arah bukaan">{cards}</div><div class="field"><label for="material">Bahan keranjang</label><select id="material"><option value="wood">Kayu</option><option value="bamboo">Bambu</option></select></div><div class="field"><label for="power">Sinyal tetangga</label><select id="power"><option value="off">Tidak ada redstone · pengumpulan aktif</option><option value="on">Ada redstone · pengumpulan berhenti</option></select></div><div class="readout" id="comparator"></div></section></div>
<section class="rules"><div class="rule"><strong>27 slot</strong>Keranjang kayu dan bambu memakai menu tiga baris yang sama.</div><div class="rule"><strong>Jeda transfer</strong>Pengumpulan yang berhasil memberi jeda delapan tick.</div><div class="rule"><strong>Comparator</strong>Keluaran mengikuti kepenuhan 27 slot, dari 0 sampai 15.</div></section>
<footer>Gambar tekstur disematkan dari paket .hmod yang dipilih. Bukaan enam arah dan keadaan penuh di sini adalah diagram visual. Gunakan <code>basket_test.py</code> pada EXE Windows untuk memeriksa perilaku game.</footer></main>
<script>
const directions={{north:[0,-1],east:[1,0],south:[0,1],west:[-1,0],up:[0,-1],down:[0,1]}};
const labels={{north:"utara",east:"timur",south:"selatan",west:"barat",up:"atas",down:"bawah"}};
const grid=document.querySelector('#grid');
for(let i=0;i<25;i++){{const cell=document.createElement('span');cell.className='cell';cell.dataset.cell=String(i);grid.append(cell)}}
let selected = 'north';
const buttons = document.querySelectorAll('.direction');
const material = document.querySelector('#material');
const power = document.querySelector('#power');
function update(face) {{
  selected = face;
  const [dx, dy] = directions[face];
  const vertical = face === 'up' || face === 'down';
  const disabled = power.value === 'on';
  buttons.forEach(b => b.setAttribute('aria-pressed', String(b.dataset.face === face)));
  document.querySelector('#plane').textContent = vertical ? 'Tampak samping' : 'Tampak atas';
  for (const cell of grid.children) cell.className = 'cell';
  grid.children[12].className = 'cell center';
  if (!disabled) grid.children[(2 + dy) * 5 + 2 + dx].className = 'cell active';
  grid.setAttribute('aria-label', disabled ? 'Kolektor berhenti' : 'Keranjang dan satu blok ke ' + labels[face]);
  document.querySelector('#block').classList.toggle('bamboo', material.value === 'bamboo');
  document.querySelector('#description').innerHTML = '<strong>Bukaan ke ' + labels[face] + '.</strong> ' +
    (disabled ? 'Sinyal redstone menghentikan pengumpulan item.' :
      'Keranjang mengambil item di dalamnya dan di satu blok ke arah bukaan.');
  document.querySelector('#comparator').innerHTML = '<strong>enabled=' + !disabled + '</strong><br>' +
    'Komparator tetap membaca isi keranjang. Keranjang penuh memberi daya 15.';
}}
buttons.forEach(b => b.addEventListener('click', () => update(b.dataset.face)));
for (const input of [material, power]) input.addEventListener('change', () => update(selected));
update(selected);
</script></html>'''


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hmod", type=Path, help="converted Farmer's Delight package")
    parser.add_argument("output", type=Path, help="destination HTML file")
    args = parser.parse_args()
    with ZipFile(args.hmod.resolve(strict=True)) as package:
        page = render(package)
    args.output.write_text(page, encoding="utf-8")
    print(f"Wrote {args.output} ({len(page.encode('utf-8')):,} bytes)")


if __name__ == "__main__":
    main()
