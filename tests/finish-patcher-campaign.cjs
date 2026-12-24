// End-to-end acceptance through actual physical mouse and keyboard events in
// a normal solo Campaign. Record real input frames and authoritative state;
// no Lab grants, direct player edits, or injected game commands.
const { chromium } = require('playwright');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { join, resolve } = require('node:path');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const out = process.env.SESSION_QA_OUTPUT || 'tests/_browser/patcher-campaign';
// Capturing can block rendering/input while the authoritative clock runs;
// do not spend the finite clip waiting on PNG encoding in ordinary CI.
const liveImages=process.env.SESSION_CAPTURE_PATCHER_IMAGES==='1';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try {
    const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({
      executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']
    });
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const frames=[],errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    page.on('websocket',socket=>socket.on('framesent',frame=>{
      try{
        const data=JSON.parse(frame.payload.toString());
        if(data.command?.op==='input')frames.push(data.command);
      }catch{}
    }));
    await page.addInitScript(()=>{
      window.patcherLabels=[];
      const draw=CanvasRenderingContext2D.prototype.fillText,clear=CanvasRenderingContext2D.prototype.clearRect;
      CanvasRenderingContext2D.prototype.clearRect=function(...args){
        if(this.canvas.id==='gauges')window.patcherLabels=[];
        return clear.apply(this,args);
      };
      CanvasRenderingContext2D.prototype.fillText=function(s,x,y,...args){
        if(this.canvas.id==='gauges')window.patcherLabels.push(String(s));
        return draw.call(this,s,x,y,...args);
      };
    });
    // Functional input/reload checks must not depend on a software WebGL
    // compositor keeping up with a 64 Hz server. Real WebGL images are an
    // explicit local option; CI uses the shipped Canvas2D fallback and a 20
    // FPS cap, with unchanged server clock and genuine mouse/keyboard events.
    await page.goto(address+(liveImages?'?bench':'?canvas&bench'));
    if(!liveImages){
      await page.locator('#display > summary').click();
      await page.selectOption('#fpsLimit','20');
      await page.selectOption('#sceneScale','0.5');
      await page.keyboard.press('Escape');
    }
    await page.selectOption('#mapChoice','campus');
    await page.selectOption('#modeChoice','campaign');
    await page.waitForFunction(()=>state?.mode==='campaign');
    await page.selectOption('#difficulty','1');
    await page.waitForFunction(()=>state?.run?.difficulty===1);
    await page.locator('.slot').nth(7).click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===7&&state.mode==='campaign');
    await page.evaluate(()=>{
      window.patcherWitness=()=>({
        tick:state.tick,wave:state.wave,mode:state.mode,phase:state.phase,ammo:me.ammo,reload:me.reload,
        special:me.gauges.experiment.slice(),held:!!me.gauges.experiment_held,activation:me.kit.active,cd:me.secondary_until,
        needles:state.field.needles.filter(n=>n.owner===me.id).map(n=>({id:n.id,experimental:n.experimental,x:n.x,y:n.y})),
        labels:window.patcherLabels.slice(),hint:document.querySelector('#hint').textContent
      });
    });
    const capture=()=>page.evaluate(()=>window.patcherWitness());
    const waitShot=()=>page.waitForFunction(()=>me.ammo<=27&&state.field.needles.some(n=>n.owner===me.id&&!n.experimental));
    await page.mouse.move(900,384);
    const start=await capture();
    assert.equal(start.ammo,30);
    assert.deepEqual(start.special,[0,30]);
    await page.mouse.down({button:'left'});
    await waitShot();
    const normal=await capture();
    assert.equal(normal.held,false);
    if(liveImages)await page.screenshot({path:join(out,'01-ordinary-live.png')});
    await page.mouse.up({button:'left'});
    await page.waitForTimeout(150);
    const primaryBefore=await capture();
    // Two physical buttons held: no ordinary magazine use and only special
    // needle creation. Await multiple independent shots, not activation.
    await page.mouse.down({button:'right'});
    await page.mouse.down({button:'left'});
    const bothHandle=await page.waitForFunction(before=>me.gauges.experiment_held&&me.gauges.experiment[0]<=25&&
      me.gauges.experiment[0]>0&&me.ammo===before&&state.field.needles.some(n=>n.owner===me.id&&n.experimental)&&
      window.patcherLabels.includes('ПКМ · Эксперимент')&&window.patcherLabels.includes('✓ Заряжена')&&window.patcherWitness(),
      primaryBefore.ammo,{polling:20});
    const both=await bothHandle.jsonValue();
    await bothHandle.dispose();
    assert.equal(both.ammo,primaryBefore.ammo);
    assert.ok(both.special[0]<27);
    assert.ok(both.needles.some(n=>n.experimental));
    assert.ok(both.needles.filter(n=>n.id>Math.max(...primaryBefore.needles.map(n=>n.id),0)).every(n=>n.experimental));
    if(liveImages)await page.screenshot({path:join(out,'02-rmb-and-lmb-live.png')});
    // R affects only normal magazine; held RMB continues firing.
    await page.keyboard.press('KeyR');
    const loadHandle=await page.waitForFunction(()=>me.reload>0&&me.gauges.experiment_held&&me.gauges.experiment[0]>0&&window.patcherWitness(),null,{polling:20});
    const loading=await loadHandle.jsonValue();
    await loadHandle.dispose();
    // Observe at least one actual experimental shot while the ordinary
    // reload is running. Then release before the finite special clip has
    // emptied; waiting for the entire reload while holding both buttons
    // legitimately exhausted it on software-rendered Windows runners.
    const reloadHandle=await page.waitForFunction(before=>me.gauges.experiment_held&&me.reload>0&&
      me.gauges.experiment[0]<before&&me.gauges.experiment[0]>0&&window.patcherWitness(),loading.special[0],{polling:20});
    // The returned object is the same authoritative frame that satisfied
    // the predicate. Release immediately (before reading its immutable
    // values); a second capture after the wait can observe a later tick.
    await page.mouse.up({button:'left'});
    await page.mouse.up({button:'right'});
    const whileReloading=await reloadHandle.jsonValue();
    await reloadHandle.dispose();
    assert.ok(whileReloading.reload>0&&whileReloading.special[0]<loading.special[0], JSON.stringify({loading,whileReloading}));
    await page.waitForFunction(()=>!me.gauges.experiment_held&&window.patcherLabels.includes('ЛКМ · Обычные'),null,{polling:20});
    const released=await capture();
    assert.ok(released.special[0]>0,JSON.stringify({both,loading,whileReloading,released}));
    await page.waitForFunction(()=>me.ammo===30&&me.reload===0,null,{polling:20});
    const reloaded=await capture();
    assert.deepEqual(reloaded.special,released.special,'ordinary reload must leave stored experimental rounds unchanged');
    const saved=reloaded;
    assert.ok(saved.special[0]>0);
    // Let the old timed activation end with unused rounds in the clip.
    await page.waitForFunction(t=>state.tick>t+8&&state.phase==='practice'&&window.patcherLabels.includes('✓ Заряжена'),saved.activation,{timeout:15000});
    const expired=await capture();
    assert.deepEqual(expired.special,saved.special,'timed effect must not discard the clip');
    assert.equal(expired.ammo,30);
    await page.mouse.down({button:'left'});
    await page.waitForFunction(()=>me.ammo<30&&state.field.needles.some(n=>n.owner===me.id&&!n.experimental));
    const returned=await capture();
    assert.deepEqual(returned.special,expired.special);
    if(liveImages)await page.screenshot({path:join(out,'03-lmb-after-timer-live.png')});
    await page.mouse.up({button:'left'});
    await page.waitForTimeout(150);
    const resumedBefore=await capture();
    await page.mouse.down({button:'right'});
    await page.waitForFunction(before=>me.gauges.experiment_held&&me.gauges.experiment[0]<before&&state.field.needles.some(n=>n.owner===me.id&&n.experimental),resumedBefore.special[0]);
    const resumed=await capture();
    assert.equal(resumed.ammo,resumedBefore.ammo);
    assert.equal(resumed.cd,both.cd,'resume spends stored rounds without recasting');
    assert.ok(resumed.tick>saved.activation);
    if(liveImages)await page.screenshot({path:join(out,'04-rmb-resume-after-timer.png')});
    await page.waitForTimeout(180);
    await page.mouse.up({button:'right'});
    assert.ok(frames.filter(f=>f.secondary&&!f.fire).length>=4,'real RMB only frames');
    assert.ok(frames.filter(f=>f.secondary&&f.fire).length>=4,'real both-held frames');
    assert.ok(frames.filter(f=>!f.secondary&&f.fire).length>=4,'real LMB only frames');
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'actual-campaign.json'),JSON.stringify({
      start,normal,primaryBefore,both,loading,whileReloading,released,reloaded,saved,expired,returned,resumedBefore,resumed,frames
    },null,2)+'\n');
    console.log('PASS actual campaign: RMB/ LMB separate, mutual exclusion, normal reload, stored experimental rounds survive timer and resume');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
