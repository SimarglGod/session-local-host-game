// Actual client input and received authoritative campaign snapshots.
// Paint an unchanged received packet explicitly if software rAF misses it.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/live-cast-visuals';
fs.mkdirSync(out,{recursive:true});
const exe=resolve(process.argv[2]),cwd=process.argv[3]||process.cwd();
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
    args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
  const rows=[];
  try{
    async function room(mode,classIndex,run,viewport={width:1366,height:768}){
      const server=spawn(exe,['127.0.0.1:0'],{cwd,windowsHide:true});
      const page=await browser.newPage({viewport});
      const errors=[];
      page.on('pageerror',err=>errors.push(err.message));
      try{
        const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
        await page.goto(url);
        await page.selectOption('#mapChoice','complex');
        await page.waitForFunction(()=>state?.map_id==='complex');
        await page.selectOption('#modeChoice',mode);
        await page.waitForFunction(mode=>state?.mode===mode,mode);
        await page.locator('.slot').nth(classIndex).click();
        await page.click('#ready');
        await page.waitForFunction(()=>me.ready);
        if(mode==='sandbox')await page.evaluate(()=>{
          // This is a visual grant fixture. The actual ordinary sandbox
          // can destroy an agent while Windows software rendering stalls
          // a sequence of UI clicks. Enter the supported empty scenario
          // on the first running receipt before waiting on a renderer.
          window.legendFixture=null;
          const previous=update;
          update=function(next){
            previous(next);
            if(!legendFixture&&next.phase==='practice'&&next.mode==='sandbox'&&me?.id===next.host){
              legendFixture={from:next.session,tick:next.tick};
              command('scenario',{case:{map:'complex',enemy:'reptiloid',count:0,wave:1,difficulty:0,seed:211,stationary:true}});
            }
          };
        });
        await page.click('#start');
        await page.waitForFunction(sandbox=>state?.phase==='practice'&&G.render.mode==='webgl2'&&lastFrame>0&&
          (!sandbox||legendFixture&&state.session===legendFixture.from+1&&state.enemies.length===0),mode==='sandbox',{timeout:30000,polling:25});
        assert.ok(await page.evaluate(({width,height})=>!replay&&document.elementFromPoint(Math.round(width*.776),Math.round(height/2))===G.render.canvas,viewport));
        await page.evaluate(()=>{
          // Real input must produce the actual authoritative packet. Store
          // it in the client's update path (independent of compositor/rAF),
          // then use exactly the shipped renderer on those unchanged bytes.
          // Short casts retain their real 27-tick lifetime.
          const r=G.render,original=r.spr,sector=r.sector,paint=Scene.paint,A=G.atlas;
          window.liveCapture={enabled:false,frames:{},packets:{},firstSweep:null,grant:null};
          const originalCommand=command;
          command=function(op,extra={}){
            if(op==='grant'&&extra.talent==='orchestrator.boss.010'&&extra.player===me.id)liveCapture.grant={tick:state.tick,session:state.session,player:me.id,talent:extra.talent};
            return originalCommand(op,extra);
          };
          let drawing=null;
          const previous=update;
          update=function(next){
            previous(next);
            if(!liveCapture.enabled||next.phase!=='practice'||next.paused||!me)return;
            const tick=next.tick;
            function take(label,actual){
              if(liveCapture.packets[label])return;
              liveCapture.packets[label]={snapshot:structuredClone(next),actual:structuredClone(actual)};
            }
            const sweep=next.sweeps.find(a=>a.start<=tick&&tick<a.end);
            if(sweep){
              if(!liveCapture.firstSweep)liveCapture.firstSweep={sweep:structuredClone(sweep),tick,cd:me.secondary_until};
              take('spammer-sector',{sweep,cd:me.secondary_until});
            }
            for(const line of next.field.lines){
              if(!['beam','overdrive'].includes(line.kind))continue;
              const length=Math.hypot(line.end[0]-line.start[0],line.end[1]-line.start[1]);
              if(line.kind==='beam'&&length>=759)take('compiler-primary',{line,length});
              if(line.kind==='overdrive'&&length>760)take('compiler-overdrive',{line,length,active:me.kit.active});
            }
            if(liveCapture.agentAfter!==undefined&&tick>=liveCapture.agentAfter){
              const units=next.field.units.filter(u=>!u.turret&&u.owner===me.id);
              if(units.some(u=>!u.agent_kind)&&units.some(u=>u.agent_kind===5))take('orchestrator-scaled-agent',{units});
              if(liveCapture.grant?.session===next.session&&units.some(u=>!u.agent_kind)&&units.some(u=>u.agent_kind===1))take('orchestrator-super-agent',{units,grant:liveCapture.grant});
            }
          };
          r.sector=function(x,y,radius,angle,arc,color,alpha){
            if(drawing&&color.css==='#ff5f55')drawing.painted.sectors.push({x,y,radius,angle,arc,alpha});
            return sector.apply(this,arguments);
          };
          r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
            if(drawing){
              if(sprite===A.sprites.line&&['#ff5a37','#ffd477','#fffbea'].includes(color.css))
                drawing.painted.beamGlow.push({width:h,length:w,color:color.css});
              if(['agent','superAgent','scaledAgent','eliteAgent','guardAgent','ag4'].includes(sprite?.name)){
                const unit=drawing.snapshot.field.units.find(u=>Math.hypot(u.x-x,u.y-y)<0.02);
                if(unit)drawing.painted.agents.push({id:unit.id,key:sprite.name,width:w,kind:unit.agent_kind||0});
                else if(w===31)drawing.painted.badges.push({key:sprite.name,x,y});
              }
            }
            return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
          };
          liveCapture.render=function(label){
            if(liveCapture.frames[label])return;
            const packet=liveCapture.packets[label];
            if(!packet)throw new Error('no authoritative packet for '+label);
            const snapshot=packet.snapshot,player=snapshot.players.find(p=>p.id===config.id);
            drawing={snapshot,painted:{sectors:[],beamGlow:[],agents:[],badges:[]}};
            try{
              paint(config,snapshot,player);
              liveCapture.frames[label]={actual:packet.actual,painted:drawing.painted,
                tick:snapshot.tick,mode:snapshot.mode,wave:snapshot.wave,build:config.build,
                session:snapshot.session,receivedPacket:true,canvas:r.canvas.toDataURL('image/png')};
            }finally{drawing=null;}
          };
          liveCapture.enabled=true;
        });
        await run(page);
        const frames=await page.evaluate(()=>liveCapture.frames);
        const packets=await page.evaluate(()=>liveCapture.packets);
        fs.writeFileSync(join(out,mode+'-'+classIndex+'-received.json'),JSON.stringify(packets,null,2)+'\n');
        assert.deepEqual(errors,[]);
        for(const [name,frame] of Object.entries(frames)){
          const data=Buffer.from(frame.canvas.split(',')[1],'base64');
          assert.ok(data.length>20000,name+' contains visible pixels');
          fs.writeFileSync(join(out,name+'.png'),data);
          delete frame.canvas;
          rows.push({name,...frame});
        }
      }catch(err){
        try{const failure=await page.evaluate(()=>({session:state?.session,tick:state?.tick,phase:state?.phase,me:me?.id,units:state?.field.units,grant:window.liveCapture?.grant,packetKeys:Object.keys(window.liveCapture?.packets||{})}));fs.writeFileSync(join(out,mode+'-'+classIndex+'-failure.json'),JSON.stringify(failure,null,2)+'\n');console.error('authoritative cast diagnostic',JSON.stringify(failure));}catch{}
        if(errors.length)throw new Error('live page errors: '+errors.join('; '),{cause:err});
        throw err;
      }finally{await page.close();server.kill();}
    }
    const wait=async(page,label)=>{await page.waitForFunction(label=>!!liveCapture.packets[label],label,{polling:25,timeout:10000});await page.evaluate(label=>liveCapture.render(label),label)};
    // Hold a normal pointer press across input samples. A zero-duration click
    // can be shorter than a loaded software-rendering client's sample time.
    const right=page=>page.mouse.click(1060,384,{button:'right',delay:350});
    // Normal campaign: real RMB, then exact receipt/render. No retry
    // changes gameplay lifetime, viewport, geometry or source data.
    await room('campaign',0,async page=>{
      await page.mouse.move(1060,384);
      await page.mouse.down({button:'right'});
      try{await page.waitForFunction(()=>!!liveCapture.firstSweep,null,{polling:25,timeout:10000});}
      finally{await page.mouse.up({button:'right'});}
      const first=await page.evaluate(()=>liveCapture.firstSweep);
      assert.equal(first.sweep.end-first.sweep.start,27);
      assert.equal(first.sweep.length,250);
      assert.equal(first.sweep.half_width,100);
      assert.ok(first.cd>first.sweep.end);
      await wait(page,'spammer-sector');
      const f=await page.evaluate(()=>liveCapture.frames['spammer-sector']),s=f.actual.sweep;
      assert.equal(s.end-s.start,27);
      assert.equal(s.length,250);
      assert.equal(s.half_width,100);
      assert.equal(f.painted.sectors[0].radius,s.length);
      assert.ok(Math.abs(f.painted.sectors[0].arc-2*Math.asin(s.half_width/s.length))<1e-8);
      assert.ok(f.actual.cd>s.end);
      assert.equal(s.start,first.sweep.start);
      assert.equal(f.tick,first.tick);
    });
    await room('campaign',4,async page=>{
      await page.mouse.move(1060,384);
      await page.mouse.down();
      await wait(page,'compiler-primary');
      await page.mouse.up();
      await right(page);
      await wait(page,'compiler-overdrive');
      const [a,b]=await page.evaluate(()=>['compiler-primary','compiler-overdrive'].map(k=>liveCapture.frames[k]));
      assert.equal(a.actual.line.width,16);
      assert.equal(b.actual.line.width,58);
      assert.ok(b.actual.length>a.actual.length);
      assert.equal(b.actual.length,1700);
      assert.ok(b.painted.beamGlow.some(g=>g.width>=b.actual.line.width*2.5));
    });
    await room('campaign',3,async page=>{
      await page.mouse.click(930,384);
      await page.waitForFunction(()=>state.field.units.some(u=>!u.turret&&!u.agent_kind),null,{polling:25});
      const tick=await page.evaluate(()=>state.tick);
      await page.evaluate(tick=>liveCapture.agentAfter=tick+24,tick);
      await right(page);
      await wait(page,'orchestrator-scaled-agent');
      const f=await page.evaluate(()=>liveCapture.frames['orchestrator-scaled-agent']);
      const regular=f.actual.units.find(u=>!u.agent_kind);
      const scaled=f.actual.units.find(u=>u.agent_kind===5);
      assert.equal(scaled.max_hp,regular.max_hp);
      assert.ok(scaled.until>f.tick);
      assert.equal(f.painted.agents.find(u=>u.id===scaled.id).key,'scaledAgent');
      assert.equal(f.painted.agents.find(u=>u.id===regular.id).key,'agent');
      assert.ok(f.painted.badges.some(b=>b.key==='scaledAgent'));
    });
    // The permanent legendary is also exercised through the real sandbox
    // grant UI, not direct fixture mutation. The base RMB special above
    // deliberately requires no grant.
    await room('sandbox',3,async page=>{
      await page.mouse.click(930,384);
      await page.waitForFunction(()=>state.field.units.some(u=>!u.turret&&!u.agent_kind),null,{polling:25});
      await page.keyboard.press('F2');
      await page.selectOption('#talent','orchestrator.boss.010');
      // Arm the receipt BEFORE the physical Give click; no delayed IPC
      // between the actual grant and observing its first live packet.
      await page.evaluate(()=>{liveCapture.agentAfter=state.tick;});
      await page.click('#give');
      await wait(page,'orchestrator-super-agent');
      await page.keyboard.press('F2');
      const f=await page.evaluate(()=>liveCapture.frames['orchestrator-super-agent']);
      const u=f.actual.units.find(u=>u.agent_kind===1),regular=f.actual.units.find(u=>!u.agent_kind);
      assert.equal(f.actual.grant.talent,'orchestrator.boss.010');assert.equal(f.actual.grant.session,f.session);
      assert.ok(f.tick>=f.actual.grant.tick);
      assert.equal(f.painted.agents.find(v=>v.id===u.id).key,'superAgent');
      assert.equal(f.painted.agents.find(v=>v.id===regular.id).key,'agent');
    });
    assert.equal(rows.filter(r=>r.mode==='campaign').length,4);
    assert.ok(rows.some(r=>r.name==='orchestrator-super-agent'&&r.mode==='sandbox'));
    fs.writeFileSync(join(out,'actual-live-visuals.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real campaign LMB/RMB casts: curved sweep, extended full beam, distinct Scaling agent; actual sandbox legendary');
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
