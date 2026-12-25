// Confirm a real homework cast paints its authored pulse and delivery links.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/homework';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try {
    const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.goto(address);
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===0&&G.render.mode==='webgl2'&&lastFrame>0);
    const prev=await page.evaluate(()=>{
      const r=G.render, original=r.spr;
      const pulse=r.col('#bf9df9'), link=r.col('#ecd7ff');
      window.homeworkPaint={};
      window.homeworkFirst=null;
      // Keep pulse/link observations keyed by their shared actual cast deadline.
      // A late frame may show a pulse from cast N and the next link from N+1.
      const byCast=new Map();
      const practice=state.session;
      ws.addEventListener('message',()=>{
        if(state?.session===practice)return;
        const firstPulse=state.field?.lines?.filter(l=>l.kind==='homework_pulse')||[];
        if(!window.homeworkFirst&&firstPulse.length){
          window.homeworkFirst={tick:state.tick,until:Math.max(...firstPulse.map(l=>l.until)),count:firstPulse.length};
        }
        if(window.homeworkEarly||state.tick<32||state.tick>120)return;
        // Observe the same inbound snapshot before the test driver can lag behind it.
        window.homeworkEarly={
          tick:state.tick,
          enemyCount:state.enemies.filter(e=>e.art==='homework').length,
          lines:state.field.lines.filter(l=>l.kind.startsWith('homework_')).length,
          painted:byCast.size,
        };
      });
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        if(state&&(color===pulse||color===link)){
          const key=color===pulse?'pulse':'link';
          if(!homeworkPaint.pulse||!homeworkPaint.link){
            const lines=state.field.lines.filter(l=>l.kind==='homework_'+key);
            const until=Math.max(...lines.map(l=>l.until));
            const castUntil=until+(key==='link'?16:0);
            if(!byCast.has(castUntil))byCast.set(castUntil,{});
            const pair=byCast.get(castUntil);
            const near=(a,b)=>Math.abs(a-b)<0.001;
            // Small links are possible when the two mobile sources nearly
            // meet. Match the actual server endpoints in this render frame;
            // don't require an unrelated minimum length of ten world units.
            const expected=lines.find(l=>{
              if(key==='pulse')return near(x,l.start[0])&&near(y,l.start[1]);
              const [x0,y0]=l.start,[x1,y1]=l.end;
              return near(x,(x0+x1)/2)&&near(y,(y0+y1)/2)&&
                near(w,Math.hypot(x1-x0,y1-y0))&&near(h,l.width);
            });
            if(!pair[key])pair[key]={
              tick:state.tick,x,y,w,h,alpha,kind:color===pulse?'ring':'segment',
              sprite:color===pulse?sprite===G.atlas.sprites.ring:sprite===G.atlas.sprites.white,
              live:lines.length,until,
              expected:expected||null,
            };
            if(pair.pulse&&pair.link){
              window.homeworkPaint=pair;
              // Freeze the captured draw, without waiting for another driver round trip.
              queueMicrotask(()=>command('pause',{value:true}));
            }
          }
        }
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
      command('scenario',{case:{map:'campus',count:2,enemy:'homework',
        point:[me.x+255,me.y],wave:1,seed:211,difficulty:1,trace:true}});
      return state.session;
    });
    await page.waitForFunction(prev=>state.session!==prev&&Boolean(window.homeworkEarly),prev);
    const early=await page.evaluate(()=>window.homeworkEarly);
    assert.ok(early.tick>=32&&early.tick<=120);
    assert.equal(early.enemyCount,2);
    assert.equal(early.lines,0);
    assert.equal(early.painted,0);
    await page.waitForFunction(()=>homeworkPaint.pulse&&homeworkPaint.link);
    await page.waitForFunction(()=>state.paused);
    await page.screenshot({path:join(out,'pulse.png')});
    const paint=await page.evaluate(()=>({...homeworkPaint,mode:G.render.mode}));
    // A slow software GPU can render the next authentic cast instead of the
    // first. The inbound packets, not the compositor, prove the first cast's
    // authored timing; the captured paint must still prove a live cast.
    const first=await page.evaluate(()=>window.homeworkFirst);
    assert.ok(first&&first.until>=160&&first.until<=168&&first.count===2,JSON.stringify({first}));
    assert.ok(first.tick>=128&&first.tick<first.until,JSON.stringify({first}));
    assert.equal(paint.mode,'webgl2');
    assert.ok(paint.pulse.sprite&&paint.link.sprite);
    // A rendered pulse can validly appear after the briefer link expires,
    // depending on the frame scheduler. Use the actual cast deadlines rather
    // than a guessed common end tick, and still reject any stale/wrong cast.
    const active=effect=>effect.tick>=128&&effect.tick<effect.until;
    assert.ok(active(paint.pulse)&&active(paint.link),JSON.stringify(paint));
    assert.ok(paint.pulse.w>470&&paint.pulse.alpha>0);
    fs.writeFileSync(join(out,'homework-capture.json'),JSON.stringify({early,first,paint},null,2)+'\n');
    assert.ok(paint.link.expected&&paint.link.w>0&&paint.link.h===3&&paint.link.alpha>0,
      JSON.stringify(paint.link));
    assert.ok(paint.pulse.expected,JSON.stringify(paint.pulse));
    assert.equal(paint.pulse.live,2);
    assert.equal(paint.link.live,2);
    assert.equal(paint.pulse.until-paint.link.until,16);
    const pulseUntil=paint.pulse.until;
    assert.ok(pulseUntil>=first.until,JSON.stringify({pulseUntil,first}));
    await page.evaluate(()=>command('pause',{value:false}));
    // Compare the expired cast, not the next valid cast after a slow browser resumes.
    const expiry=await page.waitForFunction(until=>{
      if(state.tick<until+4)return false;
      const lines=state.field.lines.filter(l=>l.kind.startsWith('homework_'));
      const stale=lines.filter(l=>l.until<=until);
      return {tick:state.tick,pulseUntil:until,remaining:lines.map(l=>[l.kind,l.until]),stale:stale.length};
    },pulseUntil,{polling:25,timeout:8000});
    const expired=await expiry.jsonValue();
    await expiry.dispose();
    fs.writeFileSync(join(out,'homework-webgl.json'),JSON.stringify({early,first,paint,expired},null,2)+'\n');
    assert.equal(expired.stale,0,JSON.stringify(expired));
    assert.deepEqual(errors,[]);
    console.log('PASS Homework: live WebGL support range, links and expiration');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
