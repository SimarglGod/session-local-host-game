// Actual browser input and actual server events. The captured packets are
// rendered identically in both renderers and (optionally) the previous client.
// The added dense geometry is explicitly a synthetic renderer-only witness.
const {chromium}=require('playwright'),{spawn}=require('node:child_process'),{once}=require('node:events');
const fs=require('node:fs'),path=require('node:path'),http=require('node:http'),assert=require('node:assert/strict');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-combat-feedback';
fs.mkdirSync(out,{recursive:true});
const viewport={width:1366,height:768};
function staticServer(root){
  const mime={'.html':'text/html','.js':'application/javascript','.json':'application/json','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
  const server=http.createServer((req,res)=>{
    const pathname=new URL(req.url,'http://localhost').pathname,filename=path.resolve(root,'.'+(pathname.endsWith('/')?pathname+'index.html':pathname));
    if(!filename.startsWith(path.resolve(root)+path.sep)||!fs.existsSync(filename)||!fs.statSync(filename).isFile()){res.writeHead(404);return res.end();}
    res.setHeader('Content-Type',mime[path.extname(filename)]||'application/octet-stream');fs.createReadStream(filename).pipe(res);
  });
  server.listen(0,'127.0.0.1');return server;
}
(async()=>{
 const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
 const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();let browser,baseline;
 try{
  browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const errors=[],page=await browser.newPage({viewport});page.on('pageerror',e=>errors.push(e.message));
  await page.goto(url);await page.waitForSelector('.slot');
  await page.selectOption('#modeChoice','sandbox');
  await page.locator('.slot').nth(4).click();await page.click('#ready');await page.click('#start');
  await page.waitForFunction(()=>state.phase==='practice'&&state.mode==='sandbox'&&me.class===4&&lastFrame>0);
  const welcome=await page.evaluate(()=>structuredClone(config));
  await page.evaluate(()=>{
    window.combatWitness={};
    const old=update;
    update=function(next){
      old(next);
      if(next.phase==='lobby'||!me)return;
      const f=CombatFeedback.frame(next,me,config.hz);
      if(next.session===3){
        if(!combatWitness.impact&&f.hits.some(g=>g.kind==='own'&&g.count>=2))combatWitness.impact=structuredClone(next);
        if(!combatWitness.kill&&f.kills.some(k=>k.mine))combatWitness.kill=structuredClone(next);
      }
      if(next.session===4&&!combatWitness.goal&&f.objectives.size>0)combatWitness.goal=structuredClone(next);
    };
  });
  const aim=await page.evaluate(()=>{
    const m=config.map,free=(x,y,r)=>x>r&&y>r&&x<m.w-r&&y<m.h-r&&m.rects.every(([a,b,w,h])=>
      Math.hypot(x-Math.max(a*m.cell,Math.min(x,(a+w)*m.cell)),y-Math.max(b*m.cell,Math.min(y,(b+h)*m.cell)))>r);
    const p=me;
    for(let j=0;j<16;j++){
      const angle=j*Math.PI/8,dx=Math.cos(angle),dy=Math.sin(angle);
      if([35,70,105,140,175].every(d=>free(p.x+dx*d,p.y+dy*d,20))){
        const point=[p.x+dx*175,p.y+dy*175];
        command('scenario',{case:{map:'campus',enemy:'reptiloid',count:1,wave:1,difficulty:1,seed:77,point,hp:70,stationary:true}});
        return {angle,point};
      }
    }
    throw Error('No free beam lane');
  });
  await page.waitForFunction(()=>state.session===3&&state.enemies.length===1);
  const cursor=await page.evaluate(a=>({x:innerWidth/2+Math.cos(a)*180,y:innerHeight/2+Math.sin(a)*180}),aim.angle);
  await page.mouse.move(cursor.x,cursor.y);await page.mouse.down({button:'left'});
  try{await page.waitForFunction(()=>combatWitness.impact&&combatWitness.kill,null,{timeout:25000});}
  catch(err){console.error('compiler feedback diagnostic',await page.evaluate(()=>({tick:state.tick,phase:state.phase,hp:state.enemies[0]?.hp,me:me.gauges,witness:Object.keys(combatWitness),events:state.events.slice(-8)})));throw err;}
  finally{await page.mouse.up({button:'left'});}
  await page.evaluate(()=>{
    const o=state.objectives.find(o=>o.critical),m=config.map,r=28;
    const free=(x,y)=>m.rects.every(([a,b,w,h])=>Math.hypot(x-Math.max(a*m.cell,Math.min(x,(a+w)*m.cell)),y-Math.max(b*m.cell,Math.min(y,(b+h)*m.cell)))>r);
    const pt=Array.from({length:12},(_,i)=>[o.x+Math.cos(i*Math.PI/6)*90,o.y+Math.sin(i*Math.PI/6)*90]).find(([x,y])=>free(x,y));
    if(!pt)throw Error('No objective approach');
    command('scenario',{case:{map:'campus',enemy:'techz',count:1,wave:10,difficulty:1,seed:77,point:pt,hp:10000,stationary:false}});
  });
  try{await page.waitForFunction(()=>combatWitness.goal,null,{timeout:25000});}
  catch(err){console.error('goal feedback diagnostic',await page.evaluate(()=>({tick:state.tick,phase:state.phase,objective:state.objectives,enemy:state.enemies[0],events:state.events.slice(-8)})));throw err;}
  const w=await page.evaluate(()=>combatWitness);
  const actual=[w.impact,w.kill,w.goal];actual.forEach((s,i)=>s.replay_label=['live grouped beam','live kill','live objective hit'][i]);
  const impact=w.impact.events.filter(e=>e.kind==='enemy_hit'&&e.actor===welcome.id&&e.amount>0&&w.impact.tick-e.tick<.45*welcome.hz);
  assert.ok(impact.length>=2);assert.ok(w.kill.events.some(e=>e.kind==='enemy_defeated'&&e.actor===welcome.id));
  assert.ok(w.goal.events.some(e=>e.kind==='objective_hit'&&e.amount>0));
  fs.writeFileSync(path.join(out,'live-combat-packets.json'),JSON.stringify([welcome,...actual],null,2)+'\n');
  await page.close();
  const rustFile=process.env.SESSION_RIFT_FEEDBACK;
  if(rustFile)assert.ok(fs.existsSync(rustFile),'actual Rust rift witness missing');
  const rift=rustFile?JSON.parse(fs.readFileSync(rustFile,'utf8')):null;
  const dense=structuredClone(w.goal),p=dense.players[0],sample=dense.enemies[0];
  dense.replay_label='synthetic offscreen geometry';dense.events=[];dense.bullets=[];
  dense.enemies=Array.from({length:2500},(_,i)=>({...sample,id:20000+i,boss:false,spectral:false,
    x:p.x-540+(i%50)*21,y:p.y-330+Math.floor(i/50)*13,spawn_tick:0,hp:sample.max_hp}));
  for(let i=0;i<2500;i++)dense.bullets.push({id:30000+i,kind:'hostile',owner:100,x:p.x+3500+i%100,y:p.y+3000+i%45,r:6,expires:dense.tick+64,vx:200,vy:50});
  dense.field.lines=Array.from({length:1200},(_,i)=>({start:[p.x+3100+i%180,p.y-3100+i%160],end:[p.x+3400+i%200,p.y-2800+i%100],width:12,kind:'arc',until:dense.tick+1}));
  // Their centers are outside, but these two long strokes cross the screen.
  dense.field.lines.push({start:[p.x-3400,p.y-35],end:[p.x+350,p.y-35],width:22,kind:'arc',until:dense.tick+1});
  dense.field.lines.push({start:[p.x-2800,p.y-2000],end:[p.x+170,p.y+180],width:25,kind:'arc',until:dense.tick+1});
  dense.sweeps=[{x:p.x+1800,y:p.y,angle:Math.PI,length:2000,half_width:300,start:dense.tick-3,end:dense.tick+10}];
  const rows=[];
  for(const renderer of ['webgl2','canvas2d']){
    const replay=await browser.newPage({viewport});replay.on('pageerror',e=>errors.push(e.message));
    await replay.route('**/replay.json',r=>r.fulfill({json:[welcome,...actual,dense]}));
    await replay.goto(url+'?replay'+(renderer==='canvas2d'?'&canvas':''));
    await replay.waitForFunction(mode=>G.render.mode===mode&&lastFrame>0,renderer);
    const hit=await replay.evaluate(()=>{
      const f=CombatFeedback.frame(state,me,config.hz),own=f.hits.find(g=>g.kind==='own'&&g.count>=2);
      return {count:own.count,sum:own.amount,id:own.id,expected:state.events.filter(e=>e.kind==='enemy_hit'&&e.actor===me.id&&e.target===own.id&&state.tick-e.tick<.45*config.hz).reduce((n,e)=>n+e.amount,0)};
    });
    assert.equal(hit.sum,hit.expected);assert.ok(hit.count>=2);
    await replay.evaluate(()=>{
      const r=G.render,original=r.number;
      window.drawnDamage=[];
      r.number=function(str,x,y,size,col,alpha){
        if(col.css==='#ffedb0')drawnDamage.push(str);
        return original.call(this,str,x,y,size,col,alpha);
      };
      Scene.paint(config,state,me);
    });
    assert.ok((await replay.evaluate(()=>drawnDamage)).includes(String(Math.round(hit.sum))));
    await captureReplay(replay,path.join(out,renderer+'-live-impact.png'));
    await replay.locator('#combatNumbers').selectOption('off',{force:true});
    assert.deepEqual(await replay.evaluate(()=>{drawnDamage=[];Scene.paint(config,state,me);return drawnDamage}),[]);
    assert.equal(await replay.evaluate(()=>localStorage.getItem('v2.combatNumbers')),'off');
    await replay.locator('#combatNumbers').selectOption('all',{force:true});
    assert.ok((await replay.evaluate(()=>{drawnDamage=[];Scene.paint(config,state,me);return drawnDamage})).includes(String(Math.round(hit.sum))));
    await replay.locator('#combatNumbers').selectOption('own',{force:true});

    await replay.selectOption('#frame',{index:1});await replay.waitForFunction(()=>state.replay_label==='live kill');
    assert.equal(await replay.evaluate(()=>CombatFeedback.frame(state,me,config.hz).kills.filter(k=>k.mine).length),1);
    await captureReplay(replay,path.join(out,renderer+'-live-kill.png'));
    await replay.selectOption('#frame',{index:2});await replay.waitForFunction(()=>state.replay_label==='live objective hit'&&document.querySelector('.developer-health[data-impact="hostile"]'));
    assert.match(await replay.locator('.developer-health .impact-tag').textContent(),/ПОД УДАРОМ/);
    await captureReplay(replay,path.join(out,renderer+'-live-objective.png'));
    await replay.selectOption('#frame',{index:3});await replay.waitForFunction(()=>state.replay_label==='synthetic offscreen geometry');
    assert.equal(await replay.evaluate(()=>G.render.cullSprites),renderer==='webgl2');
    const cull=await replay.evaluate(()=>{
      const R=G.render;
      const draw=enable=>{R.cullSprites=enable;const at=performance.now();Scene.paint(config,state,me);return {ms:performance.now()-at,instances:R.inst,calls:R.calls,culled:R.culled}};
      const pixels=()=>{const {width,height}=R.canvas,bytes=new Uint8Array(width*height*4);
        if(R.gl)R.gl.readPixels(0,0,width,height,R.gl.RGBA,R.gl.UNSIGNED_BYTE,bytes);
        else bytes.set(R.ctx.getImageData(0,0,width,height).data);return bytes;};
      const a=draw(false),before=pixels(),b=draw(true),after=pixels();let differences=0,maxDiff=0;
      for(let i=0;i<before.length;i++){const d=Math.abs(before[i]-after[i]);if(d)differences++;maxDiff=Math.max(maxDiff,d);}
      const timings={off:[],on:[]};for(const mode of [false,true,true,false])for(let n=0;n<16;n++)timings[mode?'on':'off'].push(draw(mode).ms);
      R.cullSprites=R.mode==='webgl2';Scene.paint(config,state,me);
      return {a,b,differences,maxDiff,pixels:before.length/4,timings};
    });
    assert.equal(cull.differences,0,'cull changed visible pixels');assert.ok(cull.b.culled>=4000,JSON.stringify(cull));
    if(renderer==='webgl2'){assert.equal(cull.b.calls,1);assert.ok(cull.b.instances<cull.a.instances);}
    rows.push({renderer,hit,cull});
    await replay.close();
    if(rift){
      const p=await browser.newPage({viewport});p.on('pageerror',e=>errors.push(e.message));
      await p.route('**/replay.json',r=>r.fulfill({json:rift}));await p.goto(url+'?replay'+(renderer==='canvas2d'?'&canvas':''));
      await p.waitForFunction(mode=>G.render.mode===mode&&lastFrame>0,renderer);
      assert.equal(await p.locator('.developer-health').first().getAttribute('data-impact'),'');
      await p.selectOption('#frame',{index:1});
      await p.waitForFunction(()=>document.querySelector('.developer-health[data-impact="friendly"]'));
      assert.match(await p.locator('.developer-health .impact-tag').first().textContent(),/СВОЙ ОГОНЬ/);
      const readable=await p.locator('.developer-health .impact-tag').first().evaluate(el=>({text:el.textContent,scroll:el.scrollWidth,client:el.clientWidth}));
      assert.ok(readable.scroll<=readable.client+1,JSON.stringify(readable));

      assert.match(await p.locator('#player .impact-tag').textContent(),/СВОЙ ОГОНЬ/);
      const records=await p.evaluate(()=>{const f=CombatFeedback.frame(state,me,config.hz);return {target:[...f.objectives.values()],self:f.players.get(me.id)}});
      assert.ok(records.target[0].friendly>0);assert.ok(records.self.friendly>0);
      await captureReplay(p,path.join(out,renderer+'-actual-rift.png'));await p.close();
      rows.at(-1).rift=records;
    }
  }
  if(process.env.SESSION_BASELINE_PUBLIC){
    baseline=staticServer(process.env.SESSION_BASELINE_PUBLIC);await once(baseline,'listening');
    const root='http://127.0.0.1:'+baseline.address().port+'/v2/';
    const p=await browser.newPage({viewport});p.on('pageerror',e=>errors.push(e.message));
    await p.route('**/replay.json',r=>r.fulfill({json:[welcome,...actual]}));await p.goto(root+'?replay');
    await p.waitForFunction(()=>G.render.mode==='webgl2'&&lastFrame>0);
    for(let i=0;i<actual.length;i++){
      await p.selectOption('#frame',{index:i});await p.waitForFunction(label=>state.replay_label===label,actual[i].replay_label);
      await captureReplay(p,path.join(out,'baseline-webgl2-'+['live-impact','live-kill','live-objective'][i]+'.png'));
    }
    await p.close();
  }
  assert.deepEqual(errors,[]);
  fs.writeFileSync(path.join(out,'combat-feedback-witness.json'),JSON.stringify(rows,null,2)+'\n');
  console.log('PASS real beam impacts and kill, real siege hit, exact pixel-preserving offscreen culling, both renderers',rows.map(r=>({renderer:r.renderer,grouped:r.hit.count,culled:r.cull.b.culled,differences:r.cull.differences})));
 }finally{await browser?.close();server.kill();baseline?.close();}
})().catch(e=>{console.error(e);process.exitCode=1});
