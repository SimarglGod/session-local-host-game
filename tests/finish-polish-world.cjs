// Live lobby plus replay-derived render witnesses, not a human playtest.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs'),path=require('node:path');
const assert=require('node:assert/strict');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-world';
fs.mkdirSync(out,{recursive:true});
const [welcome,sample]=JSON.parse(fs.readFileSync('public/v2/replay.json','utf8'));
function frame(id){
  const f=structuredClone(sample),m=welcome.maps[id],g=m.esp[0];
  f.map_id=id;f.replay_label=id;f.tick=100;f.events=[];f.bullets=[];f.sweeps=[];
  f.players[0].x=g[0]+30;f.players[0].y=g[1]+30;
  f.enemies=[];f.threats=[{id:900,source:0,x:g[0]+30,y:g[1]+30,r:90,active:132,fade:148,end:172}];
  f.bosses=[{id:901,kind:'shizik',hp:36,max_hp:100,shield:20,phase:3,phases:4}];
  for(const k of Object.keys(f.field))if(Array.isArray(f.field[k]))f.field[k]=[];
  f.field.pull=null;
  return f;
}
(async()=>{
  const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const pages=[],errors=[],rows=[];
    const lobby=await browser.newPage({viewport:{width:1366,height:768}});pages.push(lobby);
    lobby.on('pageerror',e=>errors.push(e.message));
    await lobby.goto(url);await lobby.waitForFunction(()=>document.querySelectorAll('.slot img').length===8&&Array.from(document.querySelectorAll('.slot img')).every(i=>i.complete));
    const roles=await lobby.locator('.class-role').allTextContents();
    assert.equal(roles.length,8);assert.equal(new Set(roles).size,8);
    for(const id of ['campus','complex','twin']){
      await lobby.selectOption('#mapChoice',id);
      await lobby.waitForFunction(id=>state.map_id===id&&$('mapPreviewName').textContent===config.maps[id].title,id);
      const info=await lobby.evaluate(()=>({map:state.map_id,caption:$('mapPreviewMeta').textContent,aria:$('mapPreview').getAttribute('aria-label'),ready:$('readySummary').textContent}));
      assert.ok(info.caption.startsWith(String(welcome.maps[id].esp.length)));assert.match(info.ready,/В сети 1/);
      await captureReplay(lobby,path.join(out,'lobby-'+id+'.png'));
      rows.push(info);
    }
    await lobby.close();
    for(const mode of ['webgl2','canvas2d']){
      const page=await browser.newPage({viewport:{width:1366,height:768}});pages.push(page);
      page.on('pageerror',e=>errors.push(e.message));
      const warnings=[];page.on('console',m=>{if(m.text().includes('атлас переполнен'))warnings.push(m.text())});
      await page.route('**/replay.json',r=>r.fulfill({json:[welcome,...['campus','complex','twin'].map(frame)]}));
      await page.goto(url+'?replay'+(mode==='canvas2d'?'&canvas':''));
      await page.waitForFunction(mode=>G.render.mode===mode&&lastFrame>0,mode);
      await page.evaluate(()=>{
        const r=G.render,original=r.spr,number=r.number,paint=Scene.paint;
        window.worldWitness=null;let draw=null;
        r.spr=function(sprite,x,y,w,h,a,col,alpha,...rest){
          if(draw&&['worldGate','worldFloor','worldObjective'].includes(sprite?.name))draw.terrain.push({name:sprite.name,x,y,w,h,col:col.css,alpha});
          return original.call(this,sprite,x,y,w,h,a,col,alpha,...rest);
        };
        r.number=function(str,x,y,size,col,a){if(draw)draw.numbers.push({str,x,y,size});return number.call(this,str,x,y,size,col,a)};
        Scene.paint=function(...args){
          draw={map:state.map_id,terrain:[],numbers:[]};const ret=paint.apply(this,args);
          window.worldWitness={...draw,calls:r.calls,instances:r.inst};draw=null;return ret;
        };
      });
      for(const [i,id] of ['campus','complex','twin'].entries()){
        await page.selectOption('#frame',{index:i});
        await page.waitForFunction(id=>worldWitness?.map===id&&worldWitness.terrain.length,id);
        const w=await page.evaluate(()=>worldWitness),g=welcome.maps[id].esp[0];
        assert.ok(w.terrain.some(t=>t.name==='worldGate'&&t.x===g[0]&&t.y===g[1]),'entrance not grounded in map');
        assert.ok(w.terrain.some(t=>t.name==='worldFloor'));
        assert.ok(w.numbers.some(n=>n.str==='0.5'&&n.x===g[0]+30&&n.y===g[1]-40),'authoritative countdown');
        const thresholds=await page.locator('.boss-threshold').evaluateAll(els=>els.map(e=>e.style.left));
        assert.deepEqual(thresholds,['20%','45%','75%']);assert.match(await page.locator('.phase-label').textContent(),/III \/ IV/);
        if(mode==='webgl2')assert.equal(w.calls,1,'terrain must remain atlas-batched');
        await captureReplay(page,path.join(out,mode+'-'+id+'.png'));
        rows.push({renderer:mode,map:id,gate:g,instances:w.instances,calls:w.calls,floorTiles:w.terrain.filter(t=>t.name==='worldFloor').length,thresholds,countdown:'0.5'});
      }
      assert.deepEqual(warnings,[]);await page.close();
    }
    assert.deepEqual(errors,[]);
    fs.writeFileSync(path.join(out,'world-witness.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real lobby class roles, all map previews, exact entrance marks, phase thresholds, countdown, both renderers and single WebGL atlas draw');
  }finally{await browser?.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1});
