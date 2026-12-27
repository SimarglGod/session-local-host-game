// The measured server writes browser and server rows automatically while live clients play.
// This is a loopback functional test, not a physical LAN performance claim.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=resolve(process.env.SESSION_QA_OUTPUT||'tests/_browser/beta4-lan-telemetry');
fs.mkdirSync(out,{recursive:true});
const dir=fs.mkdtempSync(join(out,'measurement-'));
const log=join(dir,'live-bench.jsonl');
(async()=>{
  const host=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd(),env:{...process.env,SESSION_TELEMETRY_DIR:dir}});
  let browser;
  try{
    const addr=String((await once(host.stdout,'data'))[0]).trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
    const pages=[],errors=[];
    for(let i=0;i<2;i++){
      const page=await browser.newPage({viewport:{width:1280,height:720}});
      page.on('pageerror',e=>errors.push(e.message));
      await page.goto(addr+'?canvas&bench');
      await page.waitForFunction(()=>config?.local_bench&&state?.phase==='lobby'&&document.querySelector('.slot'));
      await page.locator('.slot').nth(i).click();
      await page.waitForFunction(i=>me?.class===i,i);
      await page.click('#ready');
      await page.waitForFunction(()=>me?.ready);
      pages.push(page);
    }
    await pages[0].click('#start');
    await Promise.all(pages.map(p=>p.waitForFunction(()=>state?.phase==='practice'&&state.tick>64&&state.players.filter(p=>p.online).length===2)));
    await pages[0].keyboard.down('KeyD');await pages[0].mouse.move(900,300);await pages[0].mouse.down();
    await pages[0].waitForTimeout(4000);await pages[0].mouse.up();await pages[0].keyboard.up('KeyD');
    const slots=await Promise.all(pages.map(p=>p.evaluate(()=>({id:me.id,session:state.session,bench:benchLog.length}))));
    let rows=[];
    for(let i=0;i<30;i++){
      if(fs.existsSync(log))rows=fs.readFileSync(log,'utf8').trim().split('\n').filter(Boolean).flatMap(x=>{try{return[JSON.parse(x)]}catch{return[]}});
      if(slots.every(s=>rows.some(r=>r.source==='client'&&r.slot===s.id&&r.sample.session===s.session&&r.sample.online===2))&&rows.some(r=>r.source==='server'&&r.sample.online===2&&r.sample.phase==='practice'&&r.sample.diagnostics))break;
      await new Promise(r=>setTimeout(r,200));
    }
    for(const s of slots){assert.ok(s.bench>0);const samples=rows.filter(r=>r.source==='client'&&r.slot===s.id&&r.sample.session===s.session&&r.sample.online===2);assert.ok(samples.length,JSON.stringify({s,rows}));assert.ok(samples.some(r=>r.sample.width===1280&&r.sample.height===720&&r.sample.renderer==='canvas2d'&&r.sample.phase==='practice'&&r.sample.online_min===2&&Array.isArray(r.sample.frame_times_us)&&r.sample.frame_times_us.length>0));}
    assert.ok(rows.some(r=>r.source==='server'&&r.sample.online===2&&r.sample.phase==='practice'&&r.sample.diagnostics));
    const observed=rows.filter(r=>r.source==='server'&&r.sample.diagnostics);
    assert.ok(observed.some(r=>r.full_sent>0&&r.delta_sent>0&&r.sample.diagnostics.tick_interval_max_us>0));
    assert.ok(observed.every(r=>r.bench_queue_dropped===0&&r.dropped===0&&r.gap===false));
    assert.ok(rows.every(r=>r.source==='server'||r.source==='client'));
    assert.ok(rows.filter(r=>r.source==='client').every(r=>!('token'in r.sample)&&!('userAgent'in r.sample)&&!('messages'in r.sample)));
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'witness.json'),JSON.stringify({slots,rows:rows.length,server:rows.filter(r=>r.source==='server').length,clients:rows.filter(r=>r.source==='client').length},null,2)+'\n');
    console.log('PASS local host log automatically receives both browser slots and server timings',dir);
  }finally{await browser?.close();host.kill();}
})().catch(e=>{console.error(e);process.exitCode=1;});
