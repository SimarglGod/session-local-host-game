// The shipped HUD must distinguish usable reserves from a pending refill.
// Observe real canvas text and server state from a real Patcher cast.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/reserve-hud';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]});
  let browser;
  try {
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch();
    const page=await browser.newPage({viewport:{width:1366,height:768},deviceScaleFactor:1.25});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.addInitScript(()=>{
      window.reserveLabels={};
      const draw=CanvasRenderingContext2D.prototype.fillText,clear=CanvasRenderingContext2D.prototype.clearRect;
      CanvasRenderingContext2D.prototype.clearRect=function(...args){
        if(this.canvas.id==='gauges')window.reserveLabels={};
        return clear.apply(this,args);
      };
      CanvasRenderingContext2D.prototype.fillText=function(s,x,y,...args){
        if(this.canvas.id==='gauges'&&[56,654].includes(x)){
          window.reserveLabels[x+'/'+y]=s;
        }
        return draw.call(this,s,x,y,...args);
      };
    });
    await page.goto(url+'?canvas');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').nth(7).click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===7);
    await page.evaluate(()=>{
      command('level',{player:me.id,talent:'patcher.wave.082',level:1,prepare:false});
      command('level',{player:me.id,talent:'patcher.wave.092',level:1,prepare:false});
      command('level',{player:me.id,talent:'patcher.wave.106',level:1,prepare:false});
    });
    await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===2&&me.gauges.shift_stock?.[0]===2&&me.levels['patcher.wave.106']===1);
    await page.waitForFunction(()=>reserveLabels['56/83']==='✓ Готово'&&reserveLabels['654/83']==='✓ Готово');
    // Wait for a valid historical state, then use an actual keyboard Shift.
    await page.waitForFunction(()=>state.tick>=4*config.hz+16);
    await page.keyboard.press('Shift');
    const shift=await page.waitForFunction(()=>me.gauges.shift_stock?.[0]===1&&me.gauges.shift[1]>state.tick&&
      reserveLabels['654/73']==='✓ Готово'&&reserveLabels['654/90']?.startsWith('+1 ')&&
      {tick:state.tick,stock:me.gauges.shift_stock,labels:{...reserveLabels},due:me.gauges.shift[1]})
      .then(h=>h.jsonValue());
    await page.mouse.click(830,350,{button:'right'});
    await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===1&&me.kit.active>state.tick&&reserveLabels['56/83']?.startsWith('● '));
    const alt=await page.waitForFunction(()=>me.kit.active<=state.tick&&me.gauges.alt_stock?.[0]===1&&
      me.gauges.alt[1]>state.tick&&reserveLabels['56/73']==='✓ Готово'&&reserveLabels['56/90']?.startsWith('+1 ')&&
      {tick:state.tick,stock:me.gauges.alt_stock,labels:{...reserveLabels},due:me.gauges.alt[1]},{},{timeout:20000})
      .then(h=>h.jsonValue());
    await page.screenshot({path:join(out,'reserve-ready.png')});
    await page.mouse.click(830,350,{button:'right'});
    const empty=await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===0&&me.kit.active>state.tick&&
      reserveLabels['56/83']?.startsWith('● ')&&{tick:state.tick,stock:me.gauges.alt_stock,labels:{...reserveLabels}}).then(h=>h.jsonValue());
    assert.equal(empty.stock[0],0);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'reserve-hud.json'),JSON.stringify({shift,alt,empty},null,2)+'\n');
    console.log('PASS actual reserves are ready while other charge recovers');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
