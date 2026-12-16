// Node 22+ and the same Playwright installation as browser.cjs.
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {chromium}=require('playwright');
const out=process.env.SESSION_QA_OUTPUT || 'tests/_browser/v2';
fs.mkdirSync(out,{recursive:true});
const boot=async()=>{
  const server=spawn(resolve(process.argv[2]||'server-v2/target/release/session-server.exe'),['127.0.0.1:0'],
    {windowsHide:true,cwd:process.argv[3]||process.cwd()});
  server.stderr.pipe(process.stderr);
  const [data]=await once(server.stdout,'data');
  return [server,String(data).trim().split(' ').pop()];
};
const encode=x=>Buffer.from(JSON.stringify(x));
async function connect(url,hello={v:8}){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  ws.onmessage=e=>queue.push(JSON.parse(Buffer.from(e.data).toString()));
  await once(ws,'open');
  const wait=async match=>{
    const deadline=Date.now()+4000;
    while(Date.now()<deadline){
      while(queue.length){
        const msg=queue.shift();
        if(match(msg))return msg;
      }
      await new Promise(r=>setTimeout(r,10));
    }
    throw Error('Timed out: '+match);
  };
  ws.send(encode(hello));
  return {ws,wait,first:await wait(()=>true),
    send:(session,op,extra={})=>ws.send(encode({session,command:{op,...extra}}))};
}
async function network(url){
  const wrong=await connect(url,{v:7});
  assert.equal(wrong.first.code,'version');
  const team=await Promise.all(Array.from({length:8},()=>connect(url)));
  team.sort((a,b)=>a.first.id-b.first.id);
  const [host,guest]=team;
  const full=await connect(url);
  assert.equal(full.first.code,'full');
  for(const client of team)client.send(1,'select',{class:'spammer'});
  const selected=await host.wait(s=>s.players?.length===8 && s.players.some(p=>p.class===0));
  assert.equal(selected.players.filter(p=>p.class===0).length,1);
  const winner=selected.players.find(p=>p.class===0).id;
  let index=1;
  for(const c of team){
    if(c.first.id!==winner){
      await c.wait(m=>m.code==='occupied');
      c.send(1,'select',{class:c.first.classes[index++]});
    }
    c.send(1,'ready',{value:true});
  }
  await host.wait(s=>s.players?.every(p=>p.ready));
  guest.send(1,'start');
  await guest.wait(m=>m.code==='host_only');
  host.send(1,'start');
  await Promise.all(team.map(c=>c.wait(s=>s.phase==='practice' && s.threats.length===8)));
  guest.send(2,'input',{seq:1,dx:1,dy:0,angle:0,fire:false,reload:false,damage:10000});
  await guest.wait(s=>s.code==='invalid_command');
  guest.ws.close();
  await host.wait(s=>s.players?.some(p=>!p.online));
  const resumed=await connect(url,{v:8,token:guest.first.token});
  assert.equal(resumed.first.id,guest.first.id);
  const live=await resumed.wait(s=>s.phase==='practice');
  assert.equal(live.players.length,8);
  assert.ok(live.players.every(p=>p.online));
  host.send(2,'restart',{confirm:true});
  await host.wait(s=>s.session===3);
  host.send(2,'lobby',{confirm:true});
  await host.wait(s=>s.code==='stale_session');
  host.send(3,'lobby',{confirm:true});
  await resumed.wait(s=>s.session===4 && s.phase==='lobby');
  for(const c of [...team,resumed])c.ws.close();
  console.log('PASS 8 peers, unique classes, host permissions, resume, stale session, restart and lobby');
}
async function eightPages(url){
  const browser=await chromium.launch({headless:true,args:['--enable-unsafe-swiftshader']});
  const errors=[];
  try {
    const pages=await Promise.all(Array.from({length:8},()=>browser.newPage({viewport:{width:1100,height:720}})));
    await Promise.all(pages.map(async(page,i)=>{
      page.on('pageerror',e=>errors.push(e.message));
      await page.goto(url);
      await page.locator('.slot').nth(i).click();
      await page.selectOption('#quality',['high','medium','low'][i%3]);
      await page.click('#ready');
    }));
    const host=pages[(await Promise.all(pages.map(p=>p.isVisible('#start')))).indexOf(true)];
    await host.click('#start');
    await Promise.all(pages.map(async(page,i)=>{
      await page.waitForFunction(()=>state?.phase==='practice' && state.players.length===8 && G.render.inst>0);
      assert.equal(await page.evaluate(()=>me.class),i);
      await page.keyboard.down('KeyA');
      await page.waitForFunction(()=>me.ack>0);
      await page.keyboard.up('KeyA');
    }));
    host.on('dialog',d=>d.accept());
    await host.click('#restart');
    await Promise.all(pages.map(page=>page.waitForFunction(()=>state.session===3 && state.phase==='practice')));
    assert.deepEqual(errors,[]);
    console.log('PASS 8 isolated pages in one headless Chromium, all classes, mixed presets, restart');
  }finally{await browser.close();}
}
async function visual(url){
  const browser=await chromium.launch({headless:true,args:['--enable-unsafe-swiftshader']});
  const errors=[];
  try {
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)});
    page.on('response',r=>{if(r.status()>=400)errors.push(r.url()+' '+r.status())});
    page.setDefaultTimeout(7500);
    await page.goto(url);
    await page.waitForSelector('.slot');
    await page.screenshot({path:join(out,'lobby.png')});
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForSelector('#player');
    await page.keyboard.down('KeyD');
    await page.mouse.move(640,150);
    await page.mouse.down();
    await page.waitForFunction(()=>me.ammo<40 && me.x>2020);
    await page.mouse.up();
    await page.keyboard.up('KeyD');
    await page.reload();
    await page.waitForSelector('#player');
    page.on('dialog',d=>d.accept());
    await page.click('#back');
    await page.waitForSelector('#lobby');
    await page.goto(url+'?replay');
    await page.waitForSelector('#replay');
    assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
    assert.match(await page.textContent('#change'),/100 → 200/);
    const report={browser:browser.version(),headless:true,viewport:page.viewportSize(),presets:{}};
    for(const preset of ['high','medium','low']){
      await page.selectOption('#quality',preset);
      await page.waitForFunction(()=>G.render.inst>0);
      await page.waitForTimeout(300);
      await page.screenshot({path:join(out,preset+'.png')});
      report.presets[preset]=await page.evaluate(async()=>{
        const samples=[];
        let last=lastFrame;
        const start=last;
        while(last-start<3000){
          await new Promise(requestAnimationFrame);
          if(lastFrame>last){samples.push(lastFrame-last);last=lastFrame;}
        }
        const tail=[...samples].sort((a,b)=>b-a).slice(0,Math.ceil(samples.length/100));
        return {fps:samples.length*1000/(last-start),low1:tail.length*1000/tail.reduce((a,b)=>a+b,0),
          width:G.render.canvas.width,height:G.render.canvas.height,frameMs:samples};
      });
    }
    fs.writeFileSync(join(out,'profile.json'),JSON.stringify(report,null,2)+'\n');
    for(const label of ['Удар','Затухание','Завершение'])await page.selectOption('#frame',{label});
    await page.click('#preview');
    for (const [source,count] of Object.entries({wave:3,boss:5,shop:3,project:3})){
      await page.click('#sources [data-key='+source+']');
      assert.equal(await page.locator('#options button').count(),count);
      await page.locator('#options button').first().click();
      assert.ok(await page.textContent('#detail'));
      await page.screenshot({path:join(out,source+'.png')});
    }
    await page.keyboard.press('Escape');
    await page.goto(url+'?replay&canvas');
    await page.waitForSelector('#replay');
    assert.equal(await page.evaluate(()=>G.render.mode),'canvas2d');
    await page.waitForTimeout(300);
    await page.screenshot({path:join(out,'canvas.png')});
    assert.deepEqual(errors,[]);
    console.log('PASS Chromium',browser.version(),'lobby, movement, firing, reload/resume, WebGL2 presets, replay, Canvas2D');
  } finally {await browser.close();}
}
(async()=>{
  for(const test of [network,visual,eightPages]){
    const [server,url]=await boot();
    try {await test(url);} finally {server.kill();}
  }
})().catch(err=>{console.error(err);process.exitCode=1;});
