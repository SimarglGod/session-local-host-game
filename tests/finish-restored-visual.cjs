// Render actual combat snapshots exported by the restored-profile Rust test.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/restored';
const {cases,replay}=JSON.parse(fs.readFileSync(process.env.SESSION_RESTORED_REPLAY,'utf8'));
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try {
    const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.route('**/replay.json',r=>r.fulfill({json:replay}));
    await page.goto(address+'?replay');
    await page.waitForFunction(()=>state?.phase==='practice'&&G.render.mode==='webgl2'&&lastFrame>0);
    await page.evaluate(()=>{
      const r=G.render,original=r.spr;
      const colors={
        dsp_filter:'#86b6de',dsp_relay:'#9be7ff',dsp_amplifier_link:'#ffc66d',
        dsp_parasite:'#ff8ed4',scheduler_link:'#ffb74d',dsp_observer_ray:'#ffe0a6',
        techz_attached:'#ffb74d',singularity_pull:'#b294ff',spectral:'#c7a6ff',
        shield:'#76e3ff',bullet:'#ff365a',threat:'#ffb34e'
      };
      const near=(a,b)=>Math.abs(a-b)<0.02;
      window.visualPaint={};
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        const c=window.visualCase;
        if(c&&state?.replay_label===c.label&&state.tick===c.tick){
          const e=state.enemies.find(e=>e.art===c.key);
          const idx=config.roster.findIndex(t=>t.key===c.key);
          if(e&&sprite===G.atlas.sprites['et'+idx]&&near(x,e.x)&&near(y,e.y)&&alpha>0)
            visualPaint.body={x,y,w,alpha};
          let seen=false;
          if(color===r.col(colors[c.cue])&&alpha>0){
            if(c.cue==='bullet')seen=sprite===G.atlas.sprites.disc&&state.bullets.some(b=>b.kind==='hostile'&&near(b.x,x)&&near(b.y,y));
            else if(c.cue==='spectral')seen=sprite===G.atlas.sprites.ring&&state.enemies.some(b=>b.spectral&&near(b.x,x)&&near(b.y,y));
            else if(c.cue==='shield')seen=sprite===G.atlas.sprites.ring&&state.enemies.some(b=>b.protection.shield>0&&near(b.x,x)&&near(b.y,y));
            else if(c.cue==='threat')seen=sprite===G.atlas.sprites.ring&&state.threats.some(b=>b.active>state.tick&&near(b.x,x)&&near(b.y,y));
            else seen=state.field.lines.some(l=>l.kind===c.cue&&l.until>state.tick&&near(x,(l.start[0]+l.end[0])/2)&&near(y,(l.start[1]+l.end[1])/2));
          }
          if(seen)visualPaint.cue={kind:c.cue,x,y,w,h,alpha};
        }
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
    });
    const data={};
    for(let i=0;i<cases.length;i++){
      const c=cases[i];
      console.log('Restored visual:',c.label);
      await page.evaluate(c=>{window.visualCase=c;window.visualPaint={};},c);
      await page.selectOption('#frame',{index:i});
      try{
        await page.waitForFunction(()=>visualPaint.body&&visualPaint.cue,null,{timeout:15000});
      }catch(error){
        const diagnostic=await page.evaluate(()=>({tick:state.tick,label:state.replay_label,paint:visualPaint,
          enemies:state.enemies,lines:state.field.lines,bulletCount:state.bullets.length,threats:state.threats}));
        fs.writeFileSync(join(out,'failure.json'),JSON.stringify({case:c,diagnostic},null,2));
        throw error;
      }
      assert.ok(await page.evaluate(()=>me.gauges.cap>0&&me.ammo<=me.gauges.cap),'actual HUD magazine capacity');
      data[c.label]=await page.evaluate(()=>visualPaint);
      await page.screenshot({path:join(out,c.label+'.png')});
    }
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'restored-webgl.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS restored profiles: '+cases.length+' actual WebGL snapshots');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
