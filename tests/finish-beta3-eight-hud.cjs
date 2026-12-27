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
    const rows=[],compact=process.env.SESSION_COMPACT_HUD==='1',viewport=compact?{width:800,height:600}:{width:1366,height:768};
    for(const [i,key] of ['spammer','autocomplete','context','orchestrator','compiler','deployer','pusher','patcher'].entries()){
      const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
      const p=await browser.newPage({viewport});
      const errors=[];p.on('pageerror',err=>errors.push(err.message));
      try{
        const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
        await p.goto(url+'?canvas&v=b5');
        await p.waitForFunction(()=>config?.build==='2.1.3 • Бета 5'&&document.querySelector('.slot'));
        await p.locator('.slot').nth(i).click();
        await p.waitForFunction(i=>me.class===i,i);
        await p.click('#ready');
        await p.waitForFunction(()=>me.ready);
        await p.click('#start');
        await p.waitForFunction(i=>state?.phase==='practice'&&me.class===i&&me.hp>0&&lastFrame>0&&!document.querySelector('#gauges').hidden,i,{timeout:30000});
        const data=await p.evaluate(()=>{flushHud();return {build:config.build,session:state.session,tick:state.tick,player:me.id,kind:me.class,
          renderer:G.render.mode,badge:document.getElementById('buildBadge').textContent,
          hud:document.querySelector('#gauges').getBoundingClientRect().toJSON(),
          playerHP:Number(document.querySelector('#player .hp-track').getAttribute('aria-valuenow')),
          serverHP:Math.ceil(me.hp),shield:Number(document.querySelector('#player .shield-track').getAttribute('aria-valuenow')),
          serverShield:Math.ceil(me.protection.shield),
          developerHP:Number(document.querySelector('#developer .hp-track').getAttribute('aria-valuenow')),
          serverDeveloperHP:Math.ceil(state.objectives.find(o=>o.critical).hp),
          bossBar:document.querySelectorAll('#boss-bars .boss-track').length,
          bossData:BattleHUD.bossesOf(state).filter(b=>b.hp>0).length,
          bossPhases:document.querySelectorAll('#boss-bars .phase-label:not([hidden])').length,
          summonRows:document.querySelectorAll('#team .unit-track:not([hidden])').length,
          health:document.querySelector('#player').getBoundingClientRect().toJSON(),
          map:document.querySelector('#minimap').getBoundingClientRect().toJSON()};});
        assert.equal(data.renderer,'canvas2d');assert.equal(data.badge,'2.1.3 Б5');
        assert.ok(data.hud.width>0&&data.hud.height>0&&data.hud.right<=viewport.width&&data.hud.bottom<=viewport.height,JSON.stringify(data));
        assert.equal(data.playerHP,data.serverHP);assert.equal(data.shield,data.serverShield);
        assert.equal(data.developerHP,data.serverDeveloperHP);assert.equal(data.bossBar,data.bossData);assert.equal(data.bossPhases,0,'training has no B4 health phases');
        assert.equal(data.summonRows,i===3||i===5?1:0);
        assert.ok(data.health.bottom<=data.hud.top&&data.map.left>data.hud.right&&data.map.bottom<=viewport.height);

        if(compact)assert.ok(Math.abs(data.hud.height-136)<.5,'actual compact gauge height');
        await captureReplay(p,join(out,key+'.png'));
        assert.deepEqual(errors,[]);
        rows.push({...data,key,compact,viewport});console.log('PASS actual class HUD',key);
      }finally{await p.close();server.kill();}
    }
    fs.writeFileSync(join(out,'eight-hud.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS eight separate live Beta5 class HUD screenshots (software Canvas2D, layout only)');
  }finally{await browser?.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
