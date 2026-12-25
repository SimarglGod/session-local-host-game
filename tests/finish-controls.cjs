// Real two-client canvas session: remap, typing, menu, reconnect and
// pointer/focus release use the shipped input path, not direct actions.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/controls';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
    const host=await browser.newPage({viewport:{width:1366,height:768}});
    const guest=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    for(const page of [host,guest])page.on('pageerror',err=>errors.push(err.message));
    await host.goto(url+'?canvas');
    await host.selectOption('#modeChoice','sandbox');
    await host.waitForFunction(()=>state?.mode==='sandbox');
    await guest.goto(url+'?canvas');
    for(const [page,role] of [[host,5],[guest,0]]){
      await page.locator('.slot').nth(role).click();
      await page.waitForFunction(c=>me?.class===c,role);
      await page.click('#ready');
    }
    await host.waitForFunction(()=>state.players.length===2&&state.players.every(p=>p.ready&&p.online));
    await host.click('#start');
    await Promise.all([host,guest].map(page=>page.waitForFunction(()=>state?.phase==='practice'&&me.online)));
    await host.evaluate(()=>{
      command('grant',{player:me.id,talent:'deployer.wave.001'});
      command('grant',{player:me.id,talent:'deployer.wave.014'});
    });
    await host.waitForFunction(()=>me.levels['deployer.wave.001']===1&&me.levels['deployer.wave.014']===1);
    // Build an actual structure at a valid visible site, then swap Q/V using
    // the settings conflict path. A click on a menu cannot trigger combat.
    let site;
    for(const [x,y] of [[820,512],[680,220],[550,280],[680,560],[920,385]]){
      await host.mouse.move(x,y);
      await host.waitForTimeout(170);
      if(await host.evaluate(()=>me.kit.preview?.[2])){site=[x,y];break;}
    }
    assert.ok(site,'valid placement');
    await host.mouse.click(...site);
    const unit=await host.waitForFunction(()=>state.field.units.find(u=>u.owner===me.id&&u.profile===0)).then(h=>h.jsonValue());
    await host.click('#display summary');
    await host.locator('#display details summary').click();
    await host.locator('#bindings button[data-action="KeyQ"]').click();
    await host.keyboard.press('KeyV');
    assert.equal(await host.locator('[data-action="KeyQ"]').textContent(),'V');
    assert.equal(await host.locator('[data-action="KeyV"]').textContent(),'Q');
    const before=await host.evaluate(()=>({tick:state.tick,x:me.x,y:me.y,profile:me.kit.profile,session:state.session}));
    await host.keyboard.down('KeyD');
    await host.keyboard.press('KeyV');
    await host.waitForFunction(t=>state.tick>=t+32,before.tick);
    await host.keyboard.up('KeyD');
    const menu=await host.evaluate(()=>({tick:state.tick,x:me.x,y:me.y,profile:me.kit.profile,paused:state.paused,session:state.session}));
    assert.equal(menu.profile,before.profile);
    assert.ok(Math.hypot(menu.x-before.x,menu.y-before.y)<1);
    assert.equal(menu.paused,false);
    assert.equal(menu.session,before.session);
    await host.keyboard.press('Escape');
    await host.keyboard.press('KeyV');
    await host.waitForFunction(()=>me.kit.profile===1);
    await host.mouse.move(...site);
    await host.keyboard.press('KeyQ');
    await host.waitForFunction(id=>me.kit.moving===id,unit.id);
    // Chat letters must not be interpreted as remapped actions.
    await host.keyboard.press('Enter');
    await host.keyboard.type('qvxwd');
    await host.keyboard.press('Enter');
    await guest.waitForFunction(()=>state?.messages?.some(m=>m.body==='qvxwd'));
    assert.equal(await host.evaluate(()=>me.kit.profile),1);
    assert.equal(await host.evaluate(()=>me.kit.moving),unit.id);
    await guest.keyboard.press('KeyH');
    const help=await host.waitForFunction(()=>state?.messages?.find(m=>Array.isArray(m.point))).then(h=>h.jsonValue());
    assert.equal(help.actor,await guest.evaluate(()=>me.id));
    assert.equal(help.point.length,2);
    // Firing must be released by a blur even if no mouseup arrives.
    await guest.mouse.move(900,350);
    await guest.mouse.down();
    await guest.waitForFunction(()=>me.ammo<40&&me.ammo>5&&fire);
    await guest.evaluate(()=>window.dispatchEvent(new Event('blur')));
    await guest.waitForFunction(()=>!fire);
    await guest.waitForTimeout(180);
    const stopped=await guest.evaluate(()=>({ammo:me.ammo,tick:state.tick}));
    await guest.waitForFunction(t=>state.tick>=t+32,stopped.tick);
    assert.equal(await guest.evaluate(()=>me.ammo),stopped.ammo);
    await guest.mouse.up();
    // Real settings change persists independently after reload.
    await host.click('#display summary');
    await host.locator('#sound').focus();
    await host.keyboard.press('End');
    await host.waitForFunction(()=>localStorage.getItem('v2.sound')==='100');
    await host.keyboard.press('Escape');
    await host.reload();
    await host.waitForFunction(()=>state?.phase==='practice'&&me.class===5&&me.online);
    assert.equal(await host.locator('#sound').inputValue(),'100');
    await host.keyboard.down('Tab');
    await host.waitForSelector('#controls .sheetNotice');
    const notice=await host.textContent('#controls .sheetNotice');
    assert.match(notice,/V · .*Q · Перенести/);
    await host.keyboard.up('Tab');
    // Repeated real snapshots in one event-loop task must update the
    // authoritative state without doing redundant DOM work.
    const coalesced=await host.evaluate(()=>{
      const old=paintHud,snapshot=state;
      let paints=0;
      paintHud=function(){paints++;return old();};
      try{
        for(let i=0;i<5;i++)update(snapshot);
        const before=paints;
        flushHud();
        return {before,after:paints,same:state===snapshot,tick:state.tick};
      }finally{paintHud=old;}
    });
    assert.equal(coalesced.before,0);
    assert.equal(coalesced.after,1);
    assert.ok(coalesced.same);
    // An obsolete socket may finish delivering an event after reconnect.
    // It may not erase the new session, schedule another connection or
    // attempt to decode its obsolete base.
    const old=await host.evaluate(()=>{
      window.oldControlSocket=ws;
      const saved={id:me.id,session:state.session,tick:state.tick};
      ws.close();
      return saved;
    });
    await host.waitForFunction(saved=>ws!==window.oldControlSocket&&ws.readyState===WebSocket.OPEN&&
      me?.id===saved.id&&state.session===saved.session&&state.tick>saved.tick,old);
    const stale=await host.evaluate(()=>{
      const current=ws,saved=state;
      window.oldControlSocket.onclose();
      window.oldControlSocket.onmessage({data:new ArrayBuffer(0)});
      return {same:state===saved&&ws===current,ready:ws.readyState,reconnect:reconnectTimer};
    });
    assert.deepEqual(stale,{same:true,ready:1,reconnect:0});
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'controls.json'),JSON.stringify({before,menu,help,stopped,notice,coalesced,stale,bindings:await host.evaluate(()=>JSON.parse(localStorage.getItem('v2.bindings')))},null,2)+'\n');
    console.log('PASS real co-op menu, conflict swap, class actions, chat, signal, blur and retained settings');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
