from pathlib import Path
from PIL import Image
from io import BytesIO
from base64 import b64encode
from zipfile import ZipFile
import json
import argparse

parser = argparse.ArgumentParser(description="Generate the offline stove preview from a local Farmer's Delight pack.")
parser.add_argument("hmod", type=Path)
parser.add_argument("output", type=Path)
args = parser.parse_args()
pack = args.hmod
with ZipFile(pack) as z:
    def sprite(name):
        im=Image.open(BytesIO(z.read('assets/farmersdelight/textures/'+name+'.png')))
        out=BytesIO();im.crop((0,0,16,16)).save(out,format='PNG')
        return 'data:image/png;base64,'+b64encode(out.getvalue()).decode()
    food=[]
    for name,title,done in [('beef_patty','Daging cincang','Patty sapi'),('cooked_bacon','Bakon','Bakon matang'),('cooked_cod_slice','Irisan kod','Kod matang'),('cooked_salmon_slice','Irisan salmon','Salmon matang'),('cooked_chicken_cuts','Potongan ayam','Ayam matang'),('cooked_mutton_chops','Potongan domba','Domba matang')]:
        r=json.loads(z.read('data/farmersdelight/recipe/'+name+'_from_campfire_cooking.json'))
        assert r['cookingtime']==600 and r['result']['id']=='farmersdelight:'+name
        food.append([title,done,sprite('item/'+r['ingredient'].split(':')[1]),sprite('item/'+name)])
    tops=[sprite('block/stove_top'+s) for s in ['','_on']]
