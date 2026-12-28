"""Build a self-contained hanging tomato guide from a Farmer's Delight package."""

import argparse
from base64 import b64encode
import json
from pathlib import Path
from zipfile import ZipFile


def render(package: ZipFile) -> str:
    root = 'assets/farmersdelight/'

    def texture(name):
        data = package.read(root + 'textures/' + name.split(':')[-1] + '.png')
        return 'data:image/png;base64,' + b64encode(data).decode('ascii')

    def textures(block, variant):
        states = json.loads(package.read(root + 'blockstates/' + block + '.json'))['variants']
        name = states[variant]['model'].split(':')[-1]
        return json.loads(package.read(root + 'models/' + name + '.json'))['textures']

    stages = [textures('tomatoes_on_rope', f'age={age}') for age in range(4)]
    images = dict(crops=[texture(stage['crop']) for stage in stages], rope=texture('block/rope'),
                  coil=texture(stages[0]['rope_side']), ground=texture('block/rich_soil_farmland_moist_side'),
                  stem=texture(textures('tomatoes', 'age=3,ropelogged=false')['cross']))
    return PAGE.replace('@IMAGES@', json.dumps(images))


PAGE = '''<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Sulur tomat | Farmer’s Delight 1.3.4</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f7f3e7;color:#273b30;font:16px/1.45 system-ui,sans-serif}
main{max-width:950px;margin:auto;padding:clamp(16px,4vw,48px)}h1{font:700 clamp(36px,5vw,54px)/1.12 Georgia,serif;margin:6px 0 24px}
small,h2{font:bold 12px/1.4 system-ui;letter-spacing:.11em;text-transform:uppercase;color:#8b402d}h2{margin:0 0 12px}
article{display:grid;grid-template-columns:4fr 5fr;overflow:hidden;border:1px solid #d6d4bd;border-radius:20px;background:#fffef8}
figure{margin:0;display:flex;flex-direction:column;align-items:center;justify-content:center;background:#dee7ce;padding:24px 0;--tile:132px}
img{image-rendering:pixelated}.tile{position:relative;width:var(--tile);height:var(--tile)}.tile img{display:block;position:absolute;width:100%;height:100%}
#rope{width:19%;left:40.5%;object-fit:cover}#soil{height:calc(var(--tile)*.38);overflow:hidden}#soil img{height:var(--tile)}
figcaption{margin:17px 0 0;font:700 20px Georgia,serif}section{padding:clamp(16px,3vw,32px)}
nav{display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin-bottom:20px}
button{border:1px solid #cccab8;border-radius:9px;background:#fbf8ed;color:inherit;cursor:pointer;font:600 15px system-ui;padding:9px 6px}
nav img{display:block;width:44px;margin:0 auto 5px}button[aria-pressed=true]{background:#f8e1cd;border-color:#a3412b;box-shadow:inset 0 0 0 1px #a3412b}
button:hover{border-color:#a3412b}:focus-visible{outline:3px solid #385c88;outline-offset:2px}label{display:flex;align-items:center;justify-content:space-between;gap:8px}
input{accent-color:#386145;cursor:pointer}input[type=range]{width:100%;margin:10px 0 12px}input[type=checkbox]{width:20px;height:20px}
output{font-weight:bold}#result{border-radius:10px;background:#edf2e3;padding:13px 15px;margin:19px 0 12px;min-height:96px}
#result.lost{background:#f8e5d8;color:#763621}strong{display:block;font:700 20px/1.4 Georgia,serif;margin-bottom:3px}
#cut{width:100%;background:#345640;color:white;border-color:#345640;padding:12px}#cut:hover{background:#244532}footer{font-size:14px;color:#4f5b4e;margin-top:17px}
@media(max-width:650px){article{grid-template-columns:1fr}figure{--tile:84px;padding:16px}h1{margin-bottom:16px}nav img{width:35px}nav{gap:5px}figcaption{margin-top:12px}}
</style></head><body><main><small>Tachyon &nbsp; / &nbsp; Farmer’s Delight 1.3.4</small><h1>Sulur tomat</h1>
<article><figure><div class="tile"><img alt="" id="rope"><img alt="" id="crop"></div>
<div class="tile"><img alt="" id="stem"></div><div class="tile" id="soil"><img alt="" id="ground"></div>
<figcaption id="caption"></figcaption></figure><section><h2>Umur sulur gantung</h2><nav aria-label="Umur sulur"></nav>
<label for="light">Tingkat cahaya <output for="light" id="level"></output></label><input type="range" id="light" min="0" max="15" value="12">
<label>Tanaman penyangga di bawah <input type="checkbox" id="support" checked></label>
<div role="status" id="result"><strong id="status"></strong><span id="detail"></span></div>
<button id="cut"></button></section></article>
<footer>Simulasi setelah perubahan blok tetangga, dengan tekstur dari paket lokal. Saat sulur patah, pengaturan bawaan mengembalikan tali Farmer’s Delight, termasuk jika tanaman memanjat tali Quark atau Supplementaries.</footer></main>
<script>
const images=@IMAGES@, el=id=>document.getElementById(id);
let age=3, cut=false;
el('ground').src=images.ground;el('stem').src=images.stem;
const tabs=images.crops.map((src,i)=>{
  const b=document.createElement('button'), img=new Image();img.src=src;img.alt='';b.append(img,String(i));
  b.setAttribute('aria-label','Umur '+i);b.onclick=()=>{age=i;cut=false;draw()};document.querySelector('nav').append(b);return b;
});
function draw(){
  const light=+el('light').value, supported=el('support').checked, lost=cut||!supported||light<8;
  tabs.forEach((b,i)=>b.setAttribute('aria-pressed',age===i));el('level').textContent=light;
  el('crop').src=images.crops[age];el('crop').style.visibility=lost?'hidden':'visible';
  el('rope').src=lost?images.rope:images.coil;el('stem').style.visibility=supported?'visible':'hidden';
  el('result').classList.toggle('lost',lost);el('caption').textContent=lost?'Tali tersisa':'Sulur umur '+age+' / 3';
  el('status').textContent=lost?'Sulur terlepas':age===3?'Siap dipanen':light===8?'Pertumbuhan tertunda':'Sulur bisa tumbuh';
  el('detail').textContent=cut?'Tali kembali dan tersambung ke penyangga samping yang sesuai.':
    !supported?'Tanpa tanaman di bawahnya, sulur terlepas pada tick berikutnya.':
    light<8?'Sulur terlepas pada tick berikutnya karena cahaya kurang dari 8.':
    age===3?'Klik kanan untuk memanen satu atau dua tomat. Umur sulur kembali ke 0.':
    light===8?'Cahaya 8 cukup untuk bertahan. Pertumbuhan alami memerlukan sedikitnya 9.':
    'Setiap tick acak memberi peluang 1 dari 6 untuk naik satu tingkat.';
  el('cut').textContent=lost?'Pulihkan tanaman':'Patahkan sulur';
}
el('cut').onclick=()=>{if(el('result').classList.contains('lost')){cut=false;el('light').value=12;el('support').checked=true}else cut=true;draw()};
for(const input of document.querySelectorAll('input')) input.oninput=()=>{cut=false;draw()};draw();
</script></body></html>'''


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('hmod', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as package:
        args.output.write_text(render(package), encoding='utf-8')
