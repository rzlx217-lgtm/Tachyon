"""Generate an offline mushroom colony guide from the local converted package."""

import argparse
from base64 import b64encode
import json
from pathlib import Path
from zipfile import ZipFile


def render(package: ZipFile) -> str:
    root = 'assets/farmersdelight/'

    def image(path):
        data = package.read(root + 'textures/' + path + '.png')
        return 'data:image/png;base64,' + b64encode(data).decode('ascii')

    def stages(color):
        path = root + 'blockstates/' + color + '_mushroom_colony.json'
        states = json.loads(package.read(path))['variants']
        for i in range(4):
            name = states[f'age={i}']['model'].removeprefix('farmersdelight:')
            model = json.loads(package.read(root + 'models/' + name + '.json'))
            yield image(model['textures']['cross'].removeprefix('farmersdelight:'))

    images = {color: list(stages(color)) for color in ('red', 'brown')}
    return PAGE.replace('@STAGES@', json.dumps(images)).replace('@SOIL@', image('block/rich_soil'))


PAGE = '''<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Koloni jamur | Farmer’s Delight 1.3.4</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#fbf5e6;color:#352d26;font:16px/1.52 system-ui,sans-serif}
main{max-width:960px;margin:auto;padding:clamp(16px,4vw,48px)}h1{font:700 clamp(36px,5vw,52px)/1.2 Georgia,serif;margin:6px 0 26px}
small,.label,figcaption{font:bold 12px/1.6 system-ui;letter-spacing:.12em;text-transform:uppercase;color:#77492c}
article{display:grid;grid-template-columns:4fr 5fr;border:1px solid #ded3bf;border-radius:18px;background:#fffdf8;overflow:hidden}
figure{margin:0;display:flex;flex-direction:column;justify-content:end;align-items:center;position:relative;background:linear-gradient(#b6cead,#fff1bf);isolation:isolate}
img,#base{image-rendering:pixelated}#colony{width:min(88%,264px);aspect-ratio:1}#base{width:100%;height:92px;background:url('@SOIL@') center top / 96px 96px}
#base[data-soil=mycelium]{background:#826355;border-top:18px solid #a299a7}#base[data-soil=stone]{background:#888580;border-top:10px solid #a8a59e}
#shade{position:absolute;inset:0;background:#171525;pointer-events:none}figcaption{position:absolute;top:20px;left:20px;padding:6px 14px;border-radius:30px;background:#fffdf6;color:#524235}
section{padding:clamp(16px,3vw,30px)}.row,nav{display:flex;align-items:center;gap:8px}nav{margin:14px 0 18px}
button,select{border:1px solid #d6c7ae;background:#faf5e8;font:inherit;color:inherit;border-radius:9px;padding:9px;min-width:0;cursor:pointer;flex:1}
button{font-weight:600}button:enabled:hover{border-color:#955233}button[aria-pressed=true]{border-color:#914028;box-shadow:inset 0 0 0 1px #914028;color:#82381f;background:#ffe7cf}
button img{display:block;max-width:54px;width:100%;margin:0 auto 3px}button:disabled{opacity:.5;cursor:default}button:focus-visible,select:focus-visible,input:focus-visible{outline:3px solid #317669;outline-offset:1px}
label{display:flex;align-items:center;justify-content:space-between;gap:16px;margin-top:12px}input{width:100%;margin:10px 0 20px;accent-color:#9b412a}output{font-weight:bold;font-variant-numeric:tabular-nums}
#result{background:#eef1de;border-radius:10px;padding:12px 16px;margin:14px 0 0;min-height:96px}p{margin:3px 0 0}footer{font-size:14px;color:#68584b;margin:18px 0}
@media(max-width:700px){article{grid-template-columns:1fr}#colony{width:150px}#base{height:36px}figure{padding-top:27px}figcaption{left:10px;top:10px;font-size:10px}h1{margin-bottom:18px}button{padding:7px 4px;font-size:15px}}
</style></head><body><main>
<small>Tachyon &nbsp; / &nbsp; Farmer’s Delight 1.3.4</small><h1>Koloni jamur</h1>
<article><figure><img id="colony" alt=""><div id="base"></div><div id="shade"></div><figcaption id="stage"></figcaption></figure>
<section><div class="row" role="group" aria-label="Warna jamur"><button id="red">Merah</button><button id="brown">Cokelat</button></div>
<nav aria-label="Umur koloni"></nav>
<label>Landasan <select id="soil"><option value="rich">Rich soil</option><option value="mycelium">Miselium</option><option value="stone">Batu</option></select></label>
<label for="light">Cahaya <output for="light" id="value"></output></label><input type="range" id="light" min="0" max="15" value="12">
<div class="row"><button id="shear">Gunting</button><button id="cut">Pisau</button><button id="meal">Tepung tulang</button></div>
<div id="result" role="status"><strong id="action"></strong><p id="note"></p></div></section></article>
<footer>Pilih gambar untuk mengatur umur. Item koloni terpasang pada umur 3. Jamur kecil di rich soil berubah menjadi koloni umur 0 saat tanah menerima tick acak. Setiap panen memakai satu poin ketahanan alat dalam mode bertahan hidup.</footer>
</main><script>
const images = @STAGES@, el = id => document.getElementById(id);
let age=3, color='red';
const ages = [0,1,2,3].map(i => {
  const b=document.createElement('button');
  b.innerHTML='<img alt="">'+i;
  b.setAttribute('aria-label','Umur '+i);
  b.onclick=()=>{age=i;draw()};
  document.querySelector('nav').append(b);
  return b;
});
function draw(message='') {
  const light=Number(el('light').value), soil=el('soil').value, valid=soil!=='stone'||light<13;
  for (const c of Object.keys(images)) el(c).setAttribute('aria-pressed',c===color);
  ages.forEach((b,i)=>{b.setAttribute('aria-pressed',i===age);b.firstChild.src=images[color][i]});
  el('stage').textContent=valid?'Umur '+age+' / 3':'Terlalu terang';
  el('colony').src=images[color][age];
  el('colony').style.visibility=valid?'visible':'hidden';
  el('base').dataset.soil=soil;
  el('shade').style.opacity=(15-light)/23;
  el('value').textContent=light+' / 15';
  el('shear').disabled=el('cut').disabled=!valid||age===0;
  el('meal').disabled=!valid||age===3;
  el('action').textContent=!valid?'Koloni tidak dapat bertahan':message||(age===3?'Siap dipanen':age===0?'Belum bisa dipanen':'Panen sebagian atau seluruhnya');
  el('note').textContent=!valid?'Pada batu, turunkan cahaya ke 12 atau kurang.':age===3?'Gunting mengambil satu jamur. Pisau mengambil ketiganya.':soil==='rich'?'Setiap tick acak koloni punya peluang 25% untuk menambah satu tingkat umur.':'Koloni bertahan di sini. Gunakan tepung tulang untuk menambah satu atau dua tingkat umur.';
}
for(const c of Object.keys(images)) el(c).onclick=()=>{color=c;draw()};
for(const id of ['soil','light']) el(id).oninput=()=>draw();
el('shear').onclick=()=>{age--;draw('Gunting menghasilkan 1 jamur')};
el('cut').onclick=()=>{const count=age;age=0;draw('Pisau menghasilkan '+count+' jamur')};
el('meal').onclick=()=>{const inc=Math.min(3-age,1+Math.floor(Math.random()*2));age+=inc;draw('Umur bertambah '+inc+' tingkat')};
draw();
</script></body></html>'''


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('hmod', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as package:
        args.output.write_text(render(package), encoding='utf-8')
