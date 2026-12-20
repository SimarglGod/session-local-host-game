// Record the actual HUD canvas at the browser clock, against the packaged server.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/finish';
fs.mkdirSync(out,{recursive:true});
async function capture(browser,i){
 const proc=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
 const errors=[];
 let page;
 try{
  const [output]=await once(proc.stdout,'data');
  page=await browser.newPage({viewport:{width:1280,height:720}});
  page.setDefaultTimeout(9500);
  page.on('pageerror',e=>{if(errors.length<4)errors.push(e.message)});
  await page.goto(String(output).trim().split(' ').pop()+'?canvas');
  await page.selectOption('#modeChoice','sandbox');
  await page.waitForFunction(()=>state?.mode==='sandbox');
  await page.locator('.slot').nth(i).click();
  await page.click('#ready');
  await page.click('#start');
  await page.waitForFunction(()=>state.phase==='practice'&&state.tick>1);
  assert.match(await page.title(),/клиент 2.1.1 · сервер 2.1.1/);
  await page.keyboard.press('F2');
  await page.click('#lab summary');
  await page.selectOption('[name=enemy]','resistor');
  await page.selectOption('[name=map]','campus');
  await page.fill('[name=hp]','1000000');
  await page.check('[name=stationary]');
  await page.check('[name=trace]');
  await page.click('#runCase');
  await page.waitForFunction(()=>state.enemies.length===1&&state.enemies[0].art==='resistor');
  await page.waitForSelector('#gauges',{state:'visible'});
  await page.evaluate(()=>{
    window.chunks=[];
    const stream=$('gauges').captureStream(25);
    window.video=new MediaRecorder(stream,{mimeType:'video/webm;codecs=vp8',videoBitsPerSecond:1100000});
    video.ondataavailable=e=>chunks.push(e.data);
    video.start();
  });
  const result={id:i,frames:[]};
  const frame=async label=>result.frames.push(await page.evaluate(label=>({label,tick:state.tick,hud:$('gauges').getAttribute('aria-label'),gauges:me.gauges,ammo:me.ammo,levels:me.levels}),label));
  await page.waitForTimeout(500);
  await frame('base');
  await page.mouse.move(840,260);
  await page.mouse.down();await page.waitForTimeout(i===1?1380:380);await page.mouse.up();
  await frame('used');
  const key=await page.evaluate(i=>config.classes[i]+'.wave.'+['014','009','001','001','002','001','004','009'][i],i);
  await page.evaluate(key=>command('level',{player:me.id,talent:key,level:1,prepare:true}),key);
  await page.waitForFunction(key=>me.levels[key]===1,key);
  const reload=async()=>{await page.keyboard.press('r',{delay:85});await page.waitForTimeout(180);};
  if(i===0||i===7)await reload();
  if(i===3||i===5)await page.keyboard.press(i===5?'q':'v');
  await page.mouse.move(496,218);
  await page.mouse.down();await page.waitForTimeout(i===4?2800:360);await page.mouse.up();
  if(i===0)await reload();
  if(i===0)assert.equal(await page.evaluate(()=>me.gauges.bars.length),2);
  await frame('advanced');
  await page.screenshot({path:join(out,'class-'+i+'.png')});
  await page.mouse.click(742,310,{button:'right'});
  await page.keyboard.press('Shift');
  await page.waitForTimeout(280);
  await frame('abilities');
  const last=await page.evaluate(()=>Math.max(state.tick+128,...me.gauges.bars.map(b=>b[1]))+12);
  await page.waitForFunction(t=>state.tick>=t,last,{timeout:35000});
  await frame('recovered');
  await page.waitForTimeout(500);
  const encoded=await page.evaluate(async()=>{
    const done=new Promise(r=>video.onstop=r);
    video.stop();await done;
    const reader=new FileReader();
    const loaded=new Promise(r=>reader.onload=()=>r(reader.result.split(',')[1]));
    reader.readAsDataURL(new Blob(chunks));return loaded;
  });
  fs.writeFileSync(join(out,'panel-'+i+'.webm'),Buffer.from(encoded,'base64'));
  if(i===0){
    await page.keyboard.press('F2');
    const [download]=await Promise.all([page.waitForEvent('download'),page.click('#saveCase')]);
    await download.saveAs(join(out,'scenario.json'));
    const log=JSON.parse(fs.readFileSync(join(out,'scenario.json')));
    assert.equal(log.scenario.enemy,'resistor');
    assert.ok(Array.isArray(log.events));
    await page.click('#emptyCase');
    await page.waitForFunction(()=>!state.enemies.length);
    await page.keyboard.press('F2');await page.click('#repeatCase');
    await page.waitForFunction(()=>state.enemies[0]?.art==='resistor'&&!me.levels['spammer.wave.014']);
  }
  assert.deepEqual(errors,[]);
  fs.writeFileSync(join(out,'panel-'+i+'.json'),JSON.stringify(result,null,2)+'\n');
  console.log('PASS',i,result.frames.map(f=>[f.tick,f.gauges.bars.length].join('/')).join(' '));
 }catch(e){console.error(errors,await page?.evaluate(()=>document.querySelector('#status')?.textContent));throw e;}
 finally{await page?.close();proc.kill();}
}
(async()=>{
 const browser=await chromium.launch();
 try{for(let i=Number(process.argv[4]||0);i<Number(process.argv[5]||8);i++)await capture(browser,i);}
 finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
