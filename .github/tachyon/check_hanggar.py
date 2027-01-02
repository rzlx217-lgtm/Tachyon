"""Drive the packaged offline planner in a fresh Chromium profile, with no game data."""
import argparse
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

# Work on a throwaway copy. Exercise the controls and saved designs, leaving the
# page that ships with players and its security policy alone.
TEST = r"""
<script>
(()=>{
    function check(ok,label){if(!ok)throw Error(label)}
    const byId=id=>document.getElementById(id);
    const click=id=>byId(id).click();
    const text=id=>byId(id).textContent;
    try{
        check(text('verdict')==='Rancangan layak'&&text('metrics').includes('23.773'),'empty Cakra');
        const testJet=[{s:'X',x:0,y:1,z:0},{s:'E',x:2,y:1,z:0}];
        check(shape(testJet).units===4&&shape(testJet).mass===560,'mixed heavy engine deck');
        check(['crew_seat','engine_bell','heavy_thruster','fuel_manifold','reaction_control_unit','landing_leg',
               'thermal_radiator','navigation_beacon'].every(id=>code(id)&&data.models[id].length>4),'new 3D parts');
        const column=Array.from({length:11},()=>Array.from({length:15},()=>Array(15).fill('.')));
        const set=(x,y,z,s)=>column[y-1][z+7][x+7]=s;
        const truss=duct=>{
            for(const x of [-1,1]){set(x,1,0,'E');set(x,2,0,'C');set(x,3,0,duct)}
            set(0,3,0,'T');for(let y=4;y<11;y++)set(0,y,0,'P');set(0,11,0,'K');
            readDesign({version:1,name:'Truss',parts:symbols,layers:column.map(l=>l.map(r=>r.join('')))});
            return text('detail');
        };
        check(truss('P').includes('Saluran terputus'),'a panel must not carry fuel');
        check(!truss('M').includes('Saluran'),'a manifold must carry fuel');
        check(text('verdict')==='Rancangan layak','manifold truss '+text('detail'));
        for(const [x,y,s] of [[-2,3,'V'],[2,3,'V'],[-2,4,'J'],[2,4,'J'],[-1,4,'F'],[1,4,'F']])set(x,y,0,s);
        truss('M');
        check(text('segments').includes('dorong orbit +20%')&&text('segments').includes('roll orbit +40%'),
              'support hardware '+text('segments'));
        click('tandem');
        click('stage');
        const part=byId('flightPart');
        check(!byId('stagePanel').hidden&&part.options.length===5,'assembled and separated views');
        for(const [i,count,mass] of [[1,347,'7.787'],[2,541,'10.666'],[3,145,'2.660'],[4,145,'2.660']]){
            part.selectedIndex=i;
            part.dispatchEvent(new Event('change'));
            check(text('partStats').includes(count+' blok · '+mass+' kg')&&picks.length===count,'stage '+i);
        }
        click('manifest');
        const boxes=byId('bays').querySelectorAll('input[type=checkbox]');
        check(boxes.length===2,'two racks');
        boxes.forEach(box=>box.click());
        const cargo=byId('bays').querySelectorAll('input[type=number]');
        check(cargo.length===4,'two fixed and two replaceable bays');
        cargo.forEach((input,i)=>{input.value=i<2?12:1728;input.dispatchEvent(new Event('input'))});
        check(text('freightTotal')==='3.480 kg','cargo mass');
        click('applyLoad');
        check(text('metrics').includes('27.413')&&text('moon').includes('20.000')&&text('belt').includes('28.000'),
              'loaded mass and both fares');
        const copy=JSON.parse(JSON.stringify(exportPlan()));
        click('undo');check(text('metrics').includes('23.773'),'undo cargo');
        click('redo');check(text('metrics').includes('27.413'),'redo cargo');
        click('blank');check(text('count').startsWith('0 blok'),'empty pad');
        readDesign(copy);
        check(text('payloadText')==='3.480 kg'&&text('count').startsWith('1.180 blok'),'loaded design round trip');
        const invalid=structuredClone(copy);
        invalid.payload.push([0,27,3,100]);
        let rejected=false;
        try{readDesign(invalid)}catch{rejected=true}
        check(rejected&&text('metrics').includes('27.413'),'duplicate payload changes design');
        click('tandem');
        byId('grid').children[112].dispatchEvent(new KeyboardEvent('keydown',{key:'Delete',bubbles:true}));
        check(text('detail').includes('kopling'),'missing central ring');
        click('sample');
        check(text('metrics').includes('19.611')&&text('verdict')==='Rancangan layak','Garuda');
        document.title='Hanggar OK';
    }catch(error){
        document.title='Hanggar FAILED '+error.message;
    }
})();
</script>
"""


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("page", type=Path)
    args.add_argument("--browser", default=shutil.which("google-chrome") or shutil.which("chromium"))
    opts = args.parse_args()
    if not opts.browser:
        args.error("Pass --browser with the path to Chromium, Chrome or Edge.")
    with tempfile.TemporaryDirectory(prefix="test-hanggar-", ignore_cleanup_errors=True) as folder:
        root = Path(folder)
        page = root / "check.html"
        html = opts.page.read_text(encoding="utf-8")
        page.write_text(html.replace("</body>", TEST + "</body>"), encoding="utf-8")
        result = subprocess.run(
            [opts.browser, "--headless", "--disable-gpu", "--disable-extensions", "--no-first-run",
             "--no-default-browser-check", "--disable-background-networking", "--disable-component-update",
             "--disable-sync", "--user-data-dir=" + str(root / "profile"), "--dump-dom", page.as_uri()],
            timeout=60, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
        dom = result.stdout.decode("utf-8", errors="replace")
        title = re.search(r"<title>([^<]*)</title>", dom)
        if not title or title[1] != "Hanggar OK":
            raise RuntimeError(title[1] if title else "No test response from browser")
        print("Checked independent stages, loaded cargo, JSON, undo and a rejected coupling in Hanggar 3D.")


if __name__ == "__main__":
    main()
