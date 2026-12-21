// Confirm a live server snapshot exposes suppression in the rendered HUD.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/syserror';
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
    await page.goto(address+'?canvas');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===0);
    const prev=await page.evaluate(()=>{
      command('scenario',{case:{map:'campus',count:1,enemy:'syserror',point:[me.x+350,me.y],
        wave:1,seed:211,difficulty:1,attack:0}});
      return state.session;
    });
    const warning=await page.waitForFunction(prev=>{
      const threat=state.threats[0];
      if(state.session===prev||!threat||state.tick>=threat.active)return false;
      return {tick:state.tick,active:threat.active,hp:me.hp,developer:state.objectives[0].hp};
    },prev).then(h=>h.jsonValue());
    const hit=await page.waitForFunction(()=>{
      const hint=document.querySelector('#hint').textContent;
      if(!hint.includes('ПКМ и Shift заблокированы')||me.stats.suppressed_until<=state.tick)return false;
      return {tick:state.tick,until:me.stats.suppressed_until,hp:me.hp,
        developer:state.objectives[0].hp,hint};
    }).then(h=>h.jsonValue());
    assert.equal(hit.developer,warning.developer);
    assert.ok(warning.tick<warning.active&&hit.tick>=warning.active&&hit.hp<warning.hp);
    await page.screenshot({path:join(out,'suppressed-hud.png')});
    await page.waitForFunction(t=>state.tick>=t&&!document.querySelector('#hint').textContent
      .includes('ПКМ и Shift заблокированы'),hit.until);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'syserror-hud.json'),JSON.stringify({warning,hit,cleared:true},null,2)+'\n');
    console.log('PASS Syserror: rendered warning, server suppression, HUD clears');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
