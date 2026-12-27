// Same real dense engine replay in both renderers. Only the minimap may
// reuse exact pixels when the authoritative object & camera do not change.
// The personal focus brackets are purely an overlay, not a hitbox.
const {chromium}=require('playwright'),{spawn}=require('node:child_process'),{once}=require('node:events');
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),http=require('node:http');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-minimap';fs.mkdirSync(out,{recursive:true});
const src=JSON.parse(fs.readFileSync(process.env.SESSION_MIXED_COMBAT,'utf8'));
const iterations=Number(process.env.SESSION_MINIMAP_ITERATIONS||8);assert.ok(iterations>=2&&iterations<=16);
function staticServer(root){
 const mime={'.html':'text/html','.js':'application/javascript','.json':'application/json','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
 const s=http.createServer((req,res)=>{
  const u=new URL(req.url,'http://localhost').pathname,f=path.resolve(root,'.'+(u.endsWith('/')?u+'index.html':u));
  if(!f.startsWith(path.resolve(root)+path.sep)||!fs.existsSync(f)||!fs.statSync(f).isFile()){res.writeHead(404);return res.end();}
  res.setHeader('Content-Type',mime[path.extname(f)]||'application/octet-stream');fs.createReadStream(f).pipe(res);
 });s.listen(0,'127.0.0.1');return s;
}
(async()=>{
 const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
 let browser,baseline;
 try{
  const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
  browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  if(process.env.SESSION_BASELINE_PUBLIC){baseline=staticServer(process.env.SESSION_BASELINE_PUBLIC);await once(baseline,'listening');}
  const results=[];
  for(const kind of ['hits','warnings'])for(const renderer of ['webgl2','canvas2d']){
   const {welcome,frame}=src[kind];assert.ok(frame.players.length===8&&frame.enemies.length>=2000);
   async function load(root){
    const p=await browser.newPage({viewport:{width:1366,height:768}});
    await p.route('**/replay.json',r=>r.fulfill({json:[welcome,frame]}));
    await p.goto(root+'?replay'+(renderer==='canvas2d'?'&canvas':''));
    await p.waitForFunction(m=>G.render.mode===m&&lastFrame>0,renderer,{polling:25,timeout:30000});
    return p;
   }
   let oldPng=null;
   if(baseline){
    const old=await load('http://127.0.0.1:'+baseline.address().port+'/v2/');
    oldPng=await old.evaluate(()=>$('minimap').toDataURL());
    await old.close();
   }
   const page=await load(url),errors=[];page.on('pageerror',e=>errors.push(e.message));
   const result=await page.evaluate(iterations=>{
    const canvas=$('minimap'),ctx=canvas.getContext('2d'),R=G.render,source=state,viewer=me;
    const methods=['clearRect','drawImage','fillRect','strokeRect','arc','stroke','fill','fillText','strokeText'];
    const originals=Object.fromEntries(methods.map(m=>[m,ctx[m]]));
    const priorRestore=ctx.restore;let counters={},samples=[],start=0;
    for(const m of methods)ctx[m]=function(...args){
      counters[m]=(counters[m]||0)+1;
      if(m==='clearRect')start=performance.now();
      return originals[m].apply(this,args);
    };
    ctx.restore=function(...args){const result=priorRestore.apply(this,args);if(start){samples.push(performance.now()-start);start=0;}return result;};
    const oldSpr=R.spr;let calls=0,locator=[];
    R.spr=function(sprite,x,y,w,h,...rest){calls++;if(sprite?.name==='selfFocus')locator.push({x,y,w,h,order:calls});return oldSpr.call(this,sprite,x,y,w,h,...rest);};
    const trials=[];
    try{
     Scene.paint(config,{...source},viewer);
     Scene.paint(config,source,viewer);
     const reference=canvas.toDataURL();
     // A: exact state in a new authoritative object, B: repeat that same
     // immutable state. Every repaint must still produce identical pixels.
     for(const fresh of [true,false,false,true]){
      Scene.paint(config,source,viewer);counters={};samples=[];
      const times=[];
      for(let i=0;i<iterations;i++){
       const t=performance.now();Scene.paint(config,fresh?{...source}:source,viewer);times.push(performance.now()-t);
      }
      const pixels=canvas.toDataURL();trials.push({fresh,counters:{...counters},samples:[...samples],times,equal:pixels===reference});
     }
     // The camera/zoom changes between receipts. It must repaint once and
     // the exact image must differ, then be stable on the next same view.
     Scene.paint(config,source,viewer);counters={};
     R.canvas.dispatchEvent(new WheelEvent('wheel',{deltaY:-175,bubbles:true,cancelable:true}));
     Scene.paint(config,source,viewer);const zoom=canvas.toDataURL(),zoomPaints=counters.clearRect||0;
     counters={};Scene.paint(config,source,viewer);const zoomRepeat=counters.clearRect||0;
     // New actual viewer (different slot) means outline and minimap camera
     // must follow its real coordinates, even at the same tick.
     const other=source.players.find(p=>p.id!==viewer.id&&p.hp>0);
     counters={};Scene.paint(config,source,other);const otherPaints=counters.clearRect||0;
     const otherPixels=canvas.toDataURL();
     // On the actual dense original view, the marker is last, one sprite
     // anchored to player's real coordinates. No opaque mask is used.
     calls=0;locator=[];Scene.paint(config,source,viewer);const final={calls,locator,p:[viewer.x,viewer.y],scale:Scene.scale};
     return {reference,trials,zoomPaints,zoomRepeat,changedByZoom:zoom!==reference,otherPaints,changedByViewer:otherPixels!==zoom,final,enemies:source.enemies.length,tick:source.tick};
    }finally{for(const m of methods)ctx[m]=originals[m];ctx.restore=priorRestore;R.spr=oldSpr;}
   },iterations);
   assert.ok(result.trials.every(t=>t.equal));
   for(const t of result.trials){
    assert.equal(t.counters.clearRect||0,t.fresh?iterations:0);
    assert.equal(t.counters.fillRect||0,t.fresh?iterations*frame.enemies.filter(e=>!e.boss).length:0);
   }
   if(oldPng)assert.equal(result.reference,oldPng,'exact prior renderer minimap pixels');
   assert.equal(result.zoomPaints,1);assert.equal(result.zoomRepeat,0);assert.ok(result.changedByZoom);
   assert.equal(result.otherPaints,1);assert.ok(result.changedByViewer);
   assert.equal(result.final.locator.length,1);const mark=result.final.locator[0];
   assert.deepEqual([mark.x,mark.y],result.final.p);assert.equal(mark.order,result.final.calls);
   assert.ok(mark.w*result.final.scale>=71.999);
   fs.writeFileSync(path.join(out,renderer+'-'+kind+'-map.png'),Buffer.from(result.reference.split(',')[1],'base64'));
   delete result.reference;results.push({renderer,kind,oldEqual:!!oldPng,...result});
   assert.deepEqual(errors,[]);await page.close();
  }
  fs.writeFileSync(path.join(out,'minimap-cache.json'),JSON.stringify(results,null,2)+'\n');
  console.log('PASS exact map pixels, per-receipt updates, zoom and view change, visible final personal focus in both renderers');
 }finally{await browser?.close();server.kill();baseline?.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
