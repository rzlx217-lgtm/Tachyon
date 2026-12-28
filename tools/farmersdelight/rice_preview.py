"""Build an offline rice field guide from a converted Farmer's Delight package."""

import argparse
import base64
import json
from pathlib import Path
from zipfile import ZipFile


def render(package: ZipFile) -> str:
    root = "assets/farmersdelight/"

    def texture(name):
        data = package.read(f"{root}textures/{name}.png")
        return "data:image/png;base64," + base64.b64encode(data).decode("ascii")

    def stages(name, variants):
        states = json.loads(package.read(f"{root}blockstates/{name}.json"))["variants"]
        for variant in variants:
            model = states[variant]["model"].removeprefix("farmersdelight:")
            cross = json.loads(package.read(f"{root}models/{model}.json"))["textures"]["cross"]
            yield texture(cross.removeprefix("farmersdelight:"))

    stalks = list(stages("rice", [f"age={age},supporting=false" for age in range(4)]
                         + ["age=3,supporting=true"]))
    tops = list(stages("rice_panicles", [f"age={age}" for age in range(4)]))
    buttons = "".join(
        f'<button data-step="{i}" aria-label="{part} umur {i % 4}">'
        f'<img src="{tex}" alt="">{i % 4}</button>'
        for part, start, images in (("Batang", 0, stalks[:4]), ("Malai", 4, tops))
        for i, tex in enumerate(images, start)
    )
    return f'''<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Padi | Farmer's Delight 1.3.4</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;background:#f6f3e7;color:#203d31;font:16px/1.5 system-ui,sans-serif}}
main{{max-width:970px;margin:auto;padding:clamp(16px,4vw,46px)}}header{{display:flex;align-items:center;gap:16px;margin-bottom:26px}}
img{{image-rendering:pixelated}}header img{{width:56px}}h1{{font:700 38px/1.2 Georgia,serif;margin:0}}
small,.caption{{font:bold 12px/1.6 system-ui;letter-spacing:.13em;text-transform:uppercase}}
article{{display:grid;grid-template-columns:4fr 5fr;background:#fffef8;border:1px solid #d4d8c6;border-radius:20px;overflow:hidden}}
figure{{--size:clamp(110px,17vw,165px);margin:0;display:flex;flex-direction:column;align-items:center;justify-content:end;
background:linear-gradient(#a5d9df,#fff2c7);position:relative;isolation:isolate;padding-top:40px}}
figure img{{width:var(--size);height:var(--size)}}#pool{{position:relative;width:100%;display:flex;justify-content:center}}
#pool:after{{content:'';position:absolute;inset:5% 0 0;background:linear-gradient(#228ba536,#147b8c8f),#6fbeb94f;border-top:4px solid #e0fffc}}
#pool.dry:after{{display:none}}#soil{{background-color:#70513c;background-image:linear-gradient(90deg,transparent 70%,#4d382c8c 70%),linear-gradient(0deg,transparent 70%,#9b6d4980 70%),repeating-linear-gradient(90deg,#795740 0 16px,#6a4934 16px 31px,#896247 31px 43px);background-size:19px 17px,17px 19px,43px 22px;background-position:0 0,5px 2px,0 0;image-rendering:pixelated;height:66px;width:100%}}
#soil.stone{{background:#767971}}#shade{{position:absolute;inset:0;background:#11192f;pointer-events:none}}
figcaption{{position:absolute;left:18px;top:16px;padding:6px 12px;border-radius:12px;background:#fffef8ed;font-weight:bold}}
section{{padding:clamp(18px,3vw,32px)}}.labels{{display:grid;grid-template-columns:1fr 1fr;margin-bottom:8px}}
nav{{display:grid;grid-template-columns:repeat(8,1fr);gap:4px}}button{{cursor:pointer;background:#edf1df;border:2px solid transparent;border-radius:8px;color:inherit;min-width:0;padding:6px 1px;font:inherit}}
button img{{display:block;width:100%;max-width:42px;margin:auto}}button[aria-pressed=true]{{border-color:#206349;background:#dce9b9;font-weight:bold}}
button:hover{{border-color:#648662}}button:focus-visible,input:focus-visible{{outline:3px solid #bb631e;outline-offset:2px}}
label{{display:flex;align-items:center;gap:10px;margin-top:10px}}input{{accent-color:#25684b}}input[type=range]{{width:100%;margin:12px 0}}
input[type=checkbox]{{width:19px;height:19px;margin:0}}label[for=light]{{justify-content:space-between;margin-top:24px}}
output{{font-weight:bold;font-variant-numeric:tabular-nums}}#note{{background:#f2f4e5;border-radius:12px;padding:16px;margin-top:22px;min-height:114px}}
#note p{{margin:4px 0 0}}footer{{font-size:14px;margin-top:18px;color:#516558}}
@media(max-width:720px){{article{{grid-template-columns:1fr}}figure{{--size:108px;padding-top:52px}}#soil{{height:30px}}h1{{font-size:30px}}}}
</style></head><body><main>
<header><img alt="" src="{texture('item/rice')}"><div><small>Tachyon &nbsp; / &nbsp; Farmer's Delight 1.3.4</small><h1>Menanam padi</h1></div></header>
<article><figure><img id="top" alt=""><div id="pool"><img id="stem" alt=""></div><div id="soil"></div>
<div id="shade"></div><figcaption id="stage"></figcaption></figure>
<section><div class="labels caption"><span>Batang</span><span>Malai</span></div>
<nav aria-label="Pilih tahap pertumbuhan">{buttons}</nav>
<label for="light">Cahaya di atas batang / pada malai <output id="value" for="light"></output></label>
<input id="light" type="range" min="0" max="15" value="9">
<label><input id="water" type="checkbox" checked>Ada sumber air</label>
<label><input id="fertile" type="checkbox" checked>Tanah yang sesuai</label>
<label><input id="space" type="checkbox" checked>Ruang untuk malai</label>
<div id="note" role="status"><strong id="title"></strong><p id="detail"></p></div></section></article>
<footer>Pilih umur untuk melihat tekstur asli paket. Sumber air menempati ruang batang tepat di atas tanah. Tanaman nyata menerima cahaya dari atas batang, sedangkan malai memeriksa cahayanya sendiri. Waktu tumbuh bergantung pada tick acak.</footer>
</main><script>
const el = id => document.getElementById(id);
const stages = [...document.querySelectorAll('button[data-step]')];
let step = 6;
function draw() {{
  const light = Number(el('light').value), water = el('water').checked, soil = el('fertile').checked, space = el('space').checked;
  const planted = soil && water, sprouted = planted && step >= 4 && space && light >= 8;
  for (const b of stages) b.setAttribute('aria-pressed', Number(b.dataset.step) === step);
  el('value').textContent = light + ' / 15';
  el('pool').classList.toggle('dry', !water);
  el('soil').classList.toggle('stone', !soil);
  el('shade').style.opacity = (15-light) / 24;
  el('stem').src = sprouted ? '{stalks[4]}' : stages[Math.min(step, 3)].firstElementChild.src;
  el('top').src = stages[Math.max(step, 4)].firstElementChild.src;
  el('stem').style.visibility = planted ? 'visible' : 'hidden';
  el('top').style.visibility = sprouted ? 'visible' : 'hidden';
  el('stage').textContent = !planted ? 'Belum ditanam' : sprouted ? 'Malai umur ' + (step-4) : 'Batang umur ' + Math.min(step, 3);
  let title, detail;
  if (!soil) [title,detail] = ['Tanah tidak cocok', 'Ganti batu dengan tanah, rumput, podzol, miselium, lumut, lumpur, atau lahan pertanian biasa.'];
  else if (!water) [title,detail] = ['Air terlalu sedikit', 'Tanam beras di sumber air sedalam satu blok di atas tanah.'];
  else if (step < 3) [title,detail] = light < 6 ? ['Pertumbuhan berhenti', 'Batang muda perlu cahaya minimal 6 di atasnya.'] : ['Batang dapat tumbuh', 'Setiap tick acak memberi peluang 1 dari 3 untuk naik satu umur.'];
  else if (!space) [title,detail] = ['Ruang terhalang', 'Kosongkan satu blok di atas batang agar malai dapat muncul.'];
  else if (light < 8) [title,detail] = ['Terlalu gelap untuk malai', 'Malai perlu cahaya minimal 8. Malai yang sudah ada lepas saat blok tetangga berubah.'];
  else if (step === 3) [title,detail] = ['Siap membentuk malai', 'Saat batang berhasil tumbuh lagi, malai umur 0 muncul di atasnya.'];
  else if (step === 7) [title,detail] = ['Padi matang', 'Batang dan malai tidak lagi menerima tepung tulang.'];
  else if (light === 8) [title,detail] = ['Malai bertahan', 'Naikkan cahaya menjadi 9 agar malai dapat tumbuh secara alami.'];
  else [title,detail] = ['Malai dapat tumbuh', 'Tanpa lahan pertanian di sekitarnya, peluang tumbuhnya 1 dari 26 per tick acak.'];
  el('title').textContent = title;
  el('detail').textContent = detail;
}}
for (const b of stages) b.onclick = () => {{step = Number(b.dataset.step); draw()}};
for (const id of ['light','water','fertile','space']) el(id).oninput = draw;
draw();
</script></body></html>'''


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hmod", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as package:
        page = render(package)
    args.output.write_text(page, encoding="utf-8")
    print(f"Wrote {args.output} ({len(page.encode('utf-8')):,} bytes)")


if __name__ == "__main__":
    main()
