// Four in-browser examples for the original handover, driven through F2 commands.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'docs/v2/finish/cases';
fs.mkdirSync(out,{recursive:true});
(async()=>{
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
 const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
 const browser=await chromium.launch();
 try{
  const page=await browser.newPage({viewport:{width:1280,height:720}});
  const errors=[];
  page.on('pageerror',err=>errors.push(err.message));
  await page.goto(address+'?canvas&bench');
  await page.selectOption('#modeChoice','sandbox');
  await page.waitForFunction(()=>state?.mode==='sandbox');
  await page.locator('.slot').first().click();
  await page.click('#ready');
  await page.click('#start');
  await page.waitForFunction(()=>state.phase==='practice'&&state.tick>1);
  const rows=[];
  for(const [name,settings] of [
   ['contact',{enemy:'reptiloid',point:[2040,2160]}],
   ['base',{enemy:'ufo',point:[1660,2240],attack:0}],
   ['shield',{enemy:'resistor',point:[2120,2160],stationary:true}],
   ['module',{enemy:'techz',map:'complex',point:[380,1720],count:12,wave:36}]
  ]){
    const data={map:'campus',seed:211,count:1,wave:1,difficulty:1,trace:true,...settings};
    const old=await page.evaluate(data=>{command('scenario',{case:data});return state.session;},data);
    await page.waitForFunction(s=>state.session!==s&&state.phase==='practice',old);
    if(name==='shield'){
      await page.mouse.move(900,360);await page.mouse.down();
      await page.waitForFunction(()=>state.enemies[0]?.protection.shield===0);await page.mouse.up();
    }else{
      await page.waitForFunction(k=>k==='contact'?me.hp<me.max_hp:k==='base'?state.objectives[0].hp<500:state.objectives[1].hp===0,name,{timeout:15000});
    }
    const result=await page.evaluate(()=>({tick:state.tick,hp:me.hp,base:state.objectives[0].hp,side:state.objectives.slice(1).map(o=>[o.kind,o.hp]),phase:state.phase}));
    const [download]=await Promise.all([page.waitForEvent('download'),page.evaluate(()=>command('report'))]);
    const log=JSON.parse(fs.readFileSync(await download.path()));
    assert.ok(!log.dropped&&!log.incomplete&&log.inputs.length>0);
    const kind=name==='shield'?'impact':name==='contact'?'player_hit':'objective_hit';
    const impacts=log.events.filter(e=>e.kind===kind);
    assert.ok(impacts.length);
    if(name==='base')assert.ok(impacts[0].actor>101&&impacts[0].amount>0);
    if(name==='module'){
      assert.equal(result.phase,'practice');
      assert.equal(result.base,500);
      assert.ok(result.side.slice(1).every(pair=>pair[1]===250));
    }
    if(name==='shield')assert.equal(impacts[0].hp,0);
    fs.writeFileSync(join(out,name+'.json'),JSON.stringify(log,null,2)+'\n');
    rows.push({name,data,result,first:impacts[0]});
    console.log('PASS',name,result.tick,impacts.length);
  }
  assert.deepEqual(errors,[]);
  fs.writeFileSync(join(out,'examples.json'),JSON.stringify(rows,null,2)+'\n');
 }finally{await browser.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
