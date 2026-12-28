"""Create an offline top and side view of the actual rope shapes in a converted package."""

import argparse
import json
from pathlib import Path
from zipfile import ZipFile


def render(package: ZipFile) -> str:
    shapes = {}
    for name in ('rope', 'rope_fence', 'rope_fence_gate'):
        block = json.loads(package.read(f'data/farmersdelight/horizon/block/{name}.json'))
        shapes[name] = [block['shapes'], block['collision_shapes']]
    data = json.dumps(shapes, separators=(',', ':')).replace('<', r'\u003c')
    return PAGE.replace('@SHAPES@', data)


PAGE = '''<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Pagar tali | Farmer’s Delight 1.3.4</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f9f5e9;color:#223f31;font:16px/1.5 system-ui,sans-serif}
main{max-width:1024px;margin:auto;padding:clamp(16px,4vw,48px)}small,legend{color:#89422e;font-weight:750;letter-spacing:.11em;text-transform:uppercase;font-size:12px}
h1,h2{font:700 clamp(32px,4.5vw,50px)/1.15 Georgia,serif;margin:8px 0 22px}h2{font-size:23px;margin:0 0 6px}
article{border:1px solid #cecbb8;border-radius:20px;background:#fffef8;overflow:hidden;display:grid;grid-template-columns:1fr 296px}
section{background:#e1ead5;padding:24px 12px;display:flex;flex-direction:column;justify-content:center}
.views{display:grid;grid-template-columns:1fr 1fr}figure{margin:0;min-width:0;text-align:center}figcaption{font-weight:700;font-size:14px}
svg{display:block;width:100%;max-width:290px;margin:auto}svg text{fill:#46634f;font:600 5.2px system-ui}
label,button,select{font:600 15px/1.5 system-ui;color:inherit}button,select{background:#fffef8;border:1px solid #c4c4b2;border-radius:9px;cursor:pointer;padding:9px 10px}
button[aria-pressed=true]{background:#335b42;color:white;border-color:#335b42}button:hover,select:hover{border-color:#335b42}
:focus-visible{outline:3px solid #386aa1;outline-offset:2px}select{width:100%}input{width:19px;height:19px;accent-color:#345640;cursor:pointer;margin:0}
label{display:flex;align-items:center;gap:8px;min-height:38px}fieldset{border:0;min-width:0;margin:0 0 20px;padding:0}legend{padding:0;margin-bottom:7px}
.grid{display:grid;grid-template-columns:1fr 1fr;gap:7px}aside{padding:24px}.key{display:flex;justify-content:center;flex-wrap:wrap;gap:8px 18px;margin:20px auto 0;font-size:14px}
.key span:before{content:'';display:inline-block;width:14px;height:14px;margin-right:6px;vertical-align:-2px;background:#315f47;border-radius:3px}
.key span+span:before{background:#c57536}.reading{display:block;background:#f4eedc;border-radius:12px;padding:15px;min-height:135px;font-size:15px}
#detail{margin-top:12px;justify-content:center;font-size:14px;color:#19477d}#detail input{accent-color:#205893}
#note{margin:4px auto 0;max-width:43ch;text-align:center;font-size:14px;color:#26435c}
footer{margin-top:16px;font-size:14px;color:#486049;max-width:74ch}[hidden]{display:none!important}
@media(max-width:760px){article{grid-template-columns:1fr}section{padding:14px 4px}.key{margin-top:12px}aside{padding:18px}fieldset{margin-bottom:14px}.reading{min-height:0}figcaption{font-size:13px}svg text{font-size:6.6px}}
</style></head><body><main><small>Tachyon &nbsp; / &nbsp; Farmer’s Delight 1.3.4</small><h1>Pagar dan gerbang tali</h1>
<article><section aria-label="Bentuk blok"><div class="views">
<figure><svg id="plan" viewBox="0 0 100 123" role="img" aria-label="Jejak blok, utara di atas"></svg><figcaption>Dari atas</figcaption></figure>
<figure><svg id="side" viewBox="0 0 100 123" role="img" aria-label="Ketinggian blok dilihat dari selatan"></svg><figcaption>Dari selatan</figcaption></figure>
</div><div class="key"><span>Bisa dibidik</span><span>Menahan pemain</span></div>
<label id="detail"><input type="checkbox" id="highlight"><span id="layer"></span></label>
<p id="note" role="status" hidden></p></section>
<aside><fieldset><legend>Jenis blok</legend><select aria-label="Jenis blok" id="kind"><option value="rope">Tali</option><option value="rope_fence" selected>Pagar tali</option><option value="rope_fence_gate">Gerbang tali</option></select></fieldset>
<fieldset id="joins"><legend>Sambungan aktif</legend><div class="grid">
<button data-dir="north" aria-pressed="true">Utara</button><button data-dir="east" aria-pressed="true">Timur</button>
<button data-dir="south" aria-pressed="false">Selatan</button><button data-dir="west" aria-pressed="false">Barat</button></div></fieldset>
<fieldset id="gate" hidden><legend>Arah hadap</legend><select aria-label="Arah hadap" id="facing"><option value="north">Utara</option><option value="east">Timur</option><option value="south">Selatan</option><option value="west">Barat</option></select>
<label><input type="checkbox" id="opened">Gerbang terbuka</label></fieldset>
<div class="reading" role="status"><h2 id="height"></h2><span id="info"></span></div></aside></article>
<footer>Setiap petak kecil berukuran 1/16 blok. Pilih sambungan atau putar gerbang untuk melihat bentuk dari paket .hmod. Garis diagonal menandai bagian yang bisa dibidik sekaligus menahan pemain. Penanda biru mengikuti aturan blok di JAR.</footer></main>
<script>
const tables=@SHAPES@, el=id=>document.getElementById(id);
const buttons=[...document.querySelectorAll('[data-dir]')];
function project(id,parts,post){
  const top=id==='plan', base=top?91:107, rows=top?16:24;
  const mark=(x,y,text)=>`<text x="${x}" y="${y}" text-anchor="middle">${text}</text>`;
  let html=`<defs><pattern id="grid-${id}" width="4" height="4" x="18" y="${base}" patternUnits="userSpaceOnUse"><path d="M0 4V0H4" fill="none" stroke="#bcc9b1" stroke-width=".5"/></pattern>
    <pattern id="stripe-${id}" width="3" height="3" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><path d="M0 0V3" stroke="#f8c87e" stroke-width="2"/></pattern></defs>
    <rect x="18" y="${base-4*rows}" width="64" height="${4*rows}" fill="#f9f9ee"/>
    <rect x="18" y="${base-4*rows}" width="64" height="${4*rows}" fill="url(#grid-${id})" stroke="#8da388" stroke-width=".5"/>`;
  if(top)html+=mark(50,21,'Utara')+mark(50,101,'Selatan')+mark(9,61,'B')+mark(91,61,'T');
  else{
    for(const n of [0,8,16,24])html+=mark(10,base-n*4+2,n);
    html+='<path d="M18 43H82" stroke="#829b7c" stroke-dasharray="2 2" stroke-width=".6"/>';
  }
  const rect=([x,y,z,X,Y,Z],fill)=>`<rect x="${18+x*64}" y="${top?27+z*64:base-Y*64}" width="${(X-x)*64}" height="${(top?Z-z:Y-y)*64}" fill="${fill}"/>`;
  const [outline,collision]=parts;
  html+=collision.map(b=>rect(b,'#c57536')).join('')+outline.map(b=>rect(b,'#315f47')).join('');
  if(collision.length)html+=outline.map(b=>rect(b,`url(#stripe-${id})`)).join('');
  if(post)html+=rect(post,'#205893');
  el(id).innerHTML=html;
}
function draw(){
  const kind=el('kind').value, gate=kind==='rope_fence_gate';
  el('joins').hidden=gate; el('gate').hidden=!gate;
  const state={facing:el('facing').value,open:String(el('opened').checked)};
  for(const b of buttons)state[b.dataset.dir]=b.getAttribute('aria-pressed');
  const parts=tables[kind].map(t=>{
    const keys=t.properties??(t.property?[t.property]:[]);
    return t.values?.[keys.map(k=>state[k]).join(',')]??t.default;
  });
  // These two shapes come from the block classes, outside the package tables.
  const rope=kind==='rope', show=!gate&&el('highlight').checked;
  el('detail').hidden=gate;
  el('layer').textContent=rope?'Tandai penopang lentera':'Tandai bagian yang menghalangi cahaya';
  el('note').hidden=!show;
  el('note').textContent=rope?'Bidang biru di dasar tali menopang lentera gantung. Obor di atas tali akan jatuh.':'Hanya tiang biru yang menghalangi cahaya. Cabang pagar tetap bisa dibidik.';
  const post=show?[7/16,0,7/16,9/16,rope?1/16:1,9/16]:null;
  project('plan',parts,post);project('side',parts,post);
  const [outline,collision]=parts.map(boxes=>Math.max(0,...boxes.map(b=>b[4]*16)));
  el('height').textContent=collision?`Batas ${collision}/16 blok`:'Bisa dilewati';
  el('info').textContent=`Bidikan mencapai ${outline}/16 blok. `+(collision?'Pemain tidak bisa melompatinya dengan lompatan biasa.':gate?'Gerbang tetap bisa diklik untuk menutupnya.':'Pemain dan mob bisa melewati tali. Mob yang berenang juga bisa melewati tali di dalam air.');
}
for(const b of buttons)b.onclick=()=>{b.setAttribute('aria-pressed',b.getAttribute('aria-pressed')!=='true');draw()};
for(const input of document.querySelectorAll('input,select'))input.onchange=draw;
draw();
</script></body></html>'''


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('hmod', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as package:
        args.output.write_text(render(package), encoding='utf-8')
