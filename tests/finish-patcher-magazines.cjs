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
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.addInitScript(()=>{
      window.ampouleLabels={};
      const draw=CanvasRenderingContext2D.prototype.fillText;
      CanvasRenderingContext2D.prototype.fillText=function(s,x,y,...args){
        if(this.canvas.id==='gauges'&&x===454&&[46,62].includes(y)){
          if(typeof state!=='undefined'&&state&&typeof me!=='undefined'&&me?.gauges?.slots===2){
            window.ampouleLabels[y]={text:s,tick:state.tick};
          }
        }
        return draw.call(this,s,x,y,...args);
      };
    });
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
      const {46:first,62:second}=window.ampouleLabels;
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
    await page.mouse.click(800,350);
    await page.waitForFunction(()=>me.ammo===29);
    await page.keyboard.press('KeyR');
    const manual=await page.waitForFunction(()=>me.ammo===30&&me.gauges.bars.length===1&&
      {tick:state.tick,ammo:me.ammo,bars:me.gauges.bars}).then(h=>h.jsonValue());
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'reload-hud.json'),JSON.stringify({empty,drawn,reloaded,spareReady:second,manual},null,2)+'\n');
    console.log('PASS Patcher: two painted timers and separate automatic refills');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
