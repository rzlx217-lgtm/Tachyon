"""Render the eight organic compost stages and their comparator signal offline."""

import argparse
from base64 import b64encode
import json
from pathlib import Path
from zipfile import ZipFile


def render(package: ZipFile) -> str:
    root = 'assets/farmersdelight/'
    variants = json.loads(package.read(root + 'blockstates/organic_compost.json'))['variants']
    models = [variants[f'composting={i}'][0]['model'] for i in range(8)]
    models.append('farmersdelight:block/rich_soil')
    textures = {}
    for key in dict.fromkeys(models):
        model = json.loads(package.read(root + 'models/' + key.split(':')[1] + '.json'))
        name = model['textures']['all'].split(':')[1]
        pixels = package.read(root + 'textures/' + name + '.png')
        textures[key] = 'data:image/png;base64,' + b64encode(pixels).decode('ascii')
    return PAGE.replace('@TEXTURES@', json.dumps(textures)).replace('@MODELS@', json.dumps(models))


PAGE = '''<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kompos organik | Farmer’s Delight 1.3.4</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#faf4e5;color:#382e25;font:16px/1.5 system-ui,sans-serif}
main{max-width:960px;margin:auto;padding:clamp(16px,4vw,48px)}h1{font:700 clamp(34px,5vw,52px)/1.15 Georgia,serif;margin:6px 0 24px}
small,h2{font:bold 12px/1.55 system-ui;letter-spacing:.11em;text-transform:uppercase;color:#754224}
article{display:grid;grid-template-columns:4fr 5fr;overflow:hidden;border:1px solid #ddceb3;border-radius:18px;background:#fffdf8}
figure{margin:0;background:#e1e7cd;display:grid;place-items:center;padding:24px;gap:14px;align-content:center}
img{image-rendering:pixelated;width:min(70%,205px);box-shadow:0 7px 0 #573c28}figcaption{font-size:20px;font-weight:700}
section{padding:clamp(18px,3vw,32px)}h2{margin:0 0 12px}p{margin:0 0 12px}label,.pair{display:flex;gap:8px;align-items:center;justify-content:space-between}
output,b{font-variant-numeric:tabular-nums;font-weight:700}input{accent-color:#7d4426;cursor:pointer}input[type=range]{width:100%;margin:8px 0 14px}input[type=checkbox]{height:20px;width:20px}
#chance{background:#edf0dd;padding:12px 15px;border-radius:10px;margin-top:16px}#chance strong{font:700 30px/1.2 Georgia,serif;color:#334e2e}
#meter{width:100%;display:flex;gap:5px;margin:8px 0 22px}i{background:#ece1cd;flex:1;height:14px;border-radius:3px}i.on{background:#b63a25}
nav{display:grid;grid-template-columns:repeat(9,1fr);gap:6px;margin:18px 0 14px}button{min-width:0;border:1px solid #d4c6aa;background:#fffdf9;border-radius:8px;padding:8px;font:600 15px system-ui;color:inherit;cursor:pointer}
button img{display:block;width:100%;box-shadow:none;margin-bottom:5px}button[aria-pressed=true]{border-color:#894320;box-shadow:inset 0 0 0 1px #894320;background:#ffe5c5}button:hover{border-color:#894320}
:focus-visible{outline:3px solid #357667;outline-offset:2px}footer{font-size:14px;color:#625346}
@media(max-width:660px){article{grid-template-columns:1fr}figure{padding:15px}figure img{width:105px}nav{gap:3px}button{padding:4px 2px;font-size:13px}h1{margin-bottom:15px}}
</style></head><body><main>
<small>Tachyon &nbsp; / &nbsp; Farmer’s Delight 1.3.4</small><h1>Kompos organik</h1>
<article><figure><img id="sample" alt=""><figcaption id="stage"></figcaption></figure>
<section><div class="pair"><h2 style="margin:0">Sinyal komparator</h2><b id="signal"></b></div><div id="meter" aria-hidden="true"></div>
<label for="count">Blok pengaktif <output for="count" id="n"></output></label><input type="range" min="1" max="27" value="1" id="count">
<label for="sky">Cahaya langit tertinggi <output for="sky" id="l"></output></label><input type="range" min="0" max="15" value="15" id="sky">
<label>Air di sekitar kompos <input type="checkbox" id="water"></label>
<div id="chance" class="pair" role="status"><span id="label"></span><strong id="percent"></strong></div></section></article>
<nav aria-label="Tahap pengomposan"></nav>
<footer><p>Pilih tahap 0–7 untuk membaca kekuatan sinyal. Setelah tahap 7, kompos berubah menjadi rich soil dan sinyal padam.</p>
<p>Kompos memeriksa 27 blok di sekelilingnya, termasuk dirinya sendiri. Setiap blok pengaktif seperti miselium atau jamur menambah 2 poin persentase. Cahaya langit menyumbang 5 poin, atau 10 jika melebihi 12. Air menambah 10 poin.</p></footer>
</main><script>
const textures=@TEXTURES@, models=@MODELS@, el=id=>document.getElementById(id);
let stage=0;
const bars=Array.from({length:8},()=>el('meter').appendChild(document.createElement('i')));
const tabs=models.map((model,i)=>{
  const b=document.createElement('button');
  b.innerHTML='<img alt="">'+(i===8?'Jadi':i);b.firstChild.src=textures[model];
  b.setAttribute('aria-label',i===8?'Rich soil':'Tahap '+i);
  b.onclick=()=>{stage=i;draw()};document.querySelector('nav').append(b);return b;
});
function draw(){
  const done=stage===8, count=Number(el('count').value), sky=Number(el('sky').value);
  tabs.forEach((b,i)=>b.setAttribute('aria-pressed',i===stage));
  el('sample').src=textures[models[stage]];el('stage').textContent=done?'Rich soil':'Tahap '+stage+' / 7';
  bars.forEach((bar,i)=>bar.classList.toggle('on',i<8-stage));el('signal').textContent=8-stage;
  el('n').textContent=count;el('l').textContent=sky;
  for(const input of document.querySelectorAll('input')) input.disabled=done;
  el('label').textContent=done?'Pengomposan selesai':'Peluang per tick acak';
  el('percent').textContent=done?'':(2*count+(sky>12?10:5)+(el('water').checked?10:0))+'%';
}
for(const input of document.querySelectorAll('input')) input.oninput=draw;
draw();
</script></body></html>'''


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('hmod', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as package:
        args.output.write_text(render(package), encoding='utf-8')
