// Q in practice shows the selected dose probability, healing and direct damage.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/patcher-dose';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try {
    const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
    const page=await browser.newPage({viewport:{width:1280,height:720}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.goto(address+'?canvas');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').nth(7).click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===7);
    await page.keyboard.down('KeyQ');
    const cases=[
      {set:null,formula:[1,1,0],shown:'Доза ×1 · Лечение 4 HP'},
      {set:['patcher.wave.049',1],formula:[1,2,20],shown:'20% на ×2 · Лечение 8 HP'},
      {set:['patcher.wave.050',1],formula:[2,4,20],shown:'20% на ×4 · Лечение 16 HP'},
      {set:['patcher.boss.003',1],formula:[6,12,20],shown:'20% на ×12 · Лечение 48 HP'},
      {set:['patcher.wave.049',5],formula:[6,12,100],shown:'Доза ×12 · Лечение 48 HP'},
    ];
    const proof=[];
    for(const c of cases){
      if(c.set){
        await page.evaluate(([talent,level])=>command('level',{player:me.id,talent,level,prepare:false}),c.set);
      }
      const handle=await page.waitForFunction(({formula,shown})=>{
        const text=document.querySelector('#controls .sheetNotice')?.textContent;
        return me.kit.formula?.every((n,i)=>n===formula[i])&&text?.includes(shown)&&
          text.includes('Урон шприца 9')&&{tick:state.tick,formula:me.kit.formula,text};
      },c);
      proof.push(await handle.jsonValue());
      await handle.dispose();
    }
    await page.screenshot({path:join(out,'dose-q.png')});
    await page.keyboard.up('KeyQ');
    await page.keyboard.down('Tab');
    const rows=await page.evaluate(()=>[...document.querySelectorAll('#controls .sheetRow')].map(e=>[e.dataset.talent,e.title,e.querySelector('span').textContent]));
    assert.deepEqual(rows.map(r=>r[0]).sort(),['patcher.boss.003','patcher.wave.049','patcher.wave.050']);
    assert.ok(rows.some(r=>r[0]==='patcher.wave.049'&&r[2]==='Ур. 5 / 5'));
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'dose-q.json'),JSON.stringify({proof,rows},null,2)+'\n');
    console.log('PASS Patcher Q: base, chance, concentrate, perfect formula, guaranteed dose twelve');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
