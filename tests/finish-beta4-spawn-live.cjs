// Real network server, real browser, F2 sandbox scenario creates ordinary
// enemy profiles through the same spawn_profile path as the campaign.
// The observed birth location/tick come from live full/delta packets, not
// from a fabricated replay. Phase transitions are independently verified
// by the live-campaign engine tests because F2 retains historical clocks.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta4-spawn-live';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let browser;
  try{
    const url=await Promise.race([
      once(server.stdout,'data').then(([buf])=>buf.toString().trim().split(' ').pop()),
      once(server,'exit').then(([code])=>{throw Error('server exited before startup: '+code);})
    ]);
    console.log('Live spawn server:',url);
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.goto(url);console.log('Live spawn page loaded');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===0&&G.render.mode==='webgl2'&&lastFrame>0);
    console.log('Live spawn sandbox started');
    await page.evaluate(()=>{
      const R=G.render,spr=R.spr,paint=Scene.paint;
      window.beta4SpawnProbe=null;
      Scene.paint=function(...args){
        if(window.beta4SpawnProbe&&state.session!==beta4SpawnProbe.from){
          const e=state.enemies.find(e=>e.art===beta4SpawnProbe.key);
          if(e&&Array.isArray(e.spawn_pos)&&Number.isFinite(e.spawn_tick)){
            beta4SpawnProbe.enemy={...e};
            beta4SpawnProbe.tick=state.tick;
          }
        }
        return paint.apply(this,args);
      };
      R.spr=function(tile,x,y,w,h,angle,color,alpha,...rest){
        const q=window.beta4SpawnProbe,e=q?.enemy;
        if(e&&e.spawn_pos&&state.session!==q.from&&state.tick-e.spawn_tick>=0&&state.tick-e.spawn_tick<config.hz*.78){
          if(tile?.name==='enemyGate_'+q.role&&x===e.spawn_pos[0]&&y===e.spawn_pos[1]&&alpha>0){
            q.gate??={x,y,w,h,angle,alpha,tick:state.tick,ink:color.css};
          }
          const i=config.roster.findIndex(t=>t.key===q.key);
          if(tile===G.atlas.sprites['et'+i]&&x===e.x&&y===e.y&&alpha>0)q.body??={x,y,tick:state.tick};
        }
        return spr.call(this,tile,x,y,w,h,angle,color,alpha,...rest);
      };
    });
    const rows=[];
    for(const [key,role] of [['reptiloid','swarm'],['ufo','ranged'],['antilev','special'],['spacejunk','elite'],['ancient','siege'],['homework','support']]){
      await page.evaluate(({key,role})=>{
        window.beta4SpawnProbe={key,role,from:state.session};
        const from=state.session;
        // Keep the real spawn tick frozen before taking the screenshot.
        // A slow software compositor otherwise lets this tiny unarmed test
        // party die before the following scenario can start.
        const timer=setInterval(()=>{
          if(state.session!==from){clearInterval(timer);command('pause',{value:true});}
        },4);
        setTimeout(()=>clearInterval(timer),3000);
        command('scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:key,
          trace:true,seed:211,point:[me.x+180,me.y]}});
      },{key,role});
      try{await page.waitForFunction(()=>state.paused&&beta4SpawnProbe?.gate&&beta4SpawnProbe?.body,null,{timeout:20000});}
      catch(error){
        const diagnostic=await page.evaluate(()=>({probe:beta4SpawnProbe,state:{tick:state?.tick,phase:state?.phase,session:state?.session,enemies:state?.enemies},errors:document.querySelector('#status')?.textContent}));
        fs.writeFileSync(join(out,'failure.json'),JSON.stringify({key,role,diagnostic},null,2));throw error;
      }
      const observed=await page.evaluate(()=>beta4SpawnProbe);
      assert.ok(observed.enemy.spawn_tick<=observed.gate.tick);
      assert.equal(observed.gate.x,observed.enemy.spawn_pos[0]);
      assert.equal(observed.gate.y,observed.enemy.spawn_pos[1]);
      assert.ok(observed.gate.tick-observed.enemy.spawn_tick<50);
      const file='live-spawn-'+key+'.png';
      await captureReplay(page,join(out,file));
      rows.push({...observed,file});console.log('PASS live spawn',key,observed.gate.tick);
    }
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'beta4-spawn-live.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real server birth metadata and visual role cues for six ordinary profiles');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
