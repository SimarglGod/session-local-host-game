// Verify the actual Tab sheet and physical bindings against server levels.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/sheet';
const pusher=process.env.SESSION_PUSHER_SHEET==='1';
const shapes=process.env.SESSION_PUSHER_SHAPES==='1';
const echo=process.env.SESSION_PUSHER_ECHO==='1';
const finish=process.env.SESSION_PUSHER_FINISH==='1';
const slot=pusher||shapes||echo||finish?6:5;
fs.mkdirSync(out,{recursive:true});
(async()=>{
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
 const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
 const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
 try{
  const page=await browser.newPage({viewport:{width:1280,height:720}});
  const errors=[];
  page.on('pageerror',err=>errors.push(err.message));
  await page.goto(address+'?canvas&bench');
  await page.selectOption('#modeChoice','sandbox');
  await page.waitForFunction(()=>state?.mode==='sandbox');
  await page.locator('.slot').nth(slot).click();
  await page.click('#ready');
  await page.click('#start');
  await page.waitForFunction(()=>state.phase==='practice'&&state.tick>1);
  const keys=Array.from({length:finish?2:slot===6?3:44},(_,i)=>(slot===6?'pusher.wave.':'common.shop.')+String(i+(finish?12:echo?7:shapes?4:1)).padStart(3,'0'));
  assert.equal(await page.evaluate(()=>me.class),slot);
  for(const level of (shapes||finish?[1]:[1,7,1000])){
    const caps=finish?[1,1]:shapes?[1,1,1]:echo?[1,5,0]:[];
    const wanted=Object.fromEntries(keys.map((id,i)=>[id,{level:caps[i]?Math.min(level,caps[i]):level,cap:caps[i]||0}]));
    for(let i=0;i<keys.length;i+=4){
      const ids=keys.slice(i,i+4);
      await page.evaluate(({ids,wanted})=>{
        for(const talent of ids){
          const level=wanted[talent].level;
          if((me.levels[talent]||0)<level)command('level',{player:me.id,talent,level,prepare:false});
        }
      },{ids,wanted});
      await page.waitForFunction(({ids,wanted})=>ids.every(id=>me.levels[id]===wanted[id].level),{ids,wanted},{timeout:5000});
    }
    await page.keyboard.down('Tab');
    await page.waitForSelector('#controls .sheetRow');
    const data=await page.evaluate(()=>{
      const panel=$('controls');
      const rows=Array.from(panel.querySelectorAll('.sheetRow'),el=>{
        const id=el.dataset.talent,t=config.playable.find(t=>t.id===id);
        el.scrollIntoView({block:'center'});
        const rect=el.getBoundingClientRect();
        return {id,title:el.title,name:el.querySelector('b').textContent,level:me.levels[id],
          shown:el.querySelector('span').textContent,effect:el.lastChild.textContent,
          matches:t.name===el.querySelector('b').textContent&&t.effect===el.lastChild.textContent,
          visible:rect.top>=0&&rect.bottom<=innerHeight&&rect.width>0&&rect.height>0};
      });
      panel.scrollTop=0;
      return {guide:panel.querySelector('.sheetNotice').textContent,rows};
    });
    assert.match(data.guide,slot===6?/До разрыва · 8 попаданий/:/Q · Турель\s+V · Перенести\s+X · Демонтаж/);
    assert.deepEqual(data.rows.map(r=>r.id).sort(),keys);
    for(const row of data.rows){
      assert.ok(row.visible&&row.matches&&row.title.includes((slot===6?'За волны':'Магазин')+' · '+row.id)&&row.title.includes(row.effect),JSON.stringify(row));
      const m=wanted[row.id];
      assert.equal(row.level,m.level);
      assert.equal(row.shown,'Ур. '+m.level+(m.cap?' / '+m.cap:''));
      if(echo&&row.id!=='pusher.wave.007')assert.match(row.title,/Требуется Эхо/);
    }
    fs.writeFileSync(join(out,'tab-'+level+'.json'),JSON.stringify(data,null,2)+'\n');
    await page.screenshot({path:join(out,'tab-'+level+'.png')});
    await page.keyboard.up('Tab');
    console.log('PASS',data.rows.length,'rows at level',level);
  }
  if(slot===6){assert.deepEqual(errors,[]);return;}
  await page.evaluate(()=>{
    const keys=['W','A','S','D','E','R','Q','V','X','H','C'];
    localStorage.setItem('v2.bindings',JSON.stringify(Object.fromEntries(keys.map(k=>['Key'+k,'Key'+({Q:'Z',V:'Y'}[k]||k)]))));
  });
  await page.reload();
  await page.waitForFunction(()=>state?.phase==='practice'&&me?.class===5);
  await page.keyboard.down('Tab');
  await page.waitForSelector('#controls .sheetNotice');
  assert.match(await page.textContent('#controls .sheetNotice'),/Z · Турель\s+Y · Перенести/);
  assert.deepEqual(errors,[]);
  console.log('PASS custom bindings after reload');
 }finally{await browser.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
