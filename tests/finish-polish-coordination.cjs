// Two actual browser peers, real keyboard/pointer input, live campaign.
// The unit tests cover eight-slot bounds, expiry and delta/full recovery.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-coordination';
fs.mkdirSync(out,{recursive:true});
const viewport={width:1366,height:768};
(async()=>{
  const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();let browser;
  try{
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const host=await browser.newPage({viewport}),guest=await browser.newPage({viewport});
    const errors=[];for(const p of [host,guest])p.on('pageerror',e=>errors.push(e.message));
    await guest.addInitScript(()=>{
      if(location.protocol==='http:')localStorage.setItem('v2.bindings',JSON.stringify({
        KeyW:'KeyG',KeyA:'KeyA',KeyS:'KeyS',KeyD:'KeyD',KeyE:'KeyE',KeyR:'KeyR',KeyQ:'KeyQ',KeyV:'KeyV',KeyX:'KeyX',KeyH:'KeyH',KeyC:'KeyC'
      }));
    });
    await host.goto(url);await host.waitForSelector('.slot');
    await host.selectOption('#modeChoice','campaign');
    await host.selectOption('#difficulty','0');
    await guest.goto(url);await guest.waitForSelector('.slot');
    await host.waitForFunction(()=>state.players.length===2);
    assert.equal(await guest.evaluate(()=>Comms.action('KeyG')),'KeyW','old binding survives migration');
    assert.equal(await guest.evaluate(()=>Comms.action('KeyT')),'KeyG','new mark avoids old binding conflict');
    await host.locator('.slot').nth(0).click();
    await guest.locator('.slot').nth(7).click();
    await host.click('#ready');await guest.click('#ready');
    await host.waitForFunction(()=>state.players.every(p=>p.ready));
    await host.click('#start');
    await Promise.all([host,guest].map(p=>p.waitForFunction(()=>state.phase==='practice'&&state.wave===1&&lastFrame>0&&state.wave_plan?.planned>0)));
    const intro=await host.evaluate(()=>({plan:state.wave_plan,remaining:state.run.remaining,reserve:state.reinforcements,tick:state.tick,roles:Intel.tips,roster:config.roster}));
    assert.equal(intro.plan.roles.reduce((a,b)=>a+b,0),intro.plan.planned);
    assert.ok(intro.plan.new_profiles.length>0);
    assert.ok(intro.roster.filter(r=>!r.boss).every(r=>typeof intro.roles[r.key]==='string'&&intro.roles[r.key].length>0),'each ordinary profile has a tactical hint');
    await host.keyboard.down('Tab');await host.waitForSelector('.sheetIntel');
    const intel=await host.locator('.sheetIntel').textContent();
    for(const i of intro.plan.new_profiles)assert.match(intel,new RegExp(intro.roster[i].name.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')));
    await captureReplay(host,path.join(out,'campaign-intel.png'));await host.keyboard.up('Tab');
    const ids=await Promise.all([host,guest].map(p=>p.evaluate(()=>me.id)));
    const pre=await host.evaluate(()=>({x:me.x,y:me.y,scale:Scene.scale,ammo:me.ammo,session:state.session}));
    const x=viewport.width/2+180,y=viewport.height/2+80;
    await host.mouse.click(x,y,{button:'middle',delay:80});
    const observe=async(p,id)=>{await p.waitForFunction(id=>state.pings?.[id]?.until>state.tick,id,{timeout:12000});return p.evaluate(id=>state.pings[id],id)};
    let [p1,p2]=await Promise.all([observe(host,ids[0]),observe(guest,ids[0])]);
    assert.deepEqual(p1,p2);assert.equal(p1.actor,ids[0]);assert.equal(p1.until-p1.tick,6*64);
    assert.ok(Math.hypot(p1.point[0]-(pre.x+180/pre.scale),p1.point[1]-(pre.y+80/pre.scale))<5,JSON.stringify({pre,p1}));
    assert.equal(await host.evaluate(()=>me.ammo),pre.ammo,'middle mouse never fires');
    // Read actual canvas position, then use real mouse click on the guest map.
    const target=await guest.evaluate(()=>{
      const m=config.maps[state.map_id],c=$('minimap'),r=c.getBoundingClientRect(),k=Math.min((c.width-16)/m.w,(c.height-16)/m.h),point=m.esp[1];
      return {point,x:r.left+c.clientLeft+((c.width-m.w*k)/2+point[0]*k)*c.clientWidth/c.width,
        y:r.top+c.clientTop+((c.height-m.h*k)/2+point[1]*k)*c.clientHeight/c.height};
    });
    await guest.mouse.click(target.x,target.y);
    const [g1,g2]=await Promise.all([observe(host,ids[1]),observe(guest,ids[1])]);
    assert.deepEqual(g1,g2);assert.ok(Math.hypot(g1.point[0]-target.point[0],g1.point[1]-target.point[1])<24,JSON.stringify({g1,target}));
    await captureReplay(host,path.join(out,'host-two-markers.png'));
    await captureReplay(guest,path.join(out,'guest-two-markers.png'));
    await host.waitForFunction(t=>state.tick>=t+72,p1.tick);
    await host.waitForFunction(()=>performance.now()-lastTacticalPing>=1100);
    await host.mouse.move(900,445);
    const before=await host.evaluate(()=>{
      const map=config.maps[state.map_id],x=me.x,y=me.y;
      const free=(u,v)=>map.rects.every(([a,b,w,h])=>Math.hypot(u-Math.max(a*map.cell,Math.min(u,(a+w)*map.cell)),v-Math.max(b*map.cell,Math.min(v,(b+h)*map.cell)))>25);
      const dir=[['KeyA',-1,0],['KeyD',1,0],['KeyW',0,-1],['KeyS',0,1]].find(([,dx,dy])=>free(x+dx*90,y+dy*90));
      return {x,y,tick:state.tick,primary:me.primary_until,key:dir?.[0],hp:me.hp,ammo:me.ammo,phase:state.phase,ping:state.pings?.[config.id]};
    });
    assert.ok(before.key&&before.hp>0&&before.ammo>0,JSON.stringify(before));
    await host.keyboard.down(before.key);await host.mouse.down({button:'left'});await host.keyboard.press('KeyG');
    try{
      await host.waitForFunction(({id,t,b})=>state.pings?.[id]?.tick>t&&me.ammo<b.ammo&&Math.hypot(me.x-b.x,me.y-b.y)>5,{id:ids[0],t:p1.tick,b:before},{timeout:6000});
    }catch(err){
      console.error('concurrent ping/input diagnostic',JSON.stringify({before,after:await host.evaluate(()=>({x:me.x,y:me.y,tick:state.tick,phase:state.phase,hp:me.hp,primary:me.primary_until,ammo:me.ammo,keys:[...keys],fire,ping:state.pings?.[config.id],lastTacticalPing,now:performance.now(),status:$('status').textContent}))}));
      throw err;
    }finally{await host.mouse.up({button:'left'});await host.keyboard.up(before.key);}
    const replacement=await observe(guest,ids[0]);
    assert.ok(replacement.tick>p1.tick&&replacement.until>p1.until);
    await guest.keyboard.press('KeyH');
    await host.waitForFunction(id=>state.messages?.some(m=>m.actor===id&&Array.isArray(m.point)),ids[1]);
    await host.waitForFunction(t=>state.tick>=t&&!state.pings?.[config.id],replacement.until,{timeout:18000});
    assert.equal(await host.evaluate(()=>state.session),pre.session);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(path.join(out,'coordination.json'),JSON.stringify({intro:{plan:intro.plan,remaining:intro.remaining,reserve:intro.reserve,tick:intro.tick},middle:p1,guest:g1,replacement,migration:'old G movement preserved, T assigned mark',chatHelp:true,expires:true,actualInput:true},null,2)+'\n');
    console.log('PASS actual campaign intel, all profile hints, two peers, middle mouse/map/G while moving and firing, old binding migration, H help, replacement and expiry');
  }finally{await browser?.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1});
