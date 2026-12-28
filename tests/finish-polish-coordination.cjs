// Two actual browser peers, real keyboard/pointer input, live campaign.
// The unit tests cover eight-slot bounds, expiry and delta/full recovery.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-coordination';
fs.mkdirSync(out,{recursive:true});
const viewport=process.env.SESSION_COORDINATION_SMALL==='1'?{width:800,height:600}:{width:1366,height:768};
const cpuRate=Number(process.env.SESSION_COORDINATION_CPU_RATE||1);
assert.ok(Number.isFinite(cpuRate)&&cpuRate>=1&&cpuRate<=8);
const sandboxFunctional=process.env.SESSION_COORDINATION_SANDBOX==='1';
(async()=>{
  const logDir=fs.mkdtempSync(path.join(path.resolve(out),'authority-'));
  const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true,env:{...process.env,SESSION_TELEMETRY_DIR:logDir,SESSION_TRACE_COORDINATION:'1'}});
  const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();let browser,guestBrowser,host,guest;
  const errors=[],sockets=[],serverStderr=[],transport={},setupWitness={};
  server.stderr.on('data',data=>{serverStderr.push(data.toString());if(serverStderr.length>200)serverStderr.shift();});
  try{
    const launch={executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader','--disable-background-timer-throttling','--disable-renderer-backgrounding']};
    browser=await chromium.launch(launch);
    guestBrowser=await chromium.launch(launch);
    host=await browser.newPage({viewport});guest=await guestBrowser.newPage({viewport});
    // This is an input/network proof on a software-rendered runner, not a
    // High/60 FPS benchmark. Use the actual supported low/20 FPS profile
    // for both live peer tabs to avoid starving their WebSocket callbacks.
    const receipts=new Map([[host,[]],[guest,[]]]);
    if(cpuRate>1)for(const p of [host,guest]){
      const cdp=await p.context().newCDPSession(p);
      await cdp.send('Emulation.setCPUThrottlingRate',{rate:cpuRate});
    }
    for(const p of [host,guest]){
      // Only a new authoritative mark, actual compound input receipt,
      // help message or expiry crosses this observation binding. Node
      // does not repeatedly send Playwright evaluations into an already
      // busy software renderer waiting for a marker that lasts six game
      // seconds. The actual game WebSocket/input is untouched.
      await p.exposeFunction('qaCoordinationReceipt',row=>{receipts.get(p).push(row);});
      p.on('pageerror',e=>errors.push(e.message));
      const peer=p===host?'host':'guest';
      p.on('console',m=>{if(m.type()==='warning'&&/^Snapshot (decoding failed|base mismatch)/.test(m.text()))sockets.push({peer,event:m.text().split(' ').slice(0,3).join(' ')});});
      p.on('websocket',socket=>{
        sockets.push({peer,event:'open'});
        const trace=transport[peer]={sent:0,received:0,lastReceived:null,pings:[]};
        socket.on('framesent',({payload})=>{
          trace.sent++;const data=Buffer.isBuffer(payload)?payload.toString('utf8'):payload;
          if(data.includes('\"op\":\"ping\"')){
            try{const msg=JSON.parse(data);trace.pings.push({session:msg.session,point:msg.command.point,at:Date.now()});}catch{}
          }
        });
        socket.on('framereceived',({payload})=>{trace.received++;trace.lastReceived={at:Date.now(),size:payload.length};});
        socket.on('close',()=>sockets.push({peer,event:'close'}));socket.on('socketerror',()=>sockets.push({peer,event:'error'}));
      });
      await p.addInitScript(()=>{if(location.protocol==='http:'){
        localStorage.setItem('v2.quality','low');localStorage.setItem('v2.sceneScale','0.7');localStorage.setItem('v2.fpsLimit','20');
      }});
    }
    await guest.addInitScript(()=>{
      if(location.protocol==='http:')localStorage.setItem('v2.bindings',JSON.stringify({
        KeyW:'KeyG',KeyA:'KeyA',KeyS:'KeyS',KeyD:'KeyD',KeyE:'KeyE',KeyR:'KeyR',KeyQ:'KeyQ',KeyV:'KeyV',KeyX:'KeyX',KeyH:'KeyH',KeyC:'KeyC'
      }));
    });
    await host.goto(url+'?canvas');await host.waitForSelector('.slot');
    await host.selectOption('#modeChoice',sandboxFunctional?'sandbox':'campaign');
    if(!sandboxFunctional)await host.selectOption('#difficulty','0');
    await guest.goto(url+'?canvas');await guest.waitForSelector('.slot');
    await host.waitForFunction(()=>state.players.length===2);
    assert.equal(await host.evaluate(()=>G.render.mode),'canvas2d');
    assert.equal(await guest.evaluate(()=>G.render.mode),'canvas2d');
    assert.equal(await guest.evaluate(()=>Comms.action('KeyG')),'KeyW','old binding survives migration');
    assert.equal(await guest.evaluate(()=>Comms.action('KeyT')),'KeyG','new mark avoids old binding conflict');
    await host.locator('.slot').nth(0).click();
    await guest.locator('.slot').nth(7).click();
    await host.click('#ready');await guest.click('#ready');
    await host.waitForFunction(()=>state.players.every(p=>p.ready));
    if(sandboxFunctional){
      // Windows previously spent 13+ game seconds waiting for the two
      // software-rendered canvases before setting up the empty F2 fixture;
      // the actual ordinary sandbox was lost by tick 849. Install the
      // scenario receipt on the host's first running packet, then verify
      // that exact new session on both clients. The real Start click and
      // server scenario command are unchanged; no game clock is extended.
      await host.evaluate(()=>{
        window.coordinationStart=null;
        const previous=update;
        update=function(next){
          previous(next);
          if(!coordinationStart&&next.phase==='practice'&&next.mode==='sandbox'&&me?.id===next.host){
            coordinationStart={from:next.session,tick:next.tick};
            command('scenario',{case:{map:'campus',enemy:'reptiloid',count:0,wave:1,difficulty:0,seed:211,stationary:true}});
          }
        };
      });
    }
    await host.click('#start');
    if(sandboxFunctional){
      await host.waitForFunction(()=>coordinationStart&&state?.session===coordinationStart.from+1&&state.phase==='practice',null,{polling:25,timeout:30000});
      const start=await host.evaluate(()=>coordinationStart);
      try{await Promise.all([host,guest].map(p=>p.waitForFunction(from=>state?.session===from+1&&state.phase==='practice'&&state.enemies.length===0&&me?.online&&ws?.readyState===WebSocket.OPEN,start.from,{polling:25,timeout:30000})));}
      catch(err){console.error('F2 authoritative session receipt',start,sockets,await Promise.all([host,guest].map(p=>p.evaluate(()=>({session:state?.session,tick:state?.tick,phase:state?.phase,online:me?.online,ready:ws?.readyState,enemies:state?.enemies.length,lastFrame,visible:!document.hidden,status:$('status').textContent})))));throw err;}
    }else{
      await Promise.all([host,guest].map(p=>p.waitForFunction(()=>state?.phase==='practice'&&state.wave===1&&me?.online&&ws?.readyState===WebSocket.OPEN&&state.wave_plan?.planned>0,null,{polling:25,timeout:30000})));
    }
    // A real state receipt is not a requestAnimationFrame receipt. On
    // Windows the two software canvases may not get a compositor frame
    // together, even though both have the exact new authoritative session.
    // Verify shipped painting separately, one foreground peer at a time.
    // This invokes only the public renderer on the actual current packet;
    // it does not change state, the clock, input, or WebSocket delivery.
    for(const [name,page] of [['host',host],['guest',guest]]){
      await page.bringToFront();
      const setup=await page.evaluate(()=>{
        const source=state,player=me,R=G.render,original=R.begin;
        let calls=0;
        R.begin=function(...args){calls++;return original.apply(this,args);};
        try{Scene.paint(config,source,player);}finally{R.begin=original;}
        return {session:source.session,tick:source.tick,enemies:source.enemies.length,phase:source.phase,
          naturalFrame:lastFrame,visible:!document.hidden,focused:document.hasFocus(),calls,
          scale:Scene.scale,expectedScale:Math.min(innerWidth/1050,innerHeight/860)*.94*Scene.zoom,
          width:R.canvas.width,height:R.canvas.height,canvas:!R.canvas.hidden,online:player.online};
      });
      setupWitness[name]=setup;
      assert.ok(setup.calls===1&&setup.canvas&&setup.online&&setup.width>0&&setup.height>0&&
        Math.abs(setup.scale-setup.expectedScale)<1e-8,JSON.stringify(setup));
      if(sandboxFunctional)assert.equal(setup.enemies,0);
    }
    assert.equal(setupWitness.host.session,setupWitness.guest.session);
    fs.writeFileSync(path.join(out,'setup-witness.json'),JSON.stringify(setupWitness,null,2)+'\n');
    // Capture authoritative arrivals in update(), not a transient render
    // frame. SwiftShader/Windows can go seconds between rAF callbacks.
    for(const page of [host,guest])await page.evaluate(()=>{
      window.pingWitness={marks:[],frames:[],messages:[],inputs:[],sent:[],received:[],expired:[],activeInputs:[],packetErrors:[],rawPacketCount:0,rawLast:null,saved:null,compound:null};
      const originalDecode=decodeSnapshot;decodeSnapshot=function(data,decoder){
        const packet=originalDecode(data,decoder);
        if(packet.op==='error')pingWitness.packetErrors.push({code:packet.code,tick:state?.tick,at:performance.now()});
        if(packet.op==='full'||packet.op==='delta'){
          pingWitness.rawPacketCount++;
          pingWitness.rawLast={op:packet.op,tick:packet.tick,snapshot_id:packet.snapshot_id,base_id:packet.base_id,at:performance.now()};
        }
        return packet;
      };
      const emit=(kind,fields)=>{
        const row={kind,...fields};
        qaCoordinationReceipt(row).catch(()=>{});
      };
      const originalSend=send;send=function(data){
        const c=data?.command;
        if(c?.op==='ping'){
          const row={tick:state.tick,session:state.session,point:c.point,readyState:ws.readyState,keys:[...keys],fire,ack:me?.ack,bufferedBefore:ws.bufferedAmount};
          pingWitness.sent.push(row);
          const sent=originalSend(data);row.bufferedAfter=ws.bufferedAmount;return sent;
        }
        if(c?.op==='input'&&fire&&(c.dx||c.dy)&&pingWitness.compound){
          const row={tick:state.tick,session:state.session,seq:c.seq,dx:c.dx,dy:c.dy,fire:c.fire,ack:me?.ack,bufferedBefore:ws.bufferedAmount};
          pingWitness.activeInputs.push(row);if(pingWitness.activeInputs.length>512)pingWitness.activeInputs.shift();
          pingWitness.compound.firstInput??=row;
        }
        return originalSend(data);
      };
      const previous=update;
      update=function(next){
        previous(next);
        if(!me||!activePhase(next))return;
        const f={tick:next.tick,session:next.session,x:me.x,y:me.y,ammo:me.ammo,ack:me.ack,
          marks:Object.values(next.pings||{}).map(p=>({actor:p.actor,tick:p.tick,until:p.until}))};
        pingWitness.frames.push(f);
        if(pingWitness.frames.length>1600)pingWitness.frames.shift();
        for(const ping of Object.values(next.pings||{})){
          if(!pingWitness.marks.some(p=>p.actor===ping.actor&&p.tick===ping.tick)){
            const mark=structuredClone(ping),receipt={mark,receivedTick:next.tick,session:next.session};
            pingWitness.marks.push(mark);pingWitness.received.push(receipt);emit('mark',receipt);
          }
        }
        for(const mark of pingWitness.marks){
          if(next.tick<mark.until||f.marks.some(p=>p.actor===mark.actor&&p.tick===mark.tick)||
             pingWitness.expired.some(p=>p.actor===mark.actor&&p.tick===mark.tick))continue;
          const receipt={actor:mark.actor,tick:mark.tick,until:mark.until,receivedTick:next.tick,session:next.session};
          pingWitness.expired.push(receipt);emit('expiry',receipt);
        }
        for(const m of next.messages||[]){
          if(!pingWitness.messages.some(p=>p.seq===m.seq)){
            pingWitness.messages.push(structuredClone(m));
            if(Array.isArray(m.point))emit('help',{actor:m.actor,seq:m.seq,tick:m.tick,point:m.point,receivedTick:next.tick,session:next.session});
          }
        }
        const test=pingWitness.compound;
        if(test&&!test.result&&test.firstInput&&test.firstInput.seq<=f.ack&&
           f.marks.some(m=>m.actor===test.id&&m.tick>test.after&&f.tick<m.until)&&
           f.ammo<test.before.ammo&&Math.hypot(f.x-test.before.x,f.y-test.before.y)>5){
          test.result={frame:structuredClone(f),firstInput:test.firstInput};
          emit('compound',test.result);
        }
        if(!pingWitness.saved&&Object.keys(next.pings||{}).length===2)pingWitness.saved=structuredClone(next);
      };
      document.addEventListener('mousedown',e=>pingWitness.inputs.push({button:e.button,
        target:e.target.id,x:e.clientX,y:e.clientY,tick:state.tick}),true);
    });
    const creditWitness={};
    if(process.env.SESSION_COORDINATION_HOLD_CREDIT==='1'){
      assert.ok(sandboxFunctional,'credit challenge uses the actual empty F2 fixture');
      await guest.bringToFront();
      creditWitness.before=await guest.evaluate(()=>{
        const original=send;window.creditChallenge={holding:true,inputs:[]};
        send=function(data){
          if(data?.snapshot_ack&&creditChallenge.holding)return;
          if(data?.command?.op==='input')creditChallenge.inputs.push({seq:data.command.seq,fire:data.command.fire,tick:state.tick});
          return original(data);
        };
        return {snapshot:state.snapshot_id,frames:pingWitness.rawPacketCount,window:config.snapshot_credit,seq,ack:me.ack,id:me.id};
      });
      assert.equal(creditWitness.before.window,6);
      await guest.waitForFunction(()=>seq-me.ack>=12,null,{polling:25,timeout:30000});
      const stopped=await guest.evaluate(()=>({seq,ack:me.ack,frames:pingWitness.rawPacketCount,snapshot:state.snapshot_id}));
      const at=await host.evaluate(()=>state.tick);
      await host.waitForFunction(t=>state.tick>=t+64,at,{polling:25,timeout:30000});
      const stable=await guest.evaluate(()=>({seq,ack:me.ack,frames:pingWitness.rawPacketCount,snapshot:state.snapshot_id}));
      // An already permitted in-flight snapshot may arrive late after the
      // first cap observation (the Windows trace had one such frame).
      // Credit bounds the number, not the wall-clock arrival time.
      assert.ok(stable.seq-stable.ack<=12&&stable.seq-stopped.seq<=stable.ack-stopped.ack,JSON.stringify({stopped,stable}));
      assert.ok(stable.frames-creditWitness.before.frames<=6,JSON.stringify({stopped,stable,before:creditWitness.before}));
      creditWitness.stopped=stopped;creditWitness.stable=stable;
      // No new server state for the real UI watchdog interval, then the
      // warning must be visible while the actual socket is still open.
      await guest.waitForFunction(()=>!$('net-lag').hidden&&ws.readyState===WebSocket.OPEN,null,{polling:100,timeout:30000});
      creditWitness.warning=await guest.evaluate(()=>{const b=$('net-lag').getBoundingClientRect(),h=document.querySelector('header').getBoundingClientRect();return {text:$('net-lag').textContent,age:performance.now()-lastAppliedAt,socket:ws.readyState,phase:state.phase,insideHeader:b.left>=h.left&&b.right<=h.right&&b.top>=h.top&&b.bottom<=h.bottom+1};});
      assert.ok(creditWitness.warning.age>=1800&&creditWitness.warning.insideHeader,JSON.stringify(creditWitness.warning));
      const target=await guest.evaluate(()=>{
        const p=[[innerWidth/2,innerHeight/2],[innerWidth/2+80,innerHeight/2+30]].find(([x,y])=>document.elementFromPoint(x,y)===G.render.canvas);
        return {point:p,ammo:me.ammo};
      });
      assert.ok(target.point&&target.ammo>0,JSON.stringify(target));
      await guest.mouse.move(...target.point);await guest.mouse.down({button:'left'});
      try{
        await host.waitForFunction(({id,ammo,seq})=>{const p=state.players.find(p=>p.id===id);return p?.ammo<ammo&&p.ack>seq;},{id:creditWitness.before.id,ammo:target.ammo,seq:stable.seq},{polling:25,timeout:30000});
        creditWitness.press=await guest.evaluate(()=>creditChallenge.inputs.find(i=>i.fire));
        assert.ok(creditWitness.press&&creditWitness.press.seq>stable.seq,JSON.stringify(creditWitness));
      }finally{await guest.mouse.up({button:'left'});}
      creditWitness.release=await guest.evaluate(()=>creditChallenge.inputs.filter(i=>!i.fire&&i.seq>creditChallenge.inputs.find(j=>j.fire)?.seq).at(-1));
      assert.ok(creditWitness.release,JSON.stringify(creditWitness));
      await host.waitForFunction(({id,seq})=>state.players.find(p=>p.id===id)?.ack>=seq,{id:creditWitness.before.id,seq:creditWitness.release.seq},{polling:25,timeout:30000});
      creditWitness.resume=await guest.evaluate(()=>{creditChallenge.holding=false;send({snapshot_ack:state.snapshot_id});return {snapshot:state.snapshot_id,tick:state.tick};});
      await guest.waitForFunction(s=>state.snapshot_id>s&&me.ack>=creditChallenge.inputs.find(i=>i.fire).seq,creditWitness.resume.snapshot,{polling:25,timeout:30000});
      creditWitness.after=await guest.evaluate(()=>({snapshot:state.snapshot_id,tick:state.tick,ack:me.ack,ammo:me.ammo,errors:pingWitness.packetErrors,warningHidden:$('net-lag').hidden}));
      assert.ok(creditWitness.after.warningHidden,'fresh applied snapshot clears warning');
      assert.ok(creditWitness.after.ammo<target.ammo&&creditWitness.after.errors.length===0,JSON.stringify(creditWitness));
      fs.writeFileSync(path.join(out,'credit-browser-witness.json'),JSON.stringify(creditWitness,null,2)+'\n');
    }
    const intro=await host.evaluate(()=>({plan:state.wave_plan,remaining:state.run.remaining,reserve:state.reinforcements,tick:state.tick,roles:Intel.tips,roster:config.roster}));
    if(!sandboxFunctional){
    assert.equal(intro.plan.roles.reduce((a,b)=>a+b,0),intro.plan.planned);
    assert.ok(intro.plan.new_profiles.length>0);
    assert.ok(intro.roster.filter(r=>!r.boss).every(r=>typeof intro.roles[r.key]==='string'&&intro.roles[r.key].length>0),'each ordinary profile has a tactical hint');
    await host.bringToFront();await host.keyboard.down('Tab');await host.waitForSelector('.sheetIntel');
    const intel=await host.locator('.sheetIntel').textContent();
    for(const i of intro.plan.new_profiles)assert.match(intel,new RegExp(intro.roster[i].name.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')));
    }else{
      await host.bringToFront();await host.keyboard.down('Tab');
      await host.waitForSelector('#controls .sheetMetrics');
    }
    await host.keyboard.up('Tab');await host.waitForFunction(()=>$('controls').hidden,null,{polling:25});
    const ids=await Promise.all([host,guest].map(p=>p.evaluate(()=>me.id)));
    const pre=await host.evaluate(()=>{
      const offsets=[[180,80],[0,0],[-180,80],[150,-90],[-150,-90],[0,110]];
      const p=offsets.find(([dx,dy])=>document.elementFromPoint(innerWidth/2+dx,innerHeight/2+dy)===G.render.canvas);
      return {x:me.x,y:me.y,scale:Scene.scale,ammo:me.ammo,session:state.session,tick:state.tick,phase:state.phase,
        point:p?{x:innerWidth/2+p[0],y:innerHeight/2+p[1],dx:p[0],dy:p[1]}:null};
    });
    assert.ok(pre.point&&pre.phase==='practice','real middle mouse canvas target: '+JSON.stringify(pre));
    const {x,y}=pre.point;
    await host.mouse.click(x,y,{button:'middle',delay:80});
    const awaitObserved=async(p,match,getWitness,label,timeout=30000)=>{
      const end=Date.now()+timeout;
      while(Date.now()<end){
        const row=receipts.get(p).find(match);if(row)return row;
        await new Promise(resolve=>setTimeout(resolve,25));
      }
      // A late Playwright dispatch does not invalidate a receipt already
      // captured within the actual simulation window. Inspect that
      // immutable in-update witness once, never infer from a later state.
      const saved=await p.evaluate(getWitness);
      const witnessed=saved.find(match);
      if(witnessed){console.log('Retained authoritative receipt after test dispatch delay',label);return witnessed;}
      console.error(label+' receipt diagnostic',await p.evaluate(()=>({tick:state?.tick,marks:pingWitness.marks,inputs:pingWitness.inputs,keys:[...keys],lastTacticalPing,phase:state?.phase,session:state?.session,peer:me?.id,online:me?.online,ready:ws?.readyState,sent:pingWitness.sent,activeInputs:pingWitness.activeInputs.slice(-10),lastFrame,now:performance.now(),status:$('status').textContent})));
      throw Error('Missing actual '+label+' receipt');
    };
    const observe=async(p,id,after=-1)=>{
      const row=await awaitObserved(p,r=>r.kind==='mark'&&r.mark.actor===id&&r.mark.tick>after,
        ()=>pingWitness.received.map(x=>({kind:'mark',...x})),'ping');
      assert.ok(row.receivedTick>=row.mark.tick&&row.receivedTick<row.mark.until,JSON.stringify(row));
      assert.equal(row.session,pre.session);
      return row.mark;
    };
    let [p1,p2]=await Promise.all([observe(host,ids[0]),observe(guest,ids[0])]);
    assert.deepEqual(p1,p2);assert.equal(p1.actor,ids[0]);assert.equal(p1.until-p1.tick,6*64);
    assert.ok(Math.hypot(p1.point[0]-(pre.x+pre.point.dx/pre.scale),p1.point[1]-(pre.y+pre.point.dy/pre.scale))<5,JSON.stringify({pre,p1}));
    assert.equal(await host.evaluate(t=>pingWitness.frames.find(f=>f.tick>=t&&f.marks.some(m=>m.actor===me.id))?.ammo,p1.tick),pre.ammo,'middle mouse never fires');
    // Read actual canvas position, then use real mouse click on the guest map.
    await guest.bringToFront();
    const target=await guest.evaluate(()=>{
      const m=config.maps[state.map_id],c=$('minimap'),r=c.getBoundingClientRect(),k=Math.min((c.width-16)/m.w,(c.height-16)/m.h),point=m.esp[1];
      return {point,x:r.left+c.clientLeft+((c.width-m.w*k)/2+point[0]*k)*c.clientWidth/c.width,
        y:r.top+c.clientTop+((c.height-m.h*k)/2+point[1]*k)*c.clientHeight/c.height,
        cssPerWorldX:k*c.clientWidth/c.width,cssPerWorldY:k*c.clientHeight/c.height};
    });
    assert.ok(await guest.evaluate(({x,y})=>document.elementFromPoint(x,y)===$('minimap'),target),'minimap click target');
    await guest.mouse.click(target.x,target.y);
    const [g1,g2]=await Promise.all([observe(host,ids[1]),observe(guest,ids[1])]);
    assert.deepEqual(g1,g2);
    // Real pointer events are integer CSS pixels. At 800×600 one pixel on
    // the minimap covers >20 world units; a fixed 24-unit radial tolerance
    // wrongly rejects a correct click at a fractional pixel. Verify the
    // exact delivered event's independent inverse projection and quantize
    // only the server's ordinary integer world point.
    const click=await guest.evaluate(()=>pingWitness.inputs.filter(e=>e.target==='minimap'&&e.button===0).at(-1));
    assert.ok(click&&Math.abs(click.x-target.x)<=1&&Math.abs(click.y-target.y)<=1,JSON.stringify({target,click}));
    const projected=[target.point[0]+(click.x-target.x)/target.cssPerWorldX,target.point[1]+(click.y-target.y)/target.cssPerWorldY];
    assert.ok(Math.hypot(g1.point[0]-projected[0],g1.point[1]-projected[1])<=Math.SQRT1_2+1e-5,JSON.stringify({g1,target,click,projected}));
    await host.bringToFront();
    await host.waitForFunction(t=>state.tick>=t+72,p1.tick,{polling:25});
    await host.waitForFunction(()=>performance.now()-lastTacticalPing>=1100,null,{polling:25});
    const aim=await host.evaluate(()=>{
      const offsets=[[innerWidth*.15,innerHeight*.08],[0,0],[-innerWidth*.15,innerHeight*.08],[0,-innerHeight*.1]];
      return offsets.map(([x,y])=>[innerWidth/2+x,innerHeight/2+y]).find(([x,y])=>document.elementFromPoint(x,y)===G.render.canvas);
    });
    assert.ok(aim,'actual held-fire canvas target');
    await host.mouse.move(...aim);
    const before=await host.evaluate(()=>{
      const map=config.maps[state.map_id],x=me.x,y=me.y;
      const free=(u,v)=>u>=16&&v>=16&&u<=map.w-16&&v<=map.h-16&&map.rects.every(([a,b,w,h])=>{
        const sx=Math.max(0,a*map.cell-Math.max(x,u),Math.min(x,u)-(a+w)*map.cell);
        const sy=Math.max(0,b*map.cell-Math.max(y,v),Math.min(y,v)-(b+h)*map.cell);
        return sx*sx+sy*sy>=16*16;
      });
      const dirs=[['KeyA',-1,0],['KeyD',1,0],['KeyW',0,-1],['KeyS',0,1]];
      const dir=[180,90,30,12].map(distance=>dirs.find(([,dx,dy])=>free(x+dx*distance,y+dy*distance))).find(Boolean);
      return {x,y,tick:state.tick,primary:me.primary_until,key:dir?.[0],hp:me.hp,ammo:me.ammo,phase:state.phase,ping:state.pings?.[config.id]};
    });
    assert.ok(before.key&&before.hp>0&&before.ammo>0,JSON.stringify(before));
    await host.evaluate(({id,after,before})=>{pingWitness.compound={id,after,before,firstInput:null,result:null};},{id:ids[0],after:p1.tick,before});
    await host.keyboard.down(before.key);await host.mouse.down({button:'left'});await host.keyboard.press('KeyG');
    let concurrent;
    try{
      concurrent=await awaitObserved(host,r=>r.kind==='compound',
        ()=>pingWitness.compound?.result?[{kind:'compound',...pingWitness.compound.result}]:[],'simultaneous input and mark');
      const f=concurrent.frame,first=concurrent.firstInput;
      assert.ok(first.fire&&(first.dx||first.dy)&&f.ack>=first.seq,JSON.stringify(concurrent));
      assert.ok(f.ammo<before.ammo&&Math.hypot(f.x-before.x,f.y-before.y)>5,JSON.stringify(concurrent));
    }finally{await host.mouse.up({button:'left'});await host.keyboard.up(before.key);}
    const sent=await host.evaluate(()=>pingWitness.sent.at(-1));
    assert.ok(sent.fire&&sent.keys.includes(before.key),JSON.stringify(sent));
    const [replacement,hostReplacement]=await Promise.all([observe(guest,ids[0],p1.tick),observe(host,ids[0],p1.tick)]);
    assert.deepEqual(replacement,hostReplacement);
    assert.ok(replacement.tick>p1.tick&&replacement.until>p1.until);
    await guest.bringToFront();await guest.keyboard.press('KeyH');
    await awaitObserved(host,r=>r.kind==='help'&&r.actor===ids[1],()=>pingWitness.messages.filter(m=>Array.isArray(m.point)).map(m=>({kind:'help',...m})),'H help');
    for(const p of [host,guest]){
      const expiry=await awaitObserved(p,r=>r.kind==='expiry'&&r.actor===ids[0]&&r.tick===replacement.tick,()=>pingWitness.expired.map(r=>({kind:'expiry',...r})),'mark expiry');
      assert.ok(expiry.receivedTick>=replacement.until);
    }
    assert.equal(await host.evaluate(()=>state.session),pre.session);
    assert.deepEqual(errors,[]);
    // Save actual received packets/inputs, then optionally render the
    // captured two-mark frame outside the six-second gameplay window.
    for(const [name,p] of [['host',host],['guest',guest]]){
      const witness=await p.evaluate(()=>pingWitness);
      fs.writeFileSync(path.join(out,name+'-receipt.json'),JSON.stringify(witness,null,2)+'\n');
      if(witness.saved){
        const png=await p.evaluate(()=>{
          const snapshot=pingWitness.saved,player=snapshot.players.find(p=>p.id===config.id);
          Scene.paint(config,snapshot,player);
          return G.render.canvas.toDataURL('image/png');
        });
        fs.writeFileSync(path.join(out,name+'-two-markers-received.png'),Buffer.from(png.split(',')[1],'base64'));
      }
    }
    if(process.env.SESSION_COORDINATION_HOLD_CREDIT==='1'){
      // A second real withheld receipt exercises the player's visible
      // recovery control (ordinary reconnect, no game reset or fake state).
      await guest.bringToFront();
      const before=await guest.evaluate(()=>{
        creditChallenge.holding=true;window.lagReconnectSocket=ws;window.lagReconnectToken=sessionStorage.getItem('v2.token');
        return {id:me.id,session:state.session,class:me.class,tick:state.tick};
      });
      await guest.waitForFunction(()=>!$('net-lag').hidden&&ws.readyState===WebSocket.OPEN,null,{polling:100,timeout:30000});
      const badge=await guest.evaluate(()=>({text:$('net-lag').textContent,age:performance.now()-lastAppliedAt}));
      assert.ok(badge.age>=1800,JSON.stringify(badge));
      await guest.evaluate(()=>{creditChallenge.holding=false;}); // no ACK until new socket
      await guest.locator('#net-lag').click({timeout:30000});
      await guest.waitForFunction(({id,session,class:cls})=>ws!==lagReconnectSocket&&ws.readyState===WebSocket.OPEN&&state?.session===session&&me?.id===id&&me.class===cls&&me.online&&$('net-lag').hidden,before,{polling:100,timeout:30000});
      const after=await guest.evaluate(()=>({id:me.id,session:state.session,class:me.class,tick:state.tick,sameToken:sessionStorage.getItem('v2.token')===lagReconnectToken,warningHidden:$('net-lag').hidden}));
      assert.ok(after.sameToken&&after.tick>=before.tick,JSON.stringify({before,after}));
      await host.waitForFunction(id=>state.players.some(p=>p.id===id&&p.online),before.id,{polling:25,timeout:30000});
      creditWitness.reconnect={before,badge,after};
      fs.writeFileSync(path.join(out,'credit-browser-witness.json'),JSON.stringify(creditWitness,null,2)+'\n');
    }
    fs.writeFileSync(path.join(out,'coordination.json'),JSON.stringify({intro:{plan:intro.plan,remaining:intro.remaining,reserve:intro.reserve,tick:intro.tick},middle:p1,guest:g1,minimapWitness:{target,click,projected},replacement,concurrent,sent,migration:'old G movement preserved, T assigned mark',softwareProfile:'Canvas2D low/70%/20 FPS',mode:sandboxFunctional?'actual empty F2 sandbox':'actual campaign',cpuRate,viewport,setupWitness,creditWitness,chatHelp:true,expires:true,actualInput:true,sockets,transport,serverStderr},null,2)+'\n');
    console.log('PASS '+(sandboxFunctional?'actual empty F2 sandbox and Tab':'actual campaign intel and all profile hints')+', two peers, middle mouse/map/G while moving and firing, old binding migration, H help, replacement and expiry');
  }catch(error){
    const inspect=async(p)=>{
      if(!p||p.isClosed())return null;
      let timer;
      try{return await Promise.race([p.evaluate(()=>({tick:state?.tick,session:state?.session,phase:state?.phase,enemies:state?.enemies.length,me:{id:me?.id,x:me?.x,y:me?.y,hp:me?.hp,ammo:me?.ammo,ack:me?.ack},
        visible:!document.hidden,focused:document.hasFocus(),ws:ws?.readyState,buffered:ws?.bufferedAmount,now:performance.now(),lastFrame,keys:[...keys],fire,
        stats:historySeconds.slice(-15),witness:window.pingWitness??null})),new Promise(resolve=>{timer=setTimeout(()=>resolve({error:'browser diagnostic timeout'}),5000);})]);}
      catch(e){return {error:String(e)};}finally{clearTimeout(timer);}
    };
    fs.writeFileSync(path.join(out,'coordination-failure.json'),JSON.stringify({error:String(error),cpuRate,viewport,errors,sockets,serverStderr,transport,setupWitness,host:await inspect(host),guest:await inspect(guest)},null,2)+'\n');
    throw error;
  }finally{await guestBrowser?.close();await browser?.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1});
