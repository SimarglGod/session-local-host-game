// Run against the unpacked Windows build or a Linux release binary and the checkout.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {join,resolve}=require('node:path');

const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/finish-exam-lab';
fs.mkdirSync(out,{recursive:true});

(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const [stdout]=await once(server.stdout,'data');
    browser=await chromium.launch();
    const page=await browser.newPage({viewport:{width:1280,height:720}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.goto(String(stdout).trim().split(' ').pop()+'?canvas');
    await page.selectOption('#modeChoice','campaign');
    await page.waitForFunction(()=>state?.mode==='campaign'&&$('mission').textContent.includes('36 волнах'));
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state.phase==='practice'&&state.tick>1);
    assert.match(await page.title(),/клиент 2\.1\.3 · сервер 2\.1\.3/);
    await page.keyboard.press('F2');
    await page.click('#lab summary');
    await page.selectOption('[name=enemy]','chistoe_zlo');
    assert.equal(await page.locator('[name=phase] option').count(),8);
    assert.equal(await page.locator('[name=attack] option').count(),21);
    await page.selectOption('[name=phase]','7');
    await page.selectOption('[name=enemy]','shizik');
    assert.equal(await page.inputValue('[name=phase]'),'0');
    assert.equal(await page.locator('[name=phase] option').count(),3);
    await page.selectOption('[name=enemy]','chistoe_zlo');
    await page.selectOption('[name=phase]','7');
    await page.selectOption('[name=attack]','19');
    await page.check('[name=trace]');
    await page.screenshot({path:join(out,'exam-phase-viii.png')});
    const reports=[];
    for(const button of ['#runCase','#repeatCase']){
      const old=await page.evaluate(()=>state.session);
      await page.click(button);
      await page.waitForFunction(s=>state.session!==s&&state.tick>=2&&state.enemies.some(e=>e.art==='chistoe_zlo'),old);
      await page.keyboard.press('F2');
      const [download]=await Promise.all([page.waitForEvent('download'),page.click('#saveCase')]);
      const report=JSON.parse(fs.readFileSync(await download.path()));
      assert.equal(report.scenario.phase,7);
      assert.equal(report.scenario.attack,19);
      const cast=report.events.filter(e=>e.kind==='exam_cast');
      assert.equal(cast.length,1);
      assert.equal(cast[0].target,19);
      assert.equal(cast[0].tick,1);
      reports.push(cast[0]);
    }
    assert.deepEqual(reports[0],reports[1]);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'exam-phase-viii.json'),JSON.stringify(reports,null,2)+'\n');
    console.log('PASS campaign 36 waves; F2 exam phase VIII, attack 20, and deterministic replay');
  }finally{
    if(browser) await browser.close();
    server.kill();
  }
})().catch(err=>{console.error(err);process.exitCode=1;});
