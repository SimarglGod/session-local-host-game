// Actual client input and fresh campaign rooms. No replay or fabricated state.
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
        await page.click('#start');
        await page.waitForFunction(()=>state?.phase==='practice'&&G.render.mode==='webgl2'&&lastFrame>0,null,{timeout:15000});
        assert.ok(await page.evaluate(({width,height})=>!replay&&document.elementFromPoint(Math.round(width*.776),Math.round(height/2))===G.render.canvas,viewport));
        await page.evaluate(()=>{
          // Record paint calls and pixels inside the actual live animation
          // frame, not snapshots reconstructed or stepped by the test.
          const r=G.render,original=r.spr,sector=r.sector,paint=Scene.paint,A=G.atlas;
          window.liveCapture={enabled:false,frames:{},firstSweep:null};
          ws.addEventListener('message',()=>{
            if(!liveCapture.enabled||state?.phase!=='practice'||liveCapture.firstSweep)return;
            const sweep=state.sweeps.find(a=>a.start<=state.tick&&state.tick<a.end);
            if(sweep)liveCapture.firstSweep={sweep:structuredClone(sweep),tick:state.tick,cd:me.secondary_until};
          });
          r.sector=function(x,y,radius,angle,arc,color,alpha){
            if(color.css==='#ff5f55')livePaint.sectors.push({x,y,radius,angle,arc,alpha});
            return sector.apply(this,arguments);
          };
          r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
            if(sprite===A.sprites.line&&['#ff5a37','#ffd477','#fffbea'].includes(color.css))
              livePaint.beamGlow.push({width:h,length:w,color:color.css});
            if(['agent','superAgent','scaledAgent','eliteAgent','guardAgent','ag4'].includes(sprite?.name)){
              const unit=state.field.units.find(u=>Math.hypot(u.x-x,u.y-y)<0.02);
              if(unit)livePaint.agents.push({id:unit.id,key:sprite.name,width:w,kind:unit.agent_kind||0});
              else if(w===31)livePaint.badges.push({key:sprite.name,x,y});
            }
            return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
          };
          Scene.paint=function(...args){
            window.livePaint={sectors:[],beamGlow:[],agents:[],badges:[]};
            const result=paint.apply(this,args);
            if(!liveCapture.enabled||state?.phase!=='practice'||state.paused)return result;
            const tick=state.tick;
            function take(label,actual){
              if(liveCapture.frames[label])return;
              liveCapture.frames[label]={actual,painted:livePaint,tick,mode:state.mode,wave:state.wave,
                build:config.build,session:state.session,canvas:r.canvas.toDataURL('image/png')};
            }
            const sweep=state.sweeps.find(a=>a.start<=tick&&tick<a.end);
            if(sweep&&livePaint.sectors.length)take('spammer-sector',{sweep,cd:me.secondary_until});
            for(const line of state.field.lines){
              if(!['beam','overdrive'].includes(line.kind))continue;
              const length=Math.hypot(line.end[0]-line.start[0],line.end[1]-line.start[1]);
              if(line.kind==='beam'&&length>=759)take('compiler-primary',{line,length});
              if(line.kind==='overdrive'&&length>760&&livePaint.beamGlow.length)
                take('compiler-overdrive',{line,length,active:me.kit.active});
            }
            if(liveCapture.agentAfter!==undefined&&tick>=liveCapture.agentAfter){
              const units=state.field.units.filter(u=>!u.turret&&u.owner===me.id);
              if(units.some(u=>!u.agent_kind)&&units.some(u=>u.agent_kind===5))
                take('orchestrator-scaled-agent',{units});
              if(units.some(u=>!u.agent_kind)&&units.some(u=>u.agent_kind===1))
                take('orchestrator-super-agent',{units});
            }
            return result;
          };
          liveCapture.enabled=true;
        });
        await run(page);
        const frames=await page.evaluate(()=>liveCapture.frames);
        assert.deepEqual(errors,[]);
        for(const [name,frame] of Object.entries(frames)){
          const data=Buffer.from(frame.canvas.split(',')[1],'base64');
          assert.ok(data.length>20000,name+' contains visible pixels');
          fs.writeFileSync(join(out,name+'.png'),data);
          delete frame.canvas;
          rows.push({name,...frame});
        }
      }catch(err){
        if(errors.length)throw new Error('live page errors: '+errors.join('; '),{cause:err});
        throw err;
      }finally{await page.close();server.kill();}
    }
    const wait=(page,label)=>page.waitForFunction(label=>!!liveCapture.frames[label],label,{timeout:10000});
    // Hold a normal pointer press across input samples. A zero-duration click
    // can be shorter than a loaded software-rendering client's sample time.
    const right=page=>page.mouse.click(1060,384,{button:'right',delay:350});
    // Normal campaign: real click, natural map/player/monster state.
    // Only retry an unobserved short-lived paint, in a fresh normal room
    // with an actual pointer click. Assertions remain outside the retry gate.
    for(let attempt=1;attempt<=3;attempt++){
      let missedPaint=false;
      // A smaller supported viewport gives a loaded SwiftShader runner a
      // fair chance to paint the 27-tick cast. Geometry is identical in world space.
      const viewport=attempt===1?{width:1366,height:768}:{width:960,height:540};
      try{
        await room('campaign',0,async page=>{
          await page.mouse.move(Math.round(viewport.width*.776),Math.round(viewport.height/2));
          await page.mouse.down({button:'right'});
          try{
            await page.waitForFunction(()=>!!liveCapture.firstSweep,null,{polling:25,timeout:5000});
          }finally{await page.mouse.up({button:'right'});}
          const first=await page.evaluate(()=>liveCapture.firstSweep);
          assert.equal(first.sweep.end-first.sweep.start,27);
          assert.equal(first.sweep.length,250);
          assert.equal(first.sweep.half_width,100);
          assert.ok(first.cd>first.sweep.end);
          console.log('Actual sweep packet',JSON.stringify(first),'viewport',viewport.width);
          try{await wait(page,'spammer-sector');}
          catch(err){if(err.name==='TimeoutError')missedPaint=true;throw err;}
          const f=await page.evaluate(()=>liveCapture.frames['spammer-sector']);
          const s=f.actual.sweep;
          assert.equal(s.end-s.start,27);
          assert.equal(s.length,250);
          assert.equal(s.half_width,100);
          assert.equal(f.painted.sectors[0].radius,s.length);
          assert.ok(Math.abs(f.painted.sectors[0].arc-2*Math.asin(s.half_width/s.length))<1e-8);
          assert.ok(f.actual.cd>s.end);
          assert.equal(s.start,first.sweep.start);
        },viewport);
        break;
      }catch(err){
        if(!missedPaint||err.name!=='TimeoutError'||attempt===3)throw err;
        console.warn('Missed a short live sweep paint; new campaign',attempt+1);
      }
    }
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
      await page.waitForFunction(()=>state.field.units.some(u=>!u.turret&&!u.agent_kind));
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
      await page.waitForFunction(()=>state.field.units.some(u=>!u.turret&&!u.agent_kind));
      await page.keyboard.press('F2');
      await page.selectOption('#talent','orchestrator.boss.010');
      await page.click('#give');
      await page.waitForFunction(()=>state.field.units.some(u=>u.agent_kind===1));
      await page.keyboard.press('F2');
      const tick=await page.evaluate(()=>state.tick);
      await page.evaluate(tick=>liveCapture.agentAfter=tick+24,tick);
      await wait(page,'orchestrator-super-agent');
      const f=await page.evaluate(()=>liveCapture.frames['orchestrator-super-agent']);
      const u=f.actual.units.find(u=>u.agent_kind===1);
      assert.equal(f.painted.agents.find(v=>v.id===u.id).key,'superAgent');
    });
    assert.equal(rows.filter(r=>r.mode==='campaign').length,4);
    assert.ok(rows.some(r=>r.name==='orchestrator-super-agent'&&r.mode==='sandbox'));
    fs.writeFileSync(join(out,'actual-live-visuals.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real campaign LMB/RMB casts: curved sweep, extended full beam, distinct Scaling agent; actual sandbox legendary');
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
