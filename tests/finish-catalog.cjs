// The in-game Tab view must retain names, descriptions, conditions and levels
// after scrolling, even with every available improvement for one class.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/catalog';
fs.mkdirSync(out,{recursive:true});
async function check(browser,i){
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
 const errors=[];
 let page,ally;
 try{
  const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
  page=await browser.newPage({viewport:{width:1366,height:768}});
  page.setDefaultTimeout(10000);
  page.on('pageerror',err=>errors.push(err.message));
  await page.goto(address+'?canvas');
  await page.selectOption('#modeChoice','sandbox');
  await page.waitForFunction(()=>state?.mode==='sandbox');
  await page.locator('.slot').nth(i).click();
  if(i===5){
    ally=await browser.newPage();
    await ally.goto(address+'?canvas');
    await ally.locator('.slot').first().click();
    await ally.click('#ready');
  }
  await page.click('#ready');
  await page.click('#start');
  await page.waitForFunction(()=>state?.phase==='practice'&&me?.id);
  await page.evaluate(()=>command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}}));
  await page.waitForFunction(()=>state.phase==='practice'&&!state.enemies.length);
  const cards=await page.evaluate(i=>config.playable.filter(t=>t.scope===config.classes[i]||(i===5&&t.scope==='common')),i);
  const rows={};
  // This is a text check, with all class talents active simultaneously.
  const rank=(t,round)=>round===1?1:t.max||(t.source==='shop'?1000:7);
  for(const round of [1,2]){
    if(round===2&&i===3){
      // Unlimited plasma excludes further levels of saturation. Verify
      // rejection, then start a legal independent build in catalog order.
      const tick=await page.evaluate(()=>{
        command('level',{player:me.id,talent:'orchestrator.wave.051',level:7,prepare:true});
        return state.tick;
      });
      await page.waitForFunction(t=>state.tick>t+15,tick);
      assert.equal(await page.evaluate(()=>me.levels['orchestrator.wave.051']),1);
      const old=await page.evaluate(()=>{
        command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}});
        return state.session;
      });
      await page.waitForFunction(s=>state.session!==s&&state.phase==='practice',old);
    }
    for(let n=0;n<cards.length;n+=6){
      const ids=cards.slice(n,n+6).map(t=>[t.id,rank(t,round)]);
      const old=await page.evaluate(ids=>{
        for(const [talent,level] of ids)if((me.levels[talent]||0)<level)command('level',{player:me.id,talent,level,prepare:true});
        return state.tick;
      },ids);
      await page.waitForFunction(({ids,old})=>state.tick>old+12||ids.every(([k,v])=>me.levels[k]===v),{ids,old});
    }
    await page.keyboard.down('Tab');
    await page.waitForSelector('#controls .sheetRow');
    const result=await page.evaluate(cards=>{
      const panel=$('controls');
      const map=new Map([...panel.querySelectorAll('.sheetRow')].map(e=>[e.dataset.talent,e]));
      const seen={};
      for(const t of cards){
        const el=map.get(t.id);
        if(!el)continue;
        el.scrollIntoView({block:'center'});
        const rect=el.getBoundingClientRect();
        const level=me.levels[t.id];
        const shown=el.querySelector('span').textContent;
        const valid=el.querySelector('b').textContent===t.name&&el.lastChild.textContent===t.effect&&
          shown==='Ур. '+level+(t.max?' / '+t.max:'')&&el.title.includes(t.id)&&el.title.includes(t.effect)&&
          (!t.requires||el.title.includes(t.requires))&&rect.top>=0&&rect.bottom<=innerHeight&&rect.height>0;
        seen[t.id]={level,shown,valid};
      }
      return seen;
    },cards);
    await page.keyboard.up('Tab');
    for(const t of cards){
      const sample=result[t.id];
      (rows[t.id]??=[]).push(sample||null);
      if(!sample?.valid||sample.level!==(rank(t,round)))errors.push(t.id+' '+JSON.stringify(sample));
    }
  }
  fs.writeFileSync(join(out,'tab-class-'+i+'.json'),JSON.stringify(rows,null,2)+'\n');
  console.log(i,cards.length,'errors',errors.length,errors.slice(0,6));
  return {count:cards.length,errors};
 }finally{await page?.close();await ally?.close();server.kill();}
}
(async()=>{
 const browser=await chromium.launch();
 try{
   let total=0,errors=[];
   for(let i=0;i<8;i++){const r=await check(browser,i);total+=r.count;errors.push(...r.errors);}
   assert.equal(total,1044);
   assert.deepEqual(errors,[]);
   console.log('PASS 1044 rows, first and upper levels');
 }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