page='''<!doctype html><html lang="id"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Enam slot kompor · Tachyon</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f5f0df;color:#1c322c;font:16px/1.55 system-ui,sans-serif}main{width:min(1060px,92%);margin:6vh auto 8vh}header{border-bottom:2px solid;margin-bottom:26px;padding-bottom:14px}small{font:700 .82rem/1.4 monospace;letter-spacing:.1em;color:#973917;text-transform:uppercase}h1,h2{font:600 clamp(2.5rem,6vw,4.7rem)/1.1 Georgia,serif;letter-spacing:-.04em;margin:10px 0}h2{font-size:1.6rem}p{max-width:72ch;margin:.6em 0}article{display:grid;grid-template-columns:1fr 1.16fr;gap:clamp(20px,4vw,54px)}button,select{background:#fffdf5;color:inherit;font:600 .94rem/1.35 system-ui,sans-serif;border:1px solid #939887;border-radius:9px;padding:.7em .95em;cursor:pointer}button:hover,select:hover{border-color:#142a20;background:#eee4cc}button:focus-visible,select:focus-visible{outline:3px solid #ae4a17;outline-offset:3px}.primary{background:#205643;color:white}.primary:hover{background:#163d30}button:disabled{opacity:.52;cursor:default}.row{display:flex;flex-wrap:wrap;gap:.52rem;margin:.8rem 0}#grate{display:grid;grid-template-columns:repeat(3,1fr);gap:6%;aspect-ratio:1;border-radius:12px;image-rendering:pixelated;background-size:100% 100%;padding:19% 5%;align-items:center}#grate div{background:#19201dd9;color:#fffbdc;line-height:1.35;font-size:.84rem;display:grid;text-align:center;place-items:center;padding:7px 4px;border-radius:9px;font-variant-numeric:tabular-nums}img{image-rendering:pixelated;width:1.8rem;vertical-align:middle}#grate img{width:65%;max-width:72px}progress{width:84%;accent-color:#f9ad4c;height:11px}#grate[aria-disabled=true]{background:#544f46!important}#grate[aria-disabled=true] div{opacity:.42}section{min-width:0}output{display:block;font-variant-numeric:tabular-nums}#status{background:#1c322c;color:white;min-height:5.1em;padding:1rem;border-radius:10px}#tray{padding:0;list-style:none;margin-top:.5em}#tray li{padding:.45rem 0;border-top:1px solid #cebf9e}#tray img{margin-right:.7rem}footer{border-top:1px solid #939887;margin-top:24px;padding-top:15px;font-size:.93rem}#time{font:600 1rem monospace;margin:1em 0} @media(max-width:730px){article{grid-template-columns:1fr}main{margin-top:24px}#grate{max-width:380px;margin:auto}h2{margin-top:0}}
</style><main><header><small>Tachyon · Farmer’s Delight 1.3.4 · Simulasi</small><h1>Enam slot kompor</h1><p>Coba masukkan bahan, majukan waktu, lalu tambahkan bahan lain. Saat satu bahan matang, slotnya kosong dan bahan lain tetap di tempat.</p></header>
<article><section><div id="grate" aria-label="Kisi kompor dari atas"></div><output id="time"></output><output aria-live="polite" id="status"></output></section>
<section><h2>Bahan panggang</h2><div class="row"><select id="choice" aria-label="Pilih bahan"></select><button id="add" class="primary">Masukkan satu</button></div><div class="row"><button id="power"></button><button id="cover"></button></div><p>Gunakan sekop atau ember air untuk memadamkan api. Pemantik atau bola api bisa menyalakannya kembali.</p>
<div class="row"><button id="one">+1 detik</button><button id="ten">+10 detik</button><button id="finish" class="primary">Sampai matang</button><button id="reset">Ulangi</button></div>
<h2>Keluar dari kompor</h2><ul id="tray"></ul></section></article>
<footer>Simulasi lokal memakai enam contoh resep dari paket 26 Desember 2026. Setiap bahan perlu 600 tick panas (30 detik). Saat padam, progres berkurang dua tick per tick hingga nol. Penutup yang menyentuh area tengah mengeluarkan semua bahan mentah. Halaman ini tidak terhubung ke dunia game.</footer></main>
<script>
const food=FOOD, topImages=TOPS, el=id=>document.getElementById(id);
let slots,lit,covered,ticks,results;
function draw(message){
  el('grate').style.backgroundImage=`url(${topImages[+lit]})`;
  el('grate').setAttribute('aria-disabled',String(covered));
  el('grate').innerHTML=slots.map((unit,i)=>unit?`<div><img alt="${food[unit.id][0]}" src="${food[unit.id][2]}"><progress max="600" value="${unit.t}"></progress>${unit.t}/600</div>`:`<div>${i+1}<br>Kosong</div>`).join('');
  el('time').textContent=`${ticks/20} detik · ${lit?'Menyala':'Padam'} · ${covered?'Tertutup':'Terbuka'}`;
  el('status').textContent=message;el('power').textContent=lit?'Padamkan':'Nyalakan';el('cover').textContent=covered?'Angkat penutup':'Tutup kompor';
  el('add').disabled=covered||!slots.includes(null);el('finish').disabled=!lit||!slots.some(Boolean);
  el('tray').innerHTML=results.map(([id,done])=>`<li><img alt="" src="${food[id][2+done]}">${food[id][done]} · ${done?'matang':'mentah'}</li>`).reverse().join('')||'<li>Belum ada bahan yang keluar.</li>';
}
function reset(){slots=Array(6).fill(null);lit=true;covered=false;ticks=0;results=[];draw('Kompor yang baru diletakkan sudah menyala. Pilih bahan pertama.')}
function advance(n){ticks+=n;let done=0;slots.forEach((u,i)=>{if(!u)return;u.t=Math.max(0,u.t+(lit?n:-2*n));if(u.t>=600){results.push([u.id,1]);slots[i]=null;done++}});draw(done?`${done} bahan matang. Isi kembali slot yang kosong.`:lit?'Waktu berjalan. Setiap slot memasak sendiri.':'Api padam. Progres turun dua kali lebih cepat.')}
el('choice').innerHTML=food.map(([name],i)=>`<option value="${i}">${name}</option>`).join('');
el('add').onclick=()=>{const i=slots.indexOf(null);if(covered||i<0)return;const id=+el('choice').value;slots[i]={id,t:0};draw(`${food[id][0]} masuk ke slot ${i+1}.`)};
el('power').onclick=()=>{lit=!lit;draw(lit?'Api menyala kembali.':'Api padam. Semua bahan tetap di tempat.')};
el('cover').onclick=()=>{covered=!covered;const raw=slots.filter(Boolean);if(covered){raw.forEach(u=>results.push([u.id,0]));slots.fill(null)}draw(covered?`Penutup menyentuh kisi. ${raw.length} bahan mentah keluar.`:'Kisi terbuka. Bahan baru bisa dimasukkan.')};
el('one').onclick=()=>advance(20);el('ten').onclick=()=>advance(200);el('finish').onclick=()=>advance(600-Math.max(...slots.filter(Boolean).map(u=>u.t)));el('reset').onclick=reset;reset();
</script></html>'''.replace('FOOD',json.dumps(food)).replace('TOPS',json.dumps(tops))
(args.output).write_text(page,encoding='utf8')
print(len(page),len(food))
