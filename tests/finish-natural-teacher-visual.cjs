// Select real frames from every complete natural teacher fight and display
// them via the shipped WebGL renderer. No injected stats or authored replay.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/natural-teachers';
const source=process.env.SESSION_AUDIT_BOSS_REPLAY_DIR;
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[],results=[];let replay;
    page.on('pageerror',err=>errors.push(err.message));
    await page.route('**/replay.json',r=>r.fulfill({json:replay}));
    for(let wave=4;wave<=36;wave+=4){
      const [welcome,...frames]=fs.readFileSync(join(source,'wave-'+String(wave).padStart(2,'0')+'.ndjson'),'utf8').trim().split('\n').map(JSON.parse);
      assert.ok(frames.length>2,'complete sampled fight '+wave);
      assert.ok(['reward','shop','won'].includes(frames.at(-1).phase),'clear teacher '+wave);
      assert.ok(frames.every(s=>s.players.length===8&&s.players.every(p=>p.online)));
      const boss=f=>f.enemies.find(e=>e.boss);
      const before=frames.filter(f=>f.phase==='practice'&&boss(f));
      assert.ok(before.length>0,'teacher present '+wave);
      const key=boss(before[0]).art;
      assert.equal(key,welcome.roster[wave/4-1].key);
      assert.ok(before.every(f=>boss(f).art===key));
      const cues=f=>{
        const id=boss(f).id;
        return {warning:f.threats.filter(t=>t.source===id&&t.active>f.tick),
          active:f.threats.filter(t=>t.source===id&&t.active<=f.tick&&f.tick<t.fade),
          shots:f.bullets.filter(b=>b.kind==='hostile'&&b.owner===id)};
      };
      const warning=before.find(f=>cues(f).warning.length);
      const active=before.find(f=>cues(f).active.length||cues(f).shots.length);
      const dense=before.reduce((a,b)=>a.bullets.length+a.threats.length>=b.bullets.length+b.threats.length?a:b);
      const selected=new Map();
      for(const [label,f] of [['engage',before[0]],['warning',warning],['active',active],['dense',dense]])if(f&&!selected.has(f.tick))selected.set(f.tick,{label,f});
      const result={wave,key,firstTick:frames[0].tick,bossFirst:before[0].tick,endTick:frames.at(-1).tick,frames:frames.length,
        finalPhase:frames.at(-1).phase,images:[]};
      for(const {label,f} of selected.values()){
        const e=boss(f);
        const viewer=f.players.filter(p=>p.hp>0).sort((a,b)=>Math.hypot(a.x-e.x,a.y-e.y)-Math.hypot(b.x-e.x,b.y-e.y))[0];
        assert.ok(viewer,'at least one live viewer '+wave);
        const name=wave+'-'+key+'-'+label;
        const actual={...f,replay_label:name};
        replay=[{...welcome,id:viewer.id,card:{id:'teacher',name:'Преподаватель '+wave/4,effect:'Естественный бой',before:wave,after:wave,rarity:'BOSS'}},actual];
        await page.goto(url+'?replay');
        await page.waitForFunction(({name,key})=>state?.replay_label===name&&state.enemies.some(e=>e.art===key)&&G.render.mode==='webgl2'&&lastFrame>0,{name,key},{timeout:20000});
        await page.evaluate(({key,name})=>{
          const r=G.render,original=r.spr,scene=Scene.paint;
          window.teacherPaint={};
          r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
            if(state.replay_label===name){
              const e=state.enemies.find(e=>e.art===key),idx=config.roster.findIndex(t=>t.key===key);
              const near=(a,b)=>Math.abs(a-b)<0.02;
              if(e&&sprite===G.atlas.sprites['et'+idx]&&near(x,e.x)&&near(y,e.y)&&alpha>0)teacherPaint.body={x,y,w,alpha};
              if(alpha>0&&sprite===G.atlas.sprites.ring&&state.threats.some(t=>t.source===e.id&&near(t.x,x)&&near(t.y,y)))teacherPaint.zone=true;
              if(alpha>0&&sprite===G.atlas.sprites.disc&&state.bullets.some(b=>b.kind==='hostile'&&b.owner===e.id&&near(b.x,x)&&near(b.y,y)))teacherPaint.shot=true;
            }
            return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
          };
          Scene.paint=function(...args){window.teacherPaint={};return scene.apply(this,args);};
        },{key,name});
        await page.waitForFunction(()=>teacherPaint.body,null,{timeout:15000});
        const painted=await page.evaluate(()=>teacherPaint);
        // Where a cue is in the recorded snapshot, confirm its actual sprite
        // draw; if off-screen, report that rather than substituting a fake.
        const cue=cues(f);
        result.images.push({label,tick:f.tick,viewer:viewer.id,position:[viewer.x,viewer.y],boss:[e.x,e.y,e.hp,e.max_hp],
          warnings:cue.warning.length,active:cue.active.length,shots:cue.shots.length,painted,file:name+'.png'});
        await page.screenshot({path:join(out,name+'.png')});
      }
      results.push(result);
      fs.writeFileSync(join(out,'natural-teacher-webgl.json'),JSON.stringify(results,null,2)+'\n');
      console.log('PASS natural teacher',wave,key,frames.length,'frames');
    }
    assert.equal(results.length,9);
    assert.deepEqual(errors,[]);
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
