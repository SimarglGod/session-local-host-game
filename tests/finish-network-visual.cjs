// Confirm live network casts produce the authored WebGL rings and expiring HUD.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/network';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
    args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const data={};
  try{
    // Each authored scenario is an independent sandbox, not a continuation
    // of a paused and screenshot-captured previous public room.
    for(const enemy of ['nping','nrouter','nfirewall','ndhcp']){
      const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
      let page;
      try{
    const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.goto(address);
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===0&&G.render.mode==='webgl2'&&lastFrame>0);
    await page.evaluate(()=>{
      const r=G.render,original=r.spr;
      const colors={nping:r.col('#ffb360'),nrouter:r.col('#ba68c8'),
        nfirewall:r.col('#ef8766'),ndhcp:r.col('#81c784')};
      window.networkPaint={};
      const near=(a,b)=>Math.abs(a-b)<0.001;
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        if(state&&state.session!==window.networkPrevious&&window.networkCase&&!networkPaint[networkCase]&&sprite===G.atlas.sprites.ring&&color===colors[networkCase]){
          const key=networkCase;
          if(key==='nping'&&me.stats.marked_until>state.tick&&near(x,me.x)&&near(y,me.y)){
            networkPaint[key]={tick:state.tick,x,y,w,alpha,until:me.stats.marked_until,
              vulnerability:me.stats.vulnerable_until,hint:document.querySelector('#hint').textContent};
          }else if(key!=='nping'){
            const kind={nrouter:'network_router',nfirewall:'network_firewall',ndhcp:'network_dhcp'}[key];
            const line=state.field.lines.find(l=>l.kind===kind&&l.until>state.tick&&near(x,l.start[0])&&near(y,l.start[1]));
            if(line)networkPaint[key]={tick:state.tick,x,y,w,alpha,until:line.until,radius:line.width,kind};
          }
          if(networkPaint[key])queueMicrotask(()=>command('pause',{value:true}));
        }
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
      // Transient network rings live for seven server ticks. A heavily loaded
      // software-GPU runner can miss a whole pulse between animation frames.
      // Observe the actual decoded live snapshot, and render it immediately
      // with the unmodified game's renderer before a later packet expires it.
      // The assertions above still require the real ring paint and matching
      // geometry; neither the gameplay clock nor any packet is altered.
      const originalUpdate=update;
      update=function(next){
        originalUpdate(next);
        const key=window.networkCase;
        if(!key||key==='nping'||networkPaint[key]||state.session===window.networkPrevious)return;
        const kind={nrouter:'network_router',nfirewall:'network_firewall',ndhcp:'network_dhcp'}[key];
        if(state.field.lines.some(l=>l.kind===kind&&l.until>state.tick))
          Scene.paint(config,state,me);
      };
    });
      console.log('Network scenario:',enemy);
      const prev=await page.evaluate(enemy=>{
        window.networkCase=enemy;
        const old=state.session;
        window.networkPrevious=old;
        command('scenario',{case:{map:'campus',count:1,enemy,point:[me.x+255,me.y],
          wave:1,seed:211,difficulty:1,attack:0}});
        return old;
      },enemy);
      try{
        await page.waitForFunction(({enemy,prev})=>state.session!==prev&&state.enemies.some(e=>e.art===enemy),{enemy,prev},{polling:25,timeout:10000});
        await page.waitForFunction(({enemy,prev})=>state.session!==prev&&Boolean(networkPaint[enemy]),{enemy,prev});
        await page.waitForFunction(()=>state.paused);
      }catch(err){
        const diagnostic=await page.evaluate(()=>({session:state?.session,tick:state?.tick,phase:state?.phase,me:me?.stats,
          enemies:state?.enemies.map(e=>e.art),lines:state?.field.lines,paint:window.networkPaint,
          hint:document.querySelector('#hint').textContent,mode:G.render.mode}));
        fs.writeFileSync(join(out,'network-failure.json'),JSON.stringify({enemy,prev,diagnostic},null,2)+'\n');
        console.error(enemy,diagnostic);
        throw err;
      }
      const paint=await page.evaluate(enemy=>networkPaint[enemy],enemy);
      assert.ok(paint.alpha>0&&paint.tick<paint.until,JSON.stringify(paint));
      if(enemy==='nping'){
        assert.equal(paint.w,78);
        await page.waitForFunction(()=>document.querySelector('#hint').textContent.includes('Отмечен')&&
          document.querySelector('#hint').textContent.includes('Повышенный входящий урон'));
        await captureReplay(page,join(out,'ping.png'));
        await page.evaluate(()=>command('pause',{value:false}));
        await page.waitForFunction(until=>state.tick>=until&&!document.querySelector('#hint').textContent.includes('Отмечен'),paint.until);
        assert.ok(!await page.locator('#hint').textContent().then(s=>s.includes('Повышенный входящий урон')));
      }else{
        assert.equal(paint.radius,{nrouter:210,nfirewall:190,ndhcp:330}[enemy]);
        assert.ok(Math.abs(paint.w-paint.radius*128/61)<0.01);
        await captureReplay(page,join(out,enemy+'.png'));
        await page.evaluate(()=>command('pause',{value:false}));
      }
      data[enemy]=paint;
      assert.deepEqual(errors,[]);
      }finally{await page?.close();server.kill();}
    }
    fs.writeFileSync(join(out,'network-webgl.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS network: live WebGL marks and pulse rings; HUD expires');
  } finally {await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
