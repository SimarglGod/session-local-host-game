// Live lobby, keyboard controls and reflow against the packaged server.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta5-ui';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
    const errors=[];
    async function joinRoom(i){
      const p=await browser.newPage({viewport:{width:960,height:620}});
      p.setDefaultTimeout(15000);
      p.on('pageerror',err=>errors.push(err.message));
      p.on('console',m=>{if(m.type()==='error')errors.push(m.text());});
      p.on('response',r=>{if(r.status()>=400)errors.push([r.status(),new URL(r.url()).pathname]);});
      await p.goto(url+'?canvas&v=b5ui');
      await p.waitForSelector('.slot');
      assert.equal(await p.locator('.slot').count(),8);
      assert.equal(await p.isDisabled('#ready'),true);
      await p.locator('.slot').nth(i).click();
      await p.waitForFunction(i=>me.class===i,i);
      await p.waitForSelector('#guide kbd');
      return p;
    }
    const p=await joinRoom(2);
    await p.selectOption('#modeChoice','campaign');
    await p.waitForFunction(()=>state.mode==='campaign');
    for(const i of [0,7]){
      const other=await joinRoom(i);
      assert.equal(await other.isVisible('#start'),false);
      assert.equal(await other.isDisabled('#mapChoice'),true);
      await other.click('#ready');
      await other.waitForFunction(()=>me.ready);
    }
    await p.waitForFunction(()=>$('ready-count').textContent==='Готовы 2 из 3');
    assert.equal(await p.isDisabled('#start'),true);
    assert.ok(await p.locator('.slot').first().isDisabled());
    for(const [width,height] of [[390,844],[960,620],[1366,768]]){
      await p.setViewportSize({width,height});
      const layout=await p.evaluate(()=>({width:document.documentElement.scrollWidth,
        bottom:$('start').getBoundingClientRect().bottom,guide:$('guide').getBoundingClientRect().bottom}));
      assert.ok(layout.width<=width&& (width<900||Math.max(layout.bottom,layout.guide)<=height),JSON.stringify(layout));
      await p.screenshot({path:join(out,'lobby-'+width+'.png'),fullPage:true});
    }
    await p.click('#ready');
    await p.waitForFunction(()=>!$('start').disabled);
    await p.selectOption('#mapChoice','twin');
    await p.waitForFunction(()=>state.map_id==='twin'&&state.players.every(x=>!x.ready));
    assert.equal(await p.isDisabled('#start'),true);
    assert.equal(await p.textContent('#ready-count'),'Готовы 0 из 3');
    await p.click('#release');
    await p.waitForFunction(()=>me.class==null);
    assert.equal(await p.isDisabled('#ready'),true);
    assert.deepEqual(errors,[]);
    console.log('PASS three live players, role controls, occupied classes, responsive lobby, map reset, release, HTTP and console');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
