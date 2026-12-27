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
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
    const compact=process.env.SESSION_COMPACT_HUD==='1';
    const page=await browser.newPage({viewport:compact?{width:800,height:600}:{width:1366,height:768},deviceScaleFactor:1.25});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.addInitScript(compact=>{
      window.reserveLabels={};window.reserveRails=[];
      const draw=CanvasRenderingContext2D.prototype.fillText,clear=CanvasRenderingContext2D.prototype.clearRect,round=CanvasRenderingContext2D.prototype.roundRect;
      CanvasRenderingContext2D.prototype.roundRect=function(x,y,w,h,...args){if(compact&&this.canvas.id==='gauges'&&y===33&&h===3)reserveRails.push({x,w,color:this.fillStyle});return round.call(this,x,y,w,h,...args);};
      CanvasRenderingContext2D.prototype.clearRect=function(...args){
        if(this.canvas.id==='gauges'){window.reserveLabels={};window.reserveRails=[];}
        return clear.apply(this,args);
      };
      CanvasRenderingContext2D.prototype.fillText=function(s,x,y,...args){
        if(this.canvas.id==='gauges'){
          if(compact){
            const key=x<this.canvas.clientWidth/2?56:654;
            if(y===16&&this.textAlign==='right'){reserveLabels[key+'/83']=s;reserveLabels[key+'/73']=s;}
            if(y===29)reserveLabels[key+'/90']=s;
          }else if([56,654].includes(x))reserveLabels[x+'/'+y]=s;
        }
        return draw.call(this,s,x,y,...args);
      };
    },compact);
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
      // Large legal sandbox volley spends each magazine in one actual click.
      command('level',{player:me.id,talent:'patcher.wave.003',level:15,prepare:false});
    });
    await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===2&&me.gauges.shift_stock?.[0]===2&&me.levels['patcher.wave.106']===1&&me.levels['patcher.wave.003']===15);
    await page.waitForFunction(()=>reserveLabels['56/83']==='✓ Готово'&&reserveLabels['654/83']==='✓ Готово');
    // Wait for a valid historical state, then use an actual keyboard Shift.
    await page.waitForFunction(()=>state.tick>=4*config.hz+16);
    await page.keyboard.press('Shift');
    const shift=await page.waitForFunction(()=>me.gauges.shift_stock?.[0]===1&&me.gauges.shift[1]>state.tick&&
      reserveLabels['654/73']==='✓ Готово'&&reserveLabels['654/90']?.startsWith('+1 ')&&
      {tick:state.tick,stock:me.gauges.shift_stock,labels:{...reserveLabels},rails:[...reserveRails],due:me.gauges.shift[1],bars:me.gauges.shift_bars})
      .then(h=>h.jsonValue());
    await page.mouse.click(compact?500:830,compact?260:350,{button:'right'});
    await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===1&&me.kit.active>state.tick&&reserveLabels['56/83']?.startsWith('● '));
    const alt=await page.waitForFunction(()=>me.kit.active<=state.tick&&me.gauges.alt_stock?.[0]===1&&
      me.gauges.alt[1]>state.tick&&reserveLabels['56/73']==='✓ Готово'&&reserveLabels['56/90']?.startsWith('+1 ')&&
      {tick:state.tick,stock:me.gauges.alt_stock,labels:{...reserveLabels},rails:[...reserveRails],due:me.gauges.alt[1],bars:me.gauges.alt_bars},{},{timeout:20000})
      .then(h=>h.jsonValue());
    await page.screenshot({path:join(out,'reserve-ready.png')});
    await page.mouse.click(compact?500:830,compact?260:350,{button:'right'});
    const empty=await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===0&&me.kit.active>state.tick&&
      reserveLabels['56/83']?.startsWith('● ')&&{tick:state.tick,stock:me.gauges.alt_stock,labels:{...reserveLabels},rails:[...reserveRails],bars:me.gauges.alt_bars}).then(h=>h.jsonValue());
    if(compact){
      for(const row of [shift,alt,empty])assert.equal(new Set(row.rails.map(r=>r.x)).size,4,'two independent rails for each ability');
    }
    assert.equal(empty.stock[0],0);
    assert.equal(shift.bars.length,1);assert.equal(shift.bars[0][1],shift.due);
    assert.equal(alt.bars.length,1);assert.equal(alt.bars[0][1],alt.due);
    assert.equal(empty.bars.length,2);
    assert.deepEqual(empty.bars[0],alt.bars[0]);
    assert.ok(empty.bars[1][0]>empty.bars[0][0]&&empty.bars[1][1]>empty.bars[0][1]);
    const refill=await page.waitForFunction(()=>me.gauges.alt_stock?.[0]===1&&me.gauges.alt_bars?.length===1&&
      {tick:state.tick,stock:me.gauges.alt_stock,bars:me.gauges.alt_bars}).then(h=>h.jsonValue());
    assert.deepEqual(refill.bars[0],empty.bars[1]);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'reserve-hud.json'),JSON.stringify({compact,shift,alt,empty,refill},null,2)+'\n');
    console.log('PASS actual reserves are ready while other charge recovers');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
