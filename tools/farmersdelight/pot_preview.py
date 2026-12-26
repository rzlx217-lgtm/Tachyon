"""Create an offline, recipe-backed cooking-pot preview from a local .hmod."""

import argparse
import base64
import json
from pathlib import Path
from zipfile import ZipFile


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("hmod", type=Path)
parser.add_argument("output", type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
recipes = json.loads((root / "crates/mod-farmers-delight/src/recipes.json").read_text(encoding="utf-8"))["meals"]

with ZipFile(args.hmod) as archive:
    def image(item):
        namespace, path = item.split(":", 1)
        file = f"assets/{namespace}/textures/item/{path}.png"
        try:
            raw = archive.read(file)
        except KeyError:
            return None
        return "data:image/png;base64," + base64.b64encode(raw).decode("ascii")

    catalog = []
    for ingredients, meal, servings, ticks, container, experience in recipes:
        catalog.append({
            "id": meal,
            "label": meal.split(":", 1)[1].replace("_", " ").title(),
            "ingredients": [choices[0] for choices in ingredients],
            "servings": servings,
            "ticks": ticks,
            "container": container,
            "experience": experience,
            "iconByItem": {item: image(item) for item in [meal, *[choices[0] for choices in ingredients], container] if item},
        })

data = json.dumps(catalog, ensure_ascii=False, separators=(",", ":"))
page = r'''<!doctype html>
<html lang="id"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Panci masak · Farmer’s Delight</title>
<style>
:root{color-scheme:light;--ink:#18372e;--muted:#557064;--paper:#f2eee2;--panel:#fffdf6;--line:#d5d0bd;--green:#216749;--gold:#c37824;--shadow:0 18px 55px #233b2b18}
*{box-sizing:border-box}body{margin:0;background:radial-gradient(ellipse at 82% 8%,#dce9d5 0,transparent 34rem),var(--paper);color:var(--ink);font:16px/1.55 system-ui,-apple-system,"Segoe UI",sans-serif}main{max-width:1120px;width:92%;margin:42px auto 72px}header{display:flex;align-items:end;justify-content:space-between;gap:24px;border-bottom:1px solid var(--line);padding:0 0 24px}h1,h2,p{margin:0}h1{font:600 clamp(2.6rem,6vw,5rem)/.98 Georgia,serif;letter-spacing:-.05em;margin:.25em 0}h2{font:600 1.35rem Georgia,serif}header p{color:var(--muted);max-width:52ch}.eyebrow{font:700 .74rem/1.4 ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase;color:#9a5420}.badge{white-space:nowrap;border:1px solid #b7cbb5;border-radius:99px;padding:.38rem .75rem;color:#23573e;background:#f8fff4;font-size:.85rem}.layout{display:grid;grid-template-columns:minmax(0,1.2fr) minmax(290px,.8fr);gap:22px;margin-top:24px}.panel{background:var(--panel);border:1px solid var(--line);border-radius:18px;box-shadow:var(--shadow);padding:22px}.panel-head{display:flex;justify-content:space-between;align-items:center;gap:12px;margin-bottom:18px}.model{display:grid;grid-template-columns:1fr 150px;gap:18px;align-items:center}.pot-top{position:relative;background:linear-gradient(155deg,#766958,#413d34 55%,#292b25);border:7px solid #948675;border-radius:22px;padding:17px;box-shadow:inset 0 4px 8px #fff3,0 15px 22px #28261d30}.slots{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}.cell{min-height:82px;border:1px solid #b1aa96;background:#ebe5d5;border-radius:11px;display:flex;align-items:center;justify-content:center;flex-direction:column;position:relative;color:#667166;font-size:.75rem;overflow:hidden}.cell img,.food img,.option img{width:40px;height:40px;image-rendering:pixelated;object-fit:contain}.cell .count{position:absolute;right:7px;bottom:3px;color:var(--ink);font:700 .76rem ui-monospace,monospace}.cell small{font-size:.64rem;color:#607066}.cell.ready{background:#e4f1df;border-color:#8ba97a}.cell.output{background:#fff0d5;border-color:#d7a460}.heat{height:13px;background:#ddd4bf;border-radius:99px;overflow:hidden;margin:14px 3px 4px}.heat span{display:block;height:100%;width:0;background:linear-gradient(90deg,#e89436,#ffca62);transition:width .18s}.pot-side{display:grid;gap:8px}.cell.compact{min-height:70px}.fire{width:54px;height:54px;margin:0 auto 8px;display:grid;place-items:center;background:#eee5d5;border-radius:15px;font-size:1.8rem}.fire.on{background:#fff0d6;filter:drop-shadow(0 0 12px #e7a24470)}.side-label{text-align:center;color:var(--muted);font-size:.74rem}.caption{margin-top:12px;color:var(--muted);font-size:.83rem}.field{display:grid;gap:6px;margin-bottom:14px}label{font-size:.82rem;font-weight:650;color:var(--muted)}select{width:100%;background:white;color:var(--ink);font:inherit;border:1px solid #b8b5a7;border-radius:9px;padding:10px}button{border:1px solid #a7ad9e;border-radius:9px;background:#fff;color:var(--ink);padding:10px 12px;font:650 .88rem system-ui;cursor:pointer;transition:.15s}button:hover{border-color:var(--green);transform:translateY(-1px)}button:focus-visible,select:focus-visible{outline:3px solid #e59b3e;outline-offset:2px}.primary{background:var(--green);color:white;border-color:var(--green)}.row{display:flex;flex-wrap:wrap;gap:8px}.row button{flex:1}.readout{display:grid;grid-template-columns:1fr auto;gap:5px 10px;margin:18px 0;padding:14px;border-radius:11px;background:#f1f2e8;color:var(--muted);font-size:.85rem}.readout strong{color:var(--ink);font-variant-numeric:tabular-nums}.notice{min-height:48px;margin-top:12px;padding:10px 12px;border-left:3px solid var(--gold);background:#fbf3e4;border-radius:0 8px 8px 0;color:#594d3c;font-size:.86rem}.recipe-row{display:flex;align-items:center;gap:12px;margin:16px 0 4px}.recipe-row img{width:50px;height:50px;object-fit:contain;image-rendering:pixelated}.recipe-row strong{display:block;text-transform:capitalize}.recipe-row small{color:var(--muted)}.rules{margin-top:22px;display:grid;grid-template-columns:repeat(3,1fr);gap:12px}.rule{border-top:2px solid #a5b999;padding:12px 3px;color:var(--muted);font-size:.84rem}.rule strong{display:block;color:var(--ink);margin-bottom:3px}.footer{margin-top:22px;color:var(--muted);font-size:.8rem}.sr{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border:0}
@media(max-width:760px){main{margin-top:26px}.layout{grid-template-columns:1fr}.model{grid-template-columns:1fr 118px}.panel{padding:17px}.cell{min-height:68px}.rules{grid-template-columns:1fr}header{align-items:start;flex-direction:column}.badge{white-space:normal}}
.cell{min-width:0;overflow-wrap:anywhere;text-align:center;padding:4px}.cell.ready{padding-bottom:20px}.pot-top,.model>*{min-width:0}
@media(max-width:530px){.model{grid-template-columns:minmax(0,1fr)}.pot-side{grid-template-columns:repeat(3,minmax(0,1fr));align-items:center}.fire{display:none}.pot-top{padding:8px}.panel-head{flex-wrap:wrap}.caption{margin-bottom:6px}}
</style>
<main><header><div><div class="eyebrow">Tachyon · Farmer’s Delight 1.3.4</div><h1>Panci masak</h1><p>Pratinjau lokal interaktif untuk isi panci, waktu memasak, wadah saji, dan hasil. Waktu masak dan contoh bahan berasal dari indeks resep port.</p></div><span class="badge">Simulasi offline · tanpa server</span></header>
<div class="layout"><section class="panel"><div class="panel-head"><h2>Isi panci</h2><span class="badge" id="heatBadge">Api menyala</span></div><div class="model"><div><div class="pot-top"><div class="slots" id="inputs"></div><div class="heat"><span id="progress"></span></div></div><div class="caption">Enam slot bahan di bagian atas. Satu bahan per slot pada siklus contoh ini.</div></div><div class="pot-side"><div class="fire" id="fire">♨</div><div class="side-label">Slot 6 · hidangan<br><span id="mealLabel">Kosong</span></div><div class="cell compact" id="containerCell">Slot 7<br><small>wadah saji</small></div><div class="cell compact output" id="outputCell">Slot 8<br><small>keluaran</small></div></div></div><div class="readout"><span>Progres</span><strong id="time">0 / 0 tick</strong><span>Estimasi</span><strong id="seconds">—</strong><span>Nilai dasar XP</span><strong id="xp">0 XP</strong></div><div class="notice" id="notice" aria-live="polite">Pilih resep lalu isi bahan untuk mulai.</div></section>
<section class="panel"><div class="panel-head"><h2>Pengaturan</h2></div><div class="field"><label for="recipe">Resep panci</label><select id="recipe"></select></div><div class="recipe-row"><img id="mealIcon" alt=""><div><strong id="mealName"></strong><small id="recipeMeta"></small></div></div><div class="row"><button class="primary" id="fill">Isi bahan resep</button><button id="container">Masukkan wadah</button></div><div class="row" style="margin-top:8px"><button id="heat">Padamkan api</button><button id="tick">Majukan 20 tick</button><button id="take">Ambil hasil</button><button id="reset">Ulangi</button></div><div class="caption">Memasak memakai jumlah tick resep. Saat hidangan matang, panci menyimpannya di slot 6. Wadah yang cocok memindahkan porsi ke slot 8.</div></section></div>
<section class="rules"><div class="rule"><strong>Hopper dari atas</strong>Mengisi enam slot bahan. Komponen item dipertahankan.</div><div class="rule"><strong>Sisi dan bawah</strong>Item dari samping atau bawah masuk ke slot wadah. Ekstraksi selain dari atas hanya mengambil keluaran.</div><div class="rule"><strong>Slot hidangan</strong>Slot 6 tidak dapat diakses otomatis. Comparator tetap menghitung isi slot ini.</div></section><p class="footer">File ini memakai ikon yang tersedia di paket lokal. Hidangan yang memerlukan mod pendamping mungkin belum dapat dimasak di profil tanpa mod tersebut.</p></main>
<script>
const recipes = RECIPES;
const $ = id => document.getElementById(id);
let recipe, progress, lit, ingredients, meal, container, output, xp;

function icon(item) {
  const src = recipe.iconByItem[item];
  return src ? `<img src="${src}" alt="">` : '';
}
function label(item) {
  return item ? item.split(':').pop().replaceAll('_', ' ') : 'Kosong';
}
function draw(message) {
  $('inputs').innerHTML = Array.from({length: 6}, (_, i) => {
    const item = ingredients[i];
    return `<div class="cell ${item ? 'ready' : ''}">${icon(item)}<small>${item ? label(item) : `Slot ${i}`}</small>${item ? '<span class="count">1</span>' : ''}</div>`;
  }).join('');
  $('mealLabel').textContent = meal ? `${recipe.servings} × ${label(meal)}` : 'Kosong';
  $('containerCell').innerHTML = `${icon(container)}${container ? label(container) : 'Slot 7'}<small>wadah saji</small>`;
  $('outputCell').innerHTML = output ? `${icon(output)}${recipe.servings} × ${label(output)}<small>hasil siap</small>` : 'Slot 8<small>keluaran</small>';
  $('progress').style.width = `${progress / recipe.ticks * 100}%`;
  $('time').textContent = `${progress} / ${recipe.ticks} tick`;
  $('seconds').textContent = ingredients.length ? `${(recipe.ticks - progress) / 20} detik dengan api` : '—';
  $('xp').textContent = `${xp.toFixed(2)} XP`;
  $('fire').classList.toggle('on', lit);
  $('heatBadge').textContent = lit ? 'Api menyala' : 'Api padam';
  $('heat').textContent = lit ? 'Padamkan api' : 'Nyalakan api';
  $('notice').textContent = message;
  $('tick').disabled = !ingredients.length;
  $('take').disabled = !output;
  $('container').disabled = !recipe.container || !!container || !!output;
  $('fill').disabled = !!(meal || output || ingredients.length);
  const src = recipe.iconByItem[recipe.id];
  $('mealIcon').hidden = !src;
  if (src) $('mealIcon').src = src;
  $('mealName').textContent = recipe.label;
  $('recipeMeta').textContent = `${recipe.servings} porsi · ${recipe.ticks} tick · ${recipe.experience} XP · ${recipe.container ? label(recipe.container) : 'tanpa wadah'}`;
}
function choose() {
  recipe = recipes[Number($('recipe').value)];
  ingredients = [];
  progress = xp = 0;
  meal = container = output = null;
  lit = true;
  draw('Isi bahan untuk memulai. Satu simulasi memasak satu resep.');
}
function serve() {
  if (!meal) return draw(`${label(container)} masuk ke slot wadah.`);
  if (recipe.container && !container) return draw(`Masakan matang. Masukkan ${label(recipe.container)} untuk menyajikan.`);
  output = meal;
  meal = container = null;
  draw(`${recipe.servings} porsi siap diambil dari slot keluaran.`);
}
$('recipe').innerHTML = recipes.map((r, i) => `<option value="${i}">${r.label}</option>`).join('');
$('recipe').onchange = choose;
$('fill').onclick = () => {
  ingredients = [...recipe.ingredients];
  progress = 0;
  draw(`${ingredients.length} slot bahan diisi. ${lit ? 'Majukan waktu untuk memasak.' : 'Nyalakan api untuk mulai.'}`);
};
$('container').onclick = () => { container = recipe.container; serve(); };
$('heat').onclick = () => {
  lit = !lit;
  draw(lit ? 'Api dinyalakan.' : 'Api padam. Progres berkurang dua tick per tick.');
};
$('tick').onclick = () => {
  if (!ingredients.length) return;
  progress = Math.max(0, Math.min(recipe.ticks, progress + (lit ? 20 : -40)));
  if (progress < recipe.ticks) return draw(lit ? 'Masakan sedang dimasak.' : 'Panci mendingin.');
  ingredients = [];
  meal = recipe.id;
  xp = recipe.experience;
  serve();
};
$('take').onclick = () => {
  if (!output) return;
  output = null;
  progress = xp = 0;
  draw(`Diambil ${recipe.servings} porsi. Di game, pecahan XP dibulatkan berdasarkan peluang.`);
};
$('reset').onclick = choose;
choose();
</script></html>'''.replace("RECIPES", data)
args.output.write_text(page, encoding="utf-8")
print(f"Wrote {args.output} ({len(page.encode('utf-8')):,} bytes, {len(catalog)} recipes)")
