// Eight class UI screenshots, each from its own actual local training room.
// This is visual layout evidence, not an eight-client load or GPU benchmark.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta3-eight-hud';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const rows=[];
    for(const [i,key] of ['spammer','autocomplete','context','orchestrator','compiler','deployer','pusher','patcher'].entries()){
      const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
      const p=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[];p.on('pageerror',err=>errors.push(err.message));
      try{
        const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
        await p.goto(url+'?canvas&v=b3');
        await p.waitForFunction(()=>config?.build==='2.1.3 • Бета 3'&&document.querySelector('.slot'));
        await p.locator('.slot').nth(i).click();
        await p.waitForFunction(i=>me.class===i,i);
        await p.click('#ready');
        await p.waitForFunction(()=>me.ready);
        await p.click('#start');
        await p.waitForFunction(i=>state?.phase==='practice'&&me.class===i&&me.hp>0&&lastFrame>0&&!document.querySelector('#gauges').hidden,i,{timeout:30000});
        const data=await p.evaluate(()=>({build:config.build,session:state.session,tick:state.tick,player:me.id,kind:me.class,
          renderer:G.render.mode,badge:document.getElementById('buildBadge').textContent,
          hud:document.querySelector('#gauges').getBoundingClientRect().toJSON()}));
        assert.equal(data.renderer,'canvas2d');assert.equal(data.badge,'2.1.3 Б3');
        assert.ok(data.hud.width>0&&data.hud.height>0&&data.hud.right<=1366&&data.hud.bottom<=768,JSON.stringify(data));
        await captureReplay(p,join(out,key+'.png'));
        assert.deepEqual(errors,[]);
        rows.push({...data,key});console.log('PASS actual class HUD',key);
      }finally{await p.close();server.kill();}
    }
    fs.writeFileSync(join(out,'eight-hud.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS eight separate live Beta3 class HUD screenshots (software Canvas2D, layout only)');
  }finally{await browser?.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
