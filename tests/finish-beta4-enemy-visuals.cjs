// Test the actual v2 browser entry point, in both supported renderers.
// Fixtures use the shipped real replay as a complete game-state template,
// but deliberately arrange the new authoritative metadata in test cases.
// The 2,500-body case is a synthetic CLIENT rendering load, not server AI
// throughput or a physical playtest.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const fs=require('node:fs');
const http=require('node:http');
const {join,resolve,extname}=require('node:path');
const assert=require('node:assert/strict');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta4-enemy-visuals';
const source=JSON.parse(fs.readFileSync('public/v2/replay.json','utf8'));
const [welcome,original]=source;
const manifest=JSON.parse(fs.readFileSync('public/assets/sprites.json','utf8'));
const roster=new Map(welcome.roster.map((p,i)=>[p.key,{...p,index:i}]));
const roles=['reptiloid','ufo','antilev','spacejunk','ancient','homework','many_little'];
const origin=original.players[0],mx=origin.x,my=origin.y;
function frame(label,tick){
  const s=structuredClone(original);
  s.replay_label=label;s.tick=tick;s.events=[];s.enemies=[];s.bosses=[];
  s.bullets=[];s.sweeps=[];s.threats=[];
  for(const k of Object.keys(s.field)){
    if(Array.isArray(s.field[k]))s.field[k]=[];
  }
  if(s.field.pull)s.field.pull=null;
  return s;
}
function enemy(id,key,x,y,spawn_tick,spawn_pos){
  const t=roster.get(key)||{r:14,hp:20,role:'child'};
  return {id,art:key,boss:t.role==='boss',elite:t.role==='elite',r:t.r,
    x,y,hp:Math.max(20,t.hp),max_hp:Math.max(20,t.hp),spawn_tick,spawn_pos,
    protection:{shield:0,immune_until:0}};
}
const birth=frame('role-spawns',160);
roles.forEach((key,i)=>{
  const x=mx-345+i*115,y=my-115;
  birth.enemies.push(enemy(900+i,key,x,y,150,[x,y-40]));
});
const motion=frame('actual-adjacent-motion',164);
motion.enemies=birth.enemies.map(e=>({...e,x:e.x+12}));
const stale=frame('old-spawn-no-replay',400);
stale.enemies=birth.enemies;
const phase=frame('teacher-phase-three',440),boss=enemy(1300,'starets',mx+140,my-130,20,[0,0]);
boss.hp=175;boss.max_hp=700;
phase.enemies=[boss];phase.bosses=[{id:boss.id,kind:boss.art,hp:boss.hp,max_hp:boss.max_hp,phase:3,phases:4,phase_tick:433,x:boss.x,y:boss.y}];
const defeat=frame('teacher-defeat',446);
defeat.events=[{kind:'teacher_defeat',id:550,actor:boss.id,target:3,tick:440,x:boss.x,y:boss.y,amount:3}];
const dense=frame('synthetic-2500-render-only',700);
const map=welcome.maps[original.map_id];
const ordinary=welcome.roster.filter(r=>!r.boss);
for(let i=0;i<2500;i++){
  const key=ordinary[i%ordinary.length].key,x=65+(i%50)*(map.w-130)/49,y=65+Math.floor(i/50)*(map.h-130)/49;
  dense.enemies.push(enemy(3000+i,key,x,y,i%5===0?693:20,[x,y]));
}
const packed=frame('synthetic-2500-packed-render-only',720);
for(let i=0;i<2500;i++){
  const key=ordinary[i%ordinary.length].key,x=mx-550+(i%50)*22,y=my-365+Math.floor(i/50)*14;
  // A deliberately pathological packed crop: every body intersects the
  // viewport, and many arrivals overlap. Do not extrapolate AI or FPS.
  const e=enemy(6000+i,key,x,y,714,[x,y]);
  if(i%2===0)e.hp=e.max_hp*.5;
  packed.enemies.push(e);
}
const replay=[welcome,birth,motion,stale,phase,defeat,dense,packed];
const labels=replay.slice(1).map(s=>s.replay_label);
fs.mkdirSync(out,{recursive:true});
async function fixtureServer(){
  const root=resolve('public');
  const mime={'.html':'text/html','.js':'application/javascript','.json':'application/json','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
  const server=http.createServer((req,res)=>{
    const pathname=new URL(req.url,'http://localhost').pathname;
    const filename=resolve(root,'.'+(pathname.endsWith('/')?pathname+'index.html':pathname));
    if(!filename.startsWith(root+'/')||!fs.existsSync(filename)||!fs.statSync(filename).isFile()){res.writeHead(404);return res.end();}
    res.setHeader('Content-Type',mime[extname(filename)]||'application/octet-stream');
    fs.createReadStream(filename).pipe(res);
  });
  server.listen(0,'127.0.0.1');await once(server,'listening');
  return {url:'http://127.0.0.1:'+server.address().port+'/v2/',close:()=>server.close()};
}
async function launchServer(){
  if(!process.argv[2])return fixtureServer();
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  const line=(await once(server.stdout,'data'))[0].toString().trim();
  const url=line.split(' ').pop().replace(/\/?$/,'/');
  return {url,close:()=>server.kill()};
}
(async()=>{
  const server=await launchServer();
  let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
    const results=[];
    for(const [renderer,fallback] of [['webgl2',false],['canvas2d',false],['webgl2',true]]){
      const page=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[],consoleErrors=[],missing=[];
      page.on('pageerror',e=>errors.push(e.message));
      page.on('console',m=>{if(m.text().includes('атлас переполнен'))consoleErrors.push(m.text());});
      await page.route('**/replay.json',r=>r.fulfill({json:replay}));
      if(fallback){
        const asset=manifest.et_antilev;
        assert.ok(asset);
        await page.route('**/'+asset,r=>{missing.push(asset);return r.abort();});
      }
      await page.goto(server.url+'?replay'+(renderer==='canvas2d'?'&canvas':''));
      await page.waitForFunction(renderer=>state?.replay_label==='role-spawns'&&G.render.mode===renderer&&lastFrame>0,renderer,{timeout:20000});
      await page.evaluate(()=>{
        const R=G.render,original=R.spr,paint=Scene.paint;
        window.beta4VisualRows=[];window.beta4VisualBenchmark=false;window.beta4VisualFrame=null;
        R.spr=function(sprite,x,y,w,h,angle,col,alpha){
          if(window.beta4VisualFrame&&!window.beta4VisualBenchmark){
            const row=window.beta4VisualFrame,key=sprite?.name;
            if(key?.startsWith('enemyGate_'))row.marks.push({key,x,y,w,h,angle,color:col.css,alpha});
            if(/^et\d+$/.test(key||''))row.bodies.push({key,x,y,w,h});
            if(key==='line'&&alpha===0.38)row.trails.push({x,y,w,h,angle});
            if(key==='white'&&col.css==='#fa787c')row.hpBars++;
          }
          return original.apply(this,arguments);
        };
        Scene.paint=function(...args){
          const row={label:state.replay_label,marks:[],bodies:[],trails:[],hpBars:0};
          window.beta4VisualFrame=row;
          const begin=performance.now();const ret=paint.apply(this,args);
          row.ms=performance.now()-begin;
          row.inst=R.inst;row.calls=R.calls;row.cam=[R.camX,R.camY,R.vw,R.vh];
          if(beta4VisualBenchmark&&row.label.startsWith('synthetic-2500')){
            const key=row.label,previous=beta4VisualRows.filter(r=>r.key===key).length;
            if(previous<30)beta4VisualRows.push({key,ms:row.ms});
          }
          return ret;
        };
      });
      if(fallback)assert.ok(missing.length>0);
      const data=[];
      for(const [i,label] of labels.entries()){
        await page.selectOption('#frame',{index:i});
        await page.waitForFunction(label=>window.beta4VisualFrame?.label===label&&window.beta4VisualFrame.ms>=0,
          label,{timeout:15000});
        const row=await page.evaluate(()=>beta4VisualFrame);
        if(i===0){
          const expected=['swarm','ranged','special','elite','siege','support','child'];
          for(let j=0;j<birth.enemies.length;j++){
            const e=birth.enemies[j];
            assert.ok(row.marks.some(m=>m.key==='enemyGate_'+expected[j]&&m.x===e.spawn_pos[0]&&m.y===e.spawn_pos[1]&&m.alpha>0));
          }
          assert.equal(row.bodies.length,roles.length);
        }else if(i===1){
          // The trail direction comes from the two actual adjacent states,
          // and cannot be synthesized on a seek or giant displacement.
          assert.ok(row.trails.length>=roles.length,'visible movement trails');
          assert.ok(row.trails.every(t=>Math.abs(t.angle)<.00001));
        }else if(i===2){
          assert.ok(stale.enemies.every(e=>!row.marks.some(m=>m.x===e.spawn_pos[0]&&m.y===e.spawn_pos[1])));
          assert.equal(row.trails.length,0);
        }else if(i===3){
          assert.ok(row.marks.some(m=>m.key==='enemyGate_boss'&&m.x===boss.x&&m.y===boss.y&&m.color==='#ff9fb5'));
          assert.equal(row.bodies.length,1);
        }else if(i===4){
          assert.equal(row.bodies.length,0);
          assert.ok(row.marks.some(m=>m.key==='enemyGate_boss'&&m.x===boss.x&&m.y===boss.y&&m.color==='#fff0bd'));
        }else{
          const [x,y,w,h]=row.cam;
          const fixture=i===5?dense:packed;
          const expected=fixture.enemies.filter(e=>{
            const margin=e.r*1.85+64;
            return e.x+margin>=x&&e.x-margin<=x+w&&e.y+margin>=y&&e.y-margin<=y+h;
          });
          assert.equal(row.bodies.length,expected.length);
          if(i===5)assert.ok(row.bodies.length>300&&row.bodies.length<2500,'actual on-screen/near-screen body count');
          else {
            assert.equal(row.bodies.length,2500,'all visible bodies must be submitted');
            assert.equal(row.hpBars,1250,'dense crowd must retain every injured body HP bar');
          }
        }
        // Once the renderer is pinned, capture the real screen. No image
        // is generated outside the browser.
        const file=renderer+(fallback?'-missing-svg':'')+'-'+label+'.png';
        await captureReplay(page,join(out,file));
        if(i>=5){
          // Stop collecting individual sprite witnesses before the timing
          // run. This avoids measuring thousands of test-only objects.
          await page.evaluate(()=>{window.beta4VisualBenchmark=true;});
          await page.waitForFunction(label=>beta4VisualRows.filter(r=>r.key===label).length>=20,label,{timeout:30000});
          await page.evaluate(()=>{window.beta4VisualBenchmark=false;});
        }
        data.push({label,bodyCount:row.bodies.length,markCount:row.marks.length,trailCount:row.trails.length,injuredOrVisibleHpBars:row.hpBars,
          renderJsMs:row.ms,instances:row.inst,drawCalls:row.calls,cam:row.cam,file});
      }
      await page.waitForTimeout(900);
      const density=await page.evaluate(()=>beta4VisualRows);
      assert.ok(density.length>0);
      assert.deepEqual(errors,[]);
      assert.deepEqual(consoleErrors,[]);
      results.push({renderer,fallback,densityRenderJsMs:density,rows:data});
      await page.close();
    }
    fs.writeFileSync(join(out,'beta4-enemy-visuals.json'),JSON.stringify({source:'replay-derived visual fixtures; density is rendering only; densityRenderJsMs excludes sprite witness collection',results},null,2)+'\n');
    console.log('PASS role arrival gates, real-adjacent movement, stale spawn suppression, phase/defeat, density/culling, fallback:',results.map(r=>[r.renderer,r.fallback,r.rows.at(-1).bodyCount]));
  }finally{await browser?.close();server.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
