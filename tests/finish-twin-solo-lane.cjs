// The announcement comes from the real live server, not a local guess.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/twin-solo-lane';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.goto(url);
    await page.selectOption('#mapChoice','twin');
    await page.waitForFunction(()=>state?.map_id==='twin');
    await page.selectOption('#modeChoice','campaign');
    await page.waitForFunction(()=>state?.mode==='campaign');
    await page.selectOption('#difficulty','1');
    await page.waitForFunction(()=>state?.run.difficulty===1);
    await page.locator('.slot').nth(1).click();
    await page.click('#ready');
    await page.waitForFunction(()=>me.ready);
    await page.evaluate(()=>{
      const previousUpdate=update;
      window.laneWitness=[];
      update=function(next){
        previousUpdate(next);
        if(next.phase==='practice'&&next.run.solo_lane){
          laneWitness.push({tick:next.tick,side:next.run.solo_lane.side,opens:next.run.solo_lane.opens_at,
            enemies:next.enemies.map(e=>({art:e.art,x:e.x,y:e.y})),critical:next.objectives.filter(o=>o.critical).length});
        }
      };
    });
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&state.run.solo_lane?.side===0&&
      document.getElementById('boss').textContent.includes('из северной аудитории через'),null,{timeout:15000});
    const before=await page.evaluate(()=>({tick:state.tick,text:$('boss').textContent,cue:state.run.solo_lane}));
    assert.ok(before.tick<before.cue.opens_at);
    assert.equal(before.cue.opens_at,512);
    await page.screenshot({path:join(out,'announced.png')});
    await page.waitForFunction(()=>state.tick>=state.run.solo_lane.opens_at&&state.enemies.length>0&&
      document.getElementById('boss').textContent.includes('Атака из северной аудитории · Врагов'),null,{timeout:30000});
    const after=await page.evaluate(()=>({tick:state.tick,text:$('boss').textContent,enemies:state.enemies,
      critical:state.objectives.filter(o=>o.critical),witness:laneWitness}));
    assert.equal(after.critical.length,2);
    assert.deepEqual(before.cue.point,[2240,520]);
    assert.ok(after.enemies.every(e=>Math.hypot(e.x-2240,e.y-520)<=140));
    assert.ok(after.witness.filter(w=>w.tick<w.opens).every(w=>w.enemies.length===0&&w.critical===2));
    assert.ok(after.witness.some(w=>w.tick<w.opens&&w.enemies.length===0));
    assert.ok(after.witness.some(w=>w.tick>=w.opens&&w.enemies.length>0));
    await page.screenshot({path:join(out,'attack.png')});
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'twin-solo-lane.json'),JSON.stringify({before,after},null,2)+'\n');
    console.log('PASS real Twin solo northern marked gate cue, travel countdown, first attack and both bases');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
