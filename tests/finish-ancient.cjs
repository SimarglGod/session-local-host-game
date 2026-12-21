// Confirm a genuine WebGL cue, stationary server charge and both salvo rings.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/ancient';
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
    await page.goto(address);
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===0);
    const prev=await page.evaluate(()=>{
      const {render:r,atlas:a}=G,draw=r.spr;
      window.ancientCues=[];
      r.spr=function(sprite,x,y,w,h,angle,ink,...rest){
        if(sprite===a.sprites.ring&&ink===r.col('#8feac8')&&window.ancientCues.at(-1)!==state.tick){
          window.ancientCues.push(state.tick);
        }
        return draw.call(this,sprite,x,y,w,h,angle,ink,...rest);
      };
      command('scenario',{case:{map:'campus',count:1,enemy:'ancient',point:[me.x+240,me.y],
        wave:1,seed:211,difficulty:1,attack:0}});
      return state.session;
    });
    const warning=await page.waitForFunction(prev=>{
      const e=state.enemies[0], t=state.threats[0];
      if(state.session===prev||!t||state.tick>=t.active||!ancientCues.length)return false;
      return {x:e.x,y:e.y,id:e.id,tick:state.tick,impact:t.active,hp:me.hp,mode:G.render.mode};
    },prev).then(h=>h.jsonValue());
    assert.equal(warning.mode,'webgl2');
    await page.evaluate(w=>{
      window.ancientFrames=[];
      const timer=setInterval(()=>{
        if(state.tick>w.impact+30){clearInterval(timer);return;}
        if(state.tick<w.impact-4||ancientFrames.at(-1)?.tick===state.tick)return;
        ancientFrames.push({tick:state.tick,hp:me.hp,shots:state.bullets.length,
          speeds:state.bullets.map(b=>Math.round(Math.hypot(b.vx,b.vy))).sort((a,b)=>a-b)});
      },5);
    },warning);
    const seen=page.waitForFunction(w=>{
      const shots=state.bullets.filter(b=>b.kind==='hostile');
      if(state.tick<w.impact||shots.length!==17)return false;
      const e=state.enemies.find(e=>e.id===w.id);
      return {x:e.x,y:e.y,tick:state.tick,hp:me.hp,
        speeds:shots.map(b=>Math.round(Math.hypot(b.vx,b.vy))).sort((a,b)=>a-b),painted:ancientCues.length};
    },warning,{polling:10,timeout:8500}).then(h=>h.jsonValue()).catch(async err=>{
      throw new Error(JSON.stringify(await page.evaluate(()=>ancientFrames)),{cause:err});
    });
    const [salvo]=await Promise.all([seen,page.screenshot({path:join(out,'ancient-charge.png')})]);
    assert.deepEqual(salvo.speeds,[...Array(8).fill(205),...Array(9).fill(285)]);
    assert.ok(salvo.painted>=2&&salvo.hp<warning.hp);
    await page.screenshot({path:join(out,'ancient-salvo.png')});
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'ancient-webgl.json'),JSON.stringify({warning,salvo},null,2)+'\n');
    console.log('PASS Ancient: WebGL charge cue and both server rings');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
