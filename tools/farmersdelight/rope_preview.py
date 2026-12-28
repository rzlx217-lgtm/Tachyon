"""Generate an offline guide to rope interactions from the converted package."""

import argparse
from base64 import b64encode
import json
from pathlib import Path
from zipfile import ZipFile


def render(package: ZipFile) -> str:
    root = 'assets/farmersdelight/'

    def image(model, key):
        data = json.loads(package.read(root + 'models/' + model + '.json'))
        path = data['textures'][key].split(':')[-1]
        return 'data:image/png;base64,' + b64encode(package.read(root + 'textures/' + path + '.png')).decode('ascii')

    return PAGE.replace('@CORD@', image('block/rope_post', 'all')).replace('@ICON@', image('item/rope', 'layer0'))


PAGE = '''<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Tali dan lonceng | Farmer’s Delight 1.3.4</title>
<style>
*{box-sizing:border-box}body{margin:0;font:16px/1.45 system-ui,sans-serif;color:#233c31;background:#faf6eb}
main{max-width:980px;margin:auto;padding:clamp(16px,4vw,46px)}small,legend{font:bold 12px/1.5 system-ui;letter-spacing:.12em;text-transform:uppercase;color:#89422e}
h1{font:700 clamp(33px,5vw,54px)/1.12 Georgia,serif;margin:8px 0 24px}article{display:grid;grid-template-columns:4fr 5fr;border:1px solid #d0cfbb;background:#fffef8;border-radius:20px;overflow:hidden}
figure{margin:0;background:#dee7ce;display:flex;align-items:center;justify-content:center;flex-direction:column;padding:22px;position:relative}
#bell{width:96px;height:84px;z-index:1}#wave{opacity:0}figure.ring #wave{opacity:1}
#cord{position:relative;width:16px;height:264px;margin-top:-4px;background:url('@CORD@') center top/128px 128px;image-rendering:pixelated}
#gapMark{position:absolute;top:45%;left:0;right:0;height:10%;background:#dee7ce}#gapMark:after{content:'Celah';position:absolute;top:50%;left:28px;transform:translateY(-50%);font-size:14px;font-weight:600;color:#883c25}
#end{position:absolute;bottom:0;left:50%;width:38px;height:28px;transform:translateX(-50%);border:2px solid #2d5d44;border-radius:5px;background:#fff8cc55}
#end:before{content:'Klik';position:absolute;right:calc(100% + 12px);font-weight:700;color:#264a35}
#new{width:16px;height:28px;position:relative}#new.add{background:url('@CORD@') center bottom/128px 128px;image-rendering:pixelated;outline:2px dashed #2d5d44;outline-offset:3px}
#new.wet:before{content:'';position:absolute;inset:0 -14px;background:#408fcf77;border-top:3px solid #357aac}#new.solid{width:44px;background:#777c77;border:5px solid #929990}#new.lava{width:44px;background:#ed7b25;border-top:5px solid #f5a535}
figure.reel #end{background:#f9d6bbba;border-color:#934326}figcaption{font:700 20px/1.3 Georgia,serif;margin-top:15px}
section{padding:clamp(17px,3vw,32px)}fieldset{padding:0;border:0;margin:0 0 22px;min-width:0}legend{padding:0;margin-bottom:10px}nav{display:flex;gap:6px}
button,select{cursor:pointer;font:600 15px system-ui;color:inherit;border:1px solid #cccab8;border-radius:9px;background:#fbf8ed;padding:10px 5px}button{flex:1}
button[aria-pressed=true]{background:#345640;color:#fff;border-color:#345640}button:hover,select:hover{border-color:#345640}:focus-visible{outline:3px solid #41678c;outline-offset:2px}
label{display:flex;justify-content:space-between;align-items:center;gap:8px;min-height:36px}output{font-weight:bold;font-variant-numeric:tabular-nums}
input{accent-color:#345640;cursor:pointer}input[type=range]{margin:4px 0 9px;width:100%}input[type=checkbox]{width:20px;height:20px}
#options{margin:8px 0 20px;min-height:42px}select{padding:8px}#result{border-radius:12px;padding:16px;background:#edf2e3;min-height:133px}#result.blocked{color:#7b3724;background:#fae4d6}
strong{display:block;font:700 22px/1.3 Georgia,serif;margin-bottom:6px}#balance{display:flex;gap:10px;align-items:center;font-weight:600;margin-top:15px}img{width:36px;image-rendering:pixelated}
footer{margin-top:18px;font-size:14px;color:#526252}[hidden]{display:none!important}
@media(max-width:680px){article{grid-template-columns:1fr}figure{padding:14px}#bell{width:68px;height:60px}#cord{height:132px}figcaption{margin-top:10px}h1{margin-bottom:16px}button,select{font-size:14px}#result{min-height:0}label{flex-wrap:wrap}}
</style></head><body><main><small>Tachyon &nbsp; / &nbsp; Farmer’s Delight 1.3.4</small><h1>Tali dan lonceng</h1>
<article><figure id="diagram" aria-label="Skema tali yang digantung pada lonceng">
<svg viewBox="0 0 96 84" id="bell" aria-hidden="true" fill="none" stroke="#553a20" stroke-width="3" stroke-linejoin="round">
<path d="M12 3h72v10H12z" fill="#9e6640"/><path d="M42 13h12v9H42z" fill="#574634"/>
<path id="wave" d="M14 32Q4 42 14 52M7 26Q-6 42 7 58M82 32Q92 42 82 52M89 26Q102 42 89 58" stroke="#946722"/>
<path d="M42 68h12v13H42z" fill="#af7225"/><path d="M18 57h6V33h6v-7h7v-5h22v5h7v7h6v24h6v12H18z" fill="#ecaa35"/>
<path d="M32 50V34h7v-5h11M23 61h42" stroke="#ffdf78" stroke-width="6"/><path d="M24 53h48M18 57h60"/></svg>
<div id="cord"><div id="gapMark" hidden></div><div id="end"></div></div><div id="new"></div><figcaption id="caption"></figcaption></figure>
<section><fieldset><legend>Simulasi satu klik kanan</legend><nav aria-label="Tindakan"><button id="ring">Bunyikan</button><button id="reel">Gulung</button><button id="extend">Sambung</button></nav></fieldset>
<label for="distance">Jarak ke lonceng <output id="value" for="distance"></output></label><input id="distance" type="range" min="1" max="32" value="24">
<label>Celah di atas ruas yang diklik <input id="gap" type="checkbox"></label>
<div id="options"><label id="handRow">Tangan utama <select id="hand"><option value="empty">Kosong</option><option value="stick">Tongkat</option><option value="rope">Tali</option></select></label>
<label id="modeRow" hidden>Mode bermain <select id="mode"><option value="survival">Bertahan hidup</option><option value="creative">Kreatif</option><option value="adventure">Petualangan</option></select></label>
<label id="floorRow" hidden>Di bawah ujung <select id="floor"><option value="air">Udara</option><option value="water">Sumber air</option><option value="stone">Batu</option><option value="lava">Lava</option></select></label></div>
<div role="status"><div id="result"><strong id="title"></strong><span id="detail"></span></div><div id="balance"><img alt="" src="@ICON@"><span id="delta"></span></div></div>
</section></article><footer>Skema tanpa skala dengan tekstur paket lokal. Tanda klik menunjukkan ruas terbawah. Saat memegang tali, jongkok dan klik sisi blok untuk menyambung ke arah itu. Hanya arah bawah yang bisa melewati beberapa ruas.</footer></main>
<script>
const el=id=>document.getElementById(id), actions=['ring','reel','extend'];
let action='ring';
function draw(){
  const n=Number(el('distance').value), floor=el('floor').value, hand=el('hand').value, mode=el('mode').value;
  el('gap').disabled=n===1;
  const gap=n>1 && el('gap').checked;
  el('gapMark').hidden=!gap;
  el('value').textContent=n+' blok';el('caption').textContent=n+' blok ke lonceng';
  actions.forEach((a,i)=>{el(a).setAttribute('aria-pressed',a===action);el(['handRow','modeRow','floorRow'][i]).hidden=a!==action});
  let title,detail,delta=0,blocked=false,style='';
  const extend=action==='extend'||(action==='ring'&&hand==='rope');
  el('floorRow').hidden=!extend;
  if(extend){
    blocked=floor==='stone'||floor==='lava';
    style=blocked?(floor==='stone'?'solid':'lava'):floor==='water'?'add wet':'add';
    title=blocked?'Ujung terhalang':floor==='water'?'Ruas terisi air':'Bertambah satu ruas';
    detail=blocked?(floor==='stone'?'Tali tidak bisa menggantikan batu.':'Tali tidak bisa disambung ke dalam lava.'):
      floor==='water'?'Sumber air tetap berada di dalam ruas baru.':'Klik biasa menambah satu ruas di ujung bawah deretan yang tersambung.';
    if(action==='ring')detail='Memegang tali melewati interaksi lonceng. '+detail;
    if(!blocked)delta=-1;
  }else if(action==='reel'){
    blocked=mode==='adventure';title=blocked?'Tidak bisa menggulung':'Ujung naik satu ruas';
    detail=blocked?'Mode petualangan tidak mengizinkan penggulungan.':'Jongkok dengan kedua tangan kosong untuk mengambil ruas terbawah. '+(mode==='creative'?'Mode kreatif tidak memberi item.':'Satu tali masuk ke inventaris.');
    if(mode==='survival')delta=1;
  }else{
    blocked=gap||n>24;title=gap?'Tali terputus':n>24?'Di luar jangkauan':'Lonceng berbunyi';
    detail=gap?'Pencarian berhenti di celah pertama. Tali dari mod lain juga memutus sambungan.':n>24?'Pilih ruas yang lebih tinggi. Jarak maksimal ke lonceng adalah 24 blok.':'Ada jalur tali yang utuh ke lonceng. Tangan kosong atau tongkat bisa membunyikannya.';
  }
  el('diagram').className=blocked||extend?'':action;el('new').className=style;
  el('title').textContent=title;el('detail').textContent=detail;el('result').classList.toggle('blocked',blocked);
  el('delta').textContent=delta===0?'Jumlah tali tetap':delta>0?'+1 tali di inventaris':'−1 tali di inventaris';
}
actions.forEach(a=>el(a).onclick=()=>{action=a;draw()});
for(const input of document.querySelectorAll('input,select'))input.oninput=draw;
draw();
</script></body></html>'''


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('hmod', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    with ZipFile(args.hmod) as package:
        args.output.write_text(render(package), encoding='utf-8')
