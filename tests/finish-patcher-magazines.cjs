// Confirm both server reload deadlines and the visible pair of HUD timers.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/patcher-magazines';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try {
    const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
    const compact=process.env.SESSION_COMPACT_HUD==='1';
    const page=await browser.newPage({viewport:compact?{width:800,height:600}:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.addInitScript(compact=>{
      window.ampouleLabels={};
      const draw=CanvasRenderingContext2D.prototype.fillText;
      CanvasRenderingContext2D.prototype.fillText=function(s,x,y,...args){
        if(this.canvas.id==='gauges'){
          const slot=compact?(y===91&&x<this.canvas.clientWidth/2?(x<this.canvas.clientWidth/4?42:57):null):(x===406&&[42,57].includes(y)?y:null);
          if(slot!=null&&typeof state!=='undefined'&&state&&typeof me!=='undefined'&&me?.gauges?.slots===2){
            window.ampouleLabels[slot]={text:s,tick:state.tick};
          }
        }
        return draw.call(this,s,x,y,...args);
      };
    },compact);
    await page.goto(address+'?canvas');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').nth(7).click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===7);
    await page.evaluate(()=>{
      command('level',{player:me.id,talent:'patcher.wave.003',level:15,prepare:false});
      command('level',{player:me.id,talent:'patcher.wave.008',level:1,prepare:false});
    });
    await page.waitForFunction(()=>me.levels['patcher.wave.003']===15&&me.gauges.slots===2);
    await page.evaluate(()=>{fire=true;input();});
    const empty=await page.waitForFunction(()=>{
      const bars=me.gauges.bars;
      if(bars.length!==2||me.ammo!==0)return false;
      fire=false;
      input();
      return {tick:state.tick,ammo:me.ammo,bars};
    }).then(h=>h.jsonValue());
    const [first,second]=empty.bars.map(b=>b[1]);
    assert.ok(empty.tick<first&&first<second);
    const reloadedPending= page.waitForFunction(([first,second])=>{
      const bars=me.gauges.bars;
      return state.tick>=first&&state.tick<second&&me.ammo===30&&bars.length===1&&bars[0][1]===second&&
        {tick:state.tick,ammo:me.ammo,bars};
    },[first,second],{polling:10,timeout:6000}).then(h=>h.jsonValue());
    const drawn=await page.waitForFunction(()=>{
      const {42:first,57:second}=window.ampouleLabels;
      return me.ammo===0&&first?.text.includes('с')&&second?.text.includes('с')&&
        first.tick===second.tick&&{first,second};
    }).then(h=>h.jsonValue());
    await page.screenshot({path:join(out,'double-reload.png')});
    const reloaded=await reloadedPending;
    await page.waitForFunction(second=>state.tick>=second&&me.ammo===30&&!me.gauges.bars.length,second);
    const from=await page.evaluate(()=>{
      command('sandbox',{action:'reset'});
      return state.session;
    });
    await page.waitForFunction(from=>state.session>from&&me.ammo===30,from);
    await page.evaluate(()=>command('level',{player:me.id,talent:'patcher.wave.008',level:1,prepare:false}));
    await page.waitForFunction(()=>me.gauges.slots===2);
    await page.mouse.click(compact?500:800,compact?260:350);
    await page.waitForFunction(()=>me.ammo===29);
    await page.keyboard.press('KeyR');
    const manual=await page.waitForFunction(()=>me.ammo===30&&me.gauges.bars.length===1&&
      {tick:state.tick,ammo:me.ammo,bars:me.gauges.bars}).then(h=>h.jsonValue());
    // Physical right-button hold is a separate stock. Holding left too may
    // not drain its magazine or create ordinary needles.
    await page.mouse.move(compact?500:800,compact?260:350);
    await page.mouse.down({button:'right'});
    await page.mouse.down({button:'left'});
    const experiment=await page.waitForFunction(()=>me.gauges.experiment?.[0]<=27&&
      me.gauges.experiment[1]===30&&me.ammo===30&&state.field.needles.length>1&&
      state.field.needles.every(n=>n.experimental)&&{tick:state.tick,ammo:me.ammo,special:me.gauges.experiment})
      .then(h=>h.jsonValue());
    if(process.env.SESSION_CAPTURE_PATCHER_IMAGES==='1')await page.screenshot({path:join(out,'experiment-magazine.png')});
    await page.mouse.up({button:'right'});
    const normal=await page.waitForFunction(()=>me.ammo<30&&state.field.needles.some(n=>!n.experimental)&&
      {tick:state.tick,ammo:me.ammo,special:me.gauges.experiment}).then(h=>h.jsonValue());
    await page.mouse.up({button:'left'});
    assert.ok(normal.special[0]<=experiment.special[0]&&normal.special[0]>0);
    await page.waitForTimeout(300);
    assert.deepEqual(await page.evaluate(()=>me.gauges.experiment),normal.special,
      'ordinary shots and releasing RMB must not spend further experimental shots');
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'reload-hud.json'),JSON.stringify({compact,empty,drawn,reloaded,spareReady:second,manual,experiment,normal},null,2)+'\n');
    console.log('PASS Patcher: two painted timers, separate automatic refills and held RMB magazine');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
