// Display the actual terminal snapshot from a natural campaign audit.
// No scores, health, winner or classes are synthesized in this fixture.
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {chromium}=require('playwright');
(async()=>{
  const [authority,root,path,out]=process.argv.slice(2);
  const audit=JSON.parse(fs.readFileSync(path,'utf8'));
  const r=audit.runs[0],snapshot=r.final_snapshot,welcome=r.welcome;
  assert.equal(r.phase,'won','natural full campaign must be won for this result witness');
  assert.equal(r.wave,36);
  assert.equal(snapshot.phase,'won');
  assert.equal(snapshot.wave,36);
  assert.equal(snapshot.players.length,8);
  fs.mkdirSync(out,{recursive:true});
  const server=spawn(resolve(authority),['127.0.0.1:0'],{cwd:resolve(root),windowsHide:true});
  let browser;
  try{
    const [data]=await once(server.stdout,'data');
    const url=String(data).trim().split(' ').pop();
    browser=await chromium.launch();
    const page=await browser.newPage({viewport:{width:1920,height:1080}});
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.route('**/v2/replay.json',route=>route.fulfill({json:[welcome,snapshot]}));
    await page.goto(url+'?replay');
    await page.waitForSelector('#result:not([hidden])');
    assert.match(await page.textContent('#result h2'),/Зачёт/);
    const rows=await page.locator('#scoreboard tbody tr').evaluateAll(nodes=>nodes.map(row=>
      Array.from(row.querySelectorAll('td b')).map(b=>b.title)));
    const expected=snapshot.players.map(p=>{
      const s=p.stats.score;
      return [s.dealt,s.defeated,s.rescues,s.healed,s.absorbed,s.received].map(v=>String(v||0));
    });
    assert.deepEqual(rows,expected);
    assert.ok(snapshot.players.some(p=>p.stats.score.healed>0),'actual support healing credited');
    assert.ok(snapshot.players.some(p=>p.stats.score.absorbed>0),'actual absorption credited');
    const summary=await page.textContent('#result .resultSummary');
    for(const o of snapshot.objectives.filter(o=>o.critical))
      assert.ok(summary.includes('Цель '+o.id));
    const sizes=[];
    for(const [width,height] of [[1920,1080],[1366,768],[1280,720]]){
      await page.setViewportSize({width,height});
      const box=await page.locator('#result').boundingBox();
      assert.ok(box.x>=0&&box.y>=0&&box.x+box.width<=width&&box.y+box.height<=height);
      await page.screenshot({path:join(out,'result-'+width+'.png')});
      sizes.push({width,height,box});
    }
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'actual-ix-result.json'),JSON.stringify({
      seed:audit.seed,policy:audit.policy,tick:snapshot.tick,wave:snapshot.wave,
      objectives:snapshot.objectives,rows,summary,sizes
    },null,2)+'\n');
    console.log('PASS natural campaign IX result: eight authoritative rows, HP, healing, absorption, three viewports');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
