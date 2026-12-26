"""Create an offline preview of Farmer's Delight pies and feast servings."""

import argparse
import base64
import json
from pathlib import Path
from zipfile import ZipFile

BLOCKS = [
    ("apple_pie", "Pie apel", "pie", "apple_pie_slice", False, 4, 0),
    ("chocolate_pie", "Pie cokelat", "pie", "chocolate_pie_slice", False, 4, 0),
    ("pumpkin_pie", "Pie labu", "pie", "pumpkin_pie_slice", False, 4, 0),
    ("sweet_berry_cheesecake", "Kue keju beri", "pie", "sweet_berry_cheesecake_slice", False, 4, 0),
    ("roast_chicken_block", "Ayam panggang", "feast", "roast_chicken", True, 4, 0),
    ("stuffed_pumpkin_block", "Labu isi", "feast", "stuffed_pumpkin", True, 4, 0),
    ("honey_glazed_ham_block", "Ham madu", "feast", "honey_glazed_ham", True, 4, 0),
    ("shepherds_pie_block", "Pai Shepherd", "feast", "shepherds_pie", True, 4, 0),
    ("gleaming_salad_block", "Salad bercahaya", "feast", "gleaming_salad", True, 4, 3),
    ("rice_roll_medley_block", "Medley sushi", "feast", "rice_roll_medley_block", False, 8, 0),
]
ROLLS = {
    "8": "kelp_roll_slice", "7": "kelp_roll_slice", "6": "kelp_roll_slice",
    "5": "salmon_roll", "4": "salmon_roll", "3": "salmon_roll",
    "2": "cod_roll", "1": "cod_roll",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hmod", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as archive:
        bad = archive.testzip()
        if bad:
            parser.error(f"damaged package entry {bad}")

        def icon(name):
            path = f"assets/farmersdelight/textures/item/{name}.png"
            content = archive.read(path)
            return "data:image/png;base64," + base64.b64encode(content).decode("ascii")

        entries = []
        for block, label, kind, serving, bowl, maximum, emission in BLOCKS:
            outputs = ROLLS if block == "rice_roll_medley_block" else {str(n): serving for n in range(1, maximum + 1)}
            entries.append({
                "block": "farmersdelight:" + block, "label": label, "kind": kind,
                "serving": "farmersdelight:" + serving, "bowl": bowl, "maximum": maximum,
                "emission": emission, "icon": icon("debug_pumpkin_pie" if block == "pumpkin_pie" else block), "servingIcon": icon(serving), "outputs": outputs,
            })

    payload = json.dumps(entries, ensure_ascii=False, separators=(",", ":"))
    page = r'''<!doctype html>
<html lang="id"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Pie dan hidangan · Farmer’s Delight</title>
<style>
:root{color-scheme:light;--ink:#233a2c;--muted:#657568;--paper:#f1ecdf;--panel:#fffdf6;--line:#d9d1be;--green:#346b4d;--orange:#d27b36}*{box-sizing:border-box}body{margin:0;color:var(--ink);background:radial-gradient(ellipse at 15% 10%,#dbe9d6,transparent 34rem),var(--paper);font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}main{max-width:1000px;width:92%;margin:38px auto 70px}header{padding-bottom:22px;border-bottom:1px solid var(--line)}.eyebrow{font:700 .76rem ui-monospace,monospace;letter-spacing:.13em;text-transform:uppercase;color:#895330}h1{font:600 clamp(2.5rem,6vw,4.5rem)/1 Georgia,serif;letter-spacing:-.045em;margin:.35em 0}header p{max-width:62ch;color:var(--muted);margin:0}.grid{display:grid;grid-template-columns:1fr 1fr;gap:22px;margin-top:24px}.panel{background:var(--panel);border:1px solid var(--line);border-radius:18px;padding:22px;box-shadow:0 16px 48px #28342612}.stage{min-height:300px;display:grid;place-items:center;position:relative;overflow:hidden;border-radius:14px;background:linear-gradient(160deg,#f7f0de,#e8e5d3);transition:background .2s}.stage.glow{background:radial-gradient(circle,#fff7c5 0,#e8f0cf 28%,#e8e5d3 72%)}.plate{width:210px;height:210px;border-radius:50%;display:grid;place-items:center;background:radial-gradient(circle,#fffdf5 0 53%,#ded9ca 54% 57%,#f6f2e6 58% 67%,#c5bba7 68% 70%,#eee9da 71%);box-shadow:0 14px 28px #3c32251c}.plate img{width:126px;height:126px;object-fit:contain;image-rendering:pixelated;filter:drop-shadow(0 8px 8px #30251b28);transition:transform .2s,opacity .2s}.stage.glow .plate{filter:drop-shadow(0 0 23px #f3cb52aa)}.crumbs{position:absolute;inset:0;pointer-events:none}.crumbs i{position:absolute;width:9px;height:9px;border-radius:50%;background:#ae7650}.crumbs i:nth-child(1){left:28%;top:32%}.crumbs i:nth-child(2){right:25%;top:38%;background:#789458}.crumbs i:nth-child(3){left:36%;bottom:26%;background:#d69c4d}.controls{display:grid;gap:15px}label{font-weight:650;color:var(--muted);font-size:.86rem}select{width:100%;display:block;margin-top:5px;padding:11px;border:1px solid #b9bdad;border-radius:9px;background:white;color:var(--ink);font:inherit}.meter{display:flex;justify-content:space-between;gap:10px;color:var(--muted);font-size:.87rem}.meter strong{color:var(--ink)}.track{height:12px;background:#e4dfd0;border-radius:99px;overflow:hidden}.track span{display:block;height:100%;width:100%;background:linear-gradient(90deg,#76a36a,#4f855c);transition:width .2s}.buttons{display:grid;grid-template-columns:1fr 1fr;gap:9px}button{min-height:43px;border:1px solid #b5b7a8;border-radius:10px;background:#fff;color:var(--ink);font:650 .9rem system-ui;cursor:pointer}button:hover{border-color:var(--green);transform:translateY(-1px)}button:focus-visible,select:focus-visible{outline:3px solid #d68b40;outline-offset:2px}.primary{background:var(--green);border-color:var(--green);color:white}.stats{display:grid;grid-template-columns:1fr auto;gap:8px 14px;padding:15px;background:#f1f1e6;border-radius:12px;color:var(--muted);font-size:.89rem}.stats strong{color:var(--ink);font-variant-numeric:tabular-nums}.message{min-height:50px;margin:0;padding:11px 13px;border-left:3px solid var(--orange);background:#fbf1df;border-radius:0 9px 9px 0;color:#594d3a}.foot{color:var(--muted);font-size:.81rem;margin:18px 2px 0}@media(max-width:700px){main{margin-top:24px}.grid{grid-template-columns:1fr}.panel{padding:16px}.stage{min-height:250px}}
</style>
<main><header><div class="eyebrow">Tachyon · Farmer’s Delight 1.3.4</div><h1>Pie dan hidangan</h1><p>Pratinjau lokal untuk gigitan pie, porsi, piring, sinyal komparator, hasil medley sushi, dan cahaya salad.</p></header>
<div class="grid"><section class="panel"><div class="stage" id="stage"><div class="crumbs"><i></i><i></i><i></i></div><div class="plate"><img id="food" alt=""></div></div><p class="foot" id="visualNote"></p></section><section class="panel controls"><label>Hidangan<select id="dish"></select></label><div class="meter"><span id="portionLabel"></span><strong id="portionCount"></strong></div><div class="track"><span id="bar"></span></div><div class="stats"><span>Komparator</span><strong id="signal"></strong><span>Level cahaya</span><strong id="light"></strong><span>Hasil porsi berikut</span><strong id="result"></strong><span>Wadah</span><strong id="container"></strong></div><div class="buttons"><button class="primary" id="take"></button><button id="reset">Atur ulang</button></div><p class="message" id="message" aria-live="polite"></p></section></div><p class="foot">Simulasi antarmuka dari paket lokal. Pencahayaan, redstone, makanan, dan loot aktual tetap mengikuti game.</p></main>
<script>
const dishes=__DATA__;const $=id=>document.getElementById(id);let selected,remaining;
function label(id){return id? id.split(':').pop().replaceAll('_',' '):'tidak ada'}
function draw(message){
  const pie=selected.kind==='pie', total=selected.maximum, done=total-remaining;
  const tray=!pie&&!selected.block.endsWith('stuffed_pumpkin_block');
  $('stage').classList.toggle('glow',selected.emission>0&&remaining>0);
  $('food').src=pie&&done?selected.servingIcon:selected.icon;
  $('food').style.opacity=remaining?'1':'0';
  $('food').style.transform=`scale(${.7+.3*remaining/total})`;
  $('portionLabel').textContent=pie?'Gigitan tersisa':'Porsi tersisa';
  $('portionCount').textContent=`${remaining} / ${total}`;
  $('bar').style.width=`${remaining/total*100}%`;
  $('signal').textContent=String(remaining);
  $('light').textContent=String(selected.emission*remaining);
  $('result').textContent=remaining?label(selected.outputs[String(remaining)]):'—';
  $('container').textContent=selected.bowl?'mangkuk':'tanpa wadah';
  $('take').textContent=remaining?(pie?'Makan / potong':'Ambil porsi'):'Habis';
  $('take').disabled=!remaining;
  $('visualNote').textContent=pie?`Pisau menghasilkan ${label(selected.serving)}. Pie hilang setelah gigitan keempat.`
    :tray?'Setelah porsi terakhir, klik sekali lagi di game untuk membongkar wadah kosong.'
    :'Labu isi langsung hilang saat porsi terakhir diambil.';
  $('message').textContent=message;
}
function choose(){
  selected=dishes[Number($('dish').value)];
  remaining=selected.maximum;
  draw(selected.bowl?'Simulasikan pengambilan dengan mangkuk.':'Hidangan ini bisa diambil tanpa wadah.');
}
$('dish').innerHTML=dishes.map((d,i)=>`<option value="${i}">${d.label}</option>`).join('');
$('dish').onchange=choose;
$('take').onclick=()=>{
  if(!remaining)return;
  const result=label(selected.outputs[remaining--]);
  draw(`Diambil satu ${result}. ${remaining?'Tersisa '+remaining+' porsi.':'Semua porsi sudah diambil.'}`);
};
$('reset').onclick=()=>{remaining=selected.maximum;draw('Jumlah porsi dipulihkan.')};
choose();
</script></html>'''
    if page.count("__DATA__") != 1:
        parser.error("preview template needs one data slot")
    args.output.write_text(page.replace("__DATA__", payload), encoding="utf-8", newline="\n")
    print(f"Wrote {args.output} with {len(entries)} foods")


if __name__ == "__main__":
    main()