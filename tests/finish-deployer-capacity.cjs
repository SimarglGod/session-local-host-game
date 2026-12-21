// Confirm a real deployment decrements the enlarged HUD capacity and recharges it.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/deployer-capacity';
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
      window.deployerPaint={};
      const paint=CanvasRenderingContext2D.prototype.fillText;
      CanvasRenderingContext2D.prototype.fillText=function(s,...rest){
        if(this.canvas.id==='gauges'&&typeof state!=='undefined'&&typeof me!=='undefined'&&me?.class===5){
          if(s.startsWith('Места '))deployerPaint.slots={text:s,tick:state.tick};
          if(s.startsWith('Заряды '))deployerPaint.stock={text:s,tick:state.tick};
        }
        return paint.call(this,s,...rest);
      };
    });
    await page.goto(address+'?canvas');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').nth(5).click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===5);
    const prev=await page.evaluate(()=>{
      command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}});
      return state.session;
    });
    await page.waitForFunction(prev=>state.session!==prev&&deployerPaint.slots?.text.includes('0/8')&&
      deployerPaint.stock?.text==='Заряды 3 / 3',prev);
    await page.evaluate(()=>{
      for(const talent of ['deployer.wave.101','deployer.wave.104']){
        command('level',{player:me.id,talent,level:1,prepare:false});
      }
    });
    await page.waitForFunction(()=>me.kit.slots===14&&deployerPaint.slots?.text.includes('0/14')&&
      deployerPaint.stock?.text==='Заряды 6 / 6');
    await page.mouse.click(830,386);
    const spent=await page.waitForFunction(()=>{
      const bars=me.gauges.bars;
      const units=state.field.units.filter(u=>u.owner===me.id&&u.turret);
      if(units.length!==1||bars.length!==1||deployerPaint.stock?.text!=='Заряды 5 / 6'||
        !deployerPaint.slots?.text.includes('1/14'))return false;
      return {tick:state.tick,until:bars[0][1],start:bars[0][0],hp:units[0].max_hp,paint:deployerPaint};
    }).then(h=>h.jsonValue());
    assert.equal(spent.hp,105);
    assert.equal(spent.until-spent.start,1707);
    await page.screenshot({path:join(out,'deployer-capacity.png')});
    const restored=await page.waitForFunction(until=>state.tick>=until&&!me.gauges.bars.length&&
      deployerPaint.stock?.text==='Заряды 6 / 6'&&{tick:state.tick,paint:deployerPaint},spent.until,{timeout:45000}).then(h=>h.jsonValue());
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'deployer-capacity-hud.json'),JSON.stringify({spent,restored},null,2)+'\n');
    console.log('PASS Deployer HUD: visible capacity, actual turret, matching refill');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
