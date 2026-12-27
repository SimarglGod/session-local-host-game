// Controlled actual engine terminal frames and one real live siege. No
// invented match result, source profile, score or damage in the client.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const fs=require('node:fs'),assert=require('node:assert/strict');
const {captureReplay}=require('./capture-replay.cjs');
const out=resolve(process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-debrief');
fs.mkdirSync(out,{recursive:true});
const dir=fs.mkdtempSync(join(out,'measurement-')),log=join(dir,'live-bench.jsonl');
const cases=JSON.parse(fs.readFileSync(process.env.SESSION_DEBRIEF_CASES,'utf8'));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true,env:{...process.env,SESSION_TELEMETRY_DIR:dir}});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const rows=[];
    for(const renderer of ['webgl2','canvas2d'])for(const c of cases){
      const page=await browser.newPage({viewport:{width:1366,height:768},acceptDownloads:true});const errors=[];
      page.on('pageerror',e=>errors.push(e.message));
      await page.route('**/replay.json',r=>r.fulfill({json:[c.welcome,c.state]}));
      await page.goto(url+'?replay'+(renderer==='canvas2d'?'&canvas':''));
      await page.waitForFunction(mode=>G.render.mode===mode&&lastFrame>0&&$('result').hidden===false,renderer,{polling:25});
      const actual=await page.evaluate(()=>({
        reason:document.querySelector('.resultCause').dataset.reason,
        source:document.querySelector('.lossLabels b')?.textContent,
        title:document.querySelector('.resultCause strong')?.textContent,
        goals:[...document.querySelectorAll('.resultGoal')].map(e=>({id:+e.dataset.goal,failed:e.classList.contains('goalLost')})),
        playerRows:document.querySelectorAll('.teamScores tbody tr').length,
        end:state.debrief,
        overflow:$('result').scrollWidth>$('result').clientWidth+1,
        ready:!!document.querySelector('.resultSave')
      }));
      assert.equal(actual.reason,c.reason);
      assert.deepEqual(actual.end,c.state.debrief);
      assert.equal(actual.playerRows,8);
      assert.ok(!actual.overflow&&actual.ready);
      assert.deepEqual(actual.goals.filter(g=>g.failed).map(g=>g.id),c.state.debrief.destroyed);
      if(c.reason.startsWith('critical')){
        const row=c.state.debrief.goals[0].sources[0];
        assert.equal(actual.source,c.welcome.roster.find(p=>p.key===row.art).name);
        assert.match(await page.locator('.goalTotal').first().textContent(),/10 HP и 3 щита/);
      }
      await captureReplay(page,join(out,renderer+'-'+c.reason+'.png'));
      await page.setViewportSize({width:800,height:600});
      await page.evaluate(()=>Scene.paint(config,state,me)); 
      assert.ok(await page.evaluate(()=>$('result').scrollWidth<=$('result').clientWidth+1),'narrow dialog horizontal overflow');
      if(c.reason==='critical'&&renderer==='webgl2'){
        await captureReplay(page,join(out,'narrow-critical.png'));
        const [download]=await Promise.all([page.waitForEvent('download'),page.locator('.resultSave').click()]);
        const report=JSON.parse(fs.readFileSync(await download.path(),'utf8'));
        assert.equal(report.archive,true);assert.deepEqual(report.debrief,c.state.debrief);assert.equal(report.players.length,8);
      }
      assert.deepEqual(errors,[]);rows.push({renderer,reason:c.reason,actual});await page.close();
    }
    // Actual socket, real host log and actual game input. Use the supported
    // canvas profile to keep diagnostics independent of software GPU stalls.
    const page=await browser.newPage({viewport:{width:1366,height:768},acceptDownloads:true});
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(()=>{localStorage.setItem('v2.quality','low');localStorage.setItem('v2.fpsLimit','20');});
    await page.goto(url+'?canvas&bench');await page.waitForSelector('.slot');
    await page.selectOption('#modeChoice','sandbox');await page.locator('.slot').nth(4).click();
    await page.click('#ready');await page.click('#start');
    await page.waitForFunction(()=>state.phase==='practice'&&state.mode==='sandbox');
    await page.evaluate(()=>{
      // A controlled sandbox demonstration of objective defeat, not human
      // survivability: apply an actual allowed HP talent to the player as
      // soon as the fresh scenario is acknowledged. Enemy damage and the
      // developer's HP are untouched.
      const prior=state.session,original=update;
      update=function(next){
        original(next);
        if(next.session>prior&&next.phase==='practice'&&next.enemies.length>0){
          update=original;
          command('level',{player:me.id,talent:'common.shop.005',level:20,prepare:false});
        }
      };
      const o=state.objectives.find(o=>o.critical),m=config.map,r=28;
      const free=(x,y)=>m.rects.every(([a,b,w,h])=>Math.hypot(x-Math.max(a*m.cell,Math.min(x,(a+w)*m.cell)),y-Math.max(b*m.cell,Math.min(y,(b+h)*m.cell)))>r);
      const pt=Array.from({length:12},(_,i)=>[o.x+Math.cos(i*Math.PI/6)*90,o.y+Math.sin(i*Math.PI/6)*90]).find(([x,y])=>free(x,y));
      command('scenario',{case:{map:'campus',enemy:'techz',count:12,wave:10,difficulty:3,seed:77,point:pt,hp:10000,stationary:false}});
    });
    await page.waitForFunction(()=>state.phase==='lost'&&state.debrief?.destroyed.length>0,null,{polling:25,timeout:65000});
    const live=await page.evaluate(()=>({session:state.session,result:state.debrief,tick:state.tick,source:document.querySelector('.lossLabels b')?.textContent,controlledPlayerHp:me.max_hp,controlledTalent:me.levels['common.shop.005']}));
    assert.equal(live.controlledTalent,20);
    assert.equal(live.result.reason,'critical');
    assert.ok(live.result.goals.some(g=>g.sources.some(s=>s.art==='techz'&&s.hp>0&&s.hits>0)));
    await page.evaluate(()=>ws.close());
    await page.waitForFunction(b=>state?.session===b.session&&state?.phase==='lost'&&me?.online&&resumes>0,live,{polling:25,timeout:25000});
    assert.deepEqual(await page.evaluate(()=>state.debrief),live.result);
    const [download]=await Promise.all([page.waitForEvent('download'),page.locator('.resultSave').click()]);
    const saved=JSON.parse(fs.readFileSync(await download.path(),'utf8'));
    assert.equal(saved.archive,false);assert.deepEqual(saved.debrief,live.result);
    await captureReplay(page,join(out,'live-actual-siege.png'));
    // Actual restart; resulting host JSON must retain the completed session.
    await page.evaluate(()=>command('restart',{confirm:true}));
    await page.waitForFunction(s=>state.session>s&&state.phase==='practice'&&!state.debrief,live.session,{polling:25});
    let found=[];
    for(let i=0;i<30;i++){
      found=fs.existsSync(log)?fs.readFileSync(log,'utf8').trim().split('\n').filter(Boolean).flatMap(x=>{try{return[JSON.parse(x)]}catch{return[]}}).filter(r=>r.source==='server'&&r.sample.session===live.session&&r.sample.debrief):[];
      if(found.length)break;await sleep(200);
    }
    assert.equal(found.length,1,'one final debrief row retained by actual host');
    assert.deepEqual(found[0].sample.debrief,live.result);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'debrief-witness.json'),JSON.stringify({rows,live,saved,hostFinal:found[0]},null,2)+'\n');
    console.log('PASS 4 actual final outcomes in both renderers, narrow layout, native report and host-log/reconnect/restart of real siege');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
