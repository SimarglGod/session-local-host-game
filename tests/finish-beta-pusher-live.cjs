// Exercise the shipped client via an ordinary live room and physical pointer
// input. The public F2 sandbox supplies a stationary 26 HP target; no private
// server state, replay packets, fake damage, or synthesized screenshots.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta-pusher-live';
fs.mkdirSync(out,{recursive:true});
const savePaint=(file,row)=>{
  assert.ok(row.png?.startsWith('data:image/png;base64,'));
  fs.writeFileSync(join(out,file),Buffer.from(row.png.split(',')[1],'base64'));
  delete row.png;
  return {...row,file};
};
const verifyArc=(frame,withRing)=>{
  const arc=frame.fronts.find(w=>!w.circle),ring=frame.fronts.find(w=>w.circle);
  assert.ok(arc);
  assert.equal(!!ring,withRing);
  const [x,y]=arc.origin,d=arc.d,w=arc.width,a=arc.angle,c=Math.cos(a),s=Math.sin(a);
  const sag=Math.min(w*0.65,d),radius=(w*w+sag*sag)/(2*sag);
  const cx=x+c*(d-radius),cy=y+s*(d-radius);
  const points=frame.crest.flatMap(v=>[-1,1].map(sign=>[
    v.x+sign*Math.cos(v.a)*v.w/2,v.y+sign*Math.sin(v.a)*v.w/2
  ]));
  assert.ok(points.length>=16);
  for(const [u,v] of points)
    assert.ok(Math.abs(Math.hypot(u-cx,v-cy)-radius)<0.02,'crest disagrees with physical arc');
  const along=points.map(([u,v])=>(u-x)*c+(v-y)*s);
  assert.ok(Math.abs(Math.min(...along)-(d-sag))<0.02);
  assert.ok(Math.max(...along)>d-2);
  assert.ok(Math.max(...along)-Math.min(...along)>45,'directional arc too shallow');
  assert.equal(frame.rings.length,withRing?1:0);
  if(withRing){
    assert.deepEqual(frame.rings[0].center,ring.origin);
    assert.ok(Math.abs(frame.rings[0].width-ring.d*128/63)<0.01);
    assert.ok(frame.rings[0].order<frame.crest[0].order,'full ring must not obscure the aimed front');
  }
};
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
    args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
  const rows=[];
  try{
    for(const mode of ['webgl2','canvas2d']){
      // A slow software compositor can miss a short-lived visual even when
      // the authoritative cast occurred. Retry only a missed paint witness
      // in a fresh public sandbox; never retry geometry/damage assertions.
      for(let attempt=1;attempt<=3;attempt++){
      const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
      let page,paintTimeout=false;
      const errors=[];
      try{
        const address=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
        page=await browser.newPage({viewport:{width:1366,height:768},acceptDownloads:true});
        page.on('pageerror',err=>errors.push(err.message));
        await page.goto(address+(mode==='canvas2d'?'?canvas':''));
        await page.selectOption('#modeChoice','sandbox');
        await page.waitForFunction(()=>state?.mode==='sandbox');
        await page.locator('.slot').nth(6).click();
        await page.click('#ready');
        await page.click('#start');
        await page.waitForFunction(mode=>state?.phase==='practice'&&me.class===6&&G.render.mode===mode&&lastFrame>0,mode);
        const initial=await page.evaluate(()=>({x:me.x,y:me.y,session:state.session}));
        // The F2 scenario command is exactly the same public WebSocket
        // request emitted by the scenario form (not a private fixture).
        // Avoid unrelated flaky menu visibility during session resets.
        // The target lies behind the player's aim, in clear campus geometry.
        const scenario={enemy:'reptiloid',wave:1,seed:211,map:'campus',difficulty:1,count:1,
          point:[Math.round(initial.x-260),Math.round(initial.y-140)],hp:null,armor:0,
          shield:null,phase:0,attack:null,stationary:true,trace:true};
        await page.evaluate(c=>command('scenario',{case:c}),scenario);
        await page.waitForFunction(session=>state.session>session&&state.enemies.length===1&&state.enemies[0].hp===26,initial.session);
        await page.evaluate(()=>{
          const r=G.render,original=r.spr,scene=Scene.paint,A=G.atlas;
          window.pusherLive={goal:null,shot:null,timeline:[]};
          let drawing=null;
          r.spr=function(sprite,x,y,w,h,a,color,alpha,...rest){
            if(drawing){
              const order=++drawing.order;
              if(color?.css==='#e3fff8'&&sprite===A.sprites.white&&h===4)
                drawing.crest.push({x,y,w,a,order});
              if(color?.css==='#9cc9ff'&&sprite===A.sprites.auraEdge)
                drawing.rings.push({center:[x,y],width:w,order});
            }
            return original.call(this,sprite,x,y,w,h,a,color,alpha,...rest);
          };
          Scene.paint=function(...args){
            drawing={order:0,crest:[],rings:[]};
            const result=scene.apply(this,args);
            const live=window.pusherLive;
            const hp=state.enemies[0]?.hp??0;
            if(live.timeline.at(-1)?.tick!==state.tick)live.timeline.push({tick:state.tick,hp,
              stock:me.kit.stock,fronts:state.field.fronts.length});
            const fronts=state.field.fronts;
            const arc=fronts.find(f=>!f.circle&&f.d>=130&&f.d<=320);
            const ring=fronts.find(f=>f.circle);
            if(live.goal&&arc&&!!ring===(live.goal==='pair')&&drawing.crest.length>=8&&
                drawing.rings.length===(ring?1:0)&&fronts.length===(ring?2:1)){
              live.shot={tick:state.tick,fronts:structuredClone(fronts),crest:drawing.crest,
                rings:drawing.rings,hp,renderer:r.mode,
                png:r.canvas.toDataURL('image/png')};
              live.goal=null;
            }
            drawing=null;
            return result;
          };
          window.pusherLive.goal='arc';
        });
        const waitPaint=async()=>{
          try{return await page.waitForFunction(()=>pusherLive.shot,{},{timeout:10000}).then(h=>h.jsonValue());}
          catch(err){if(err.name==='TimeoutError')paintTimeout=true;throw err;}
        };
        // Default attack: actual left mouse press and release via the canvas.
        await page.mouse.move(990,384);
        await page.mouse.down({button:'left'});
        const alone=await waitPaint();
        await page.mouse.up({button:'left'});
        verifyArc(alone,false);
        const arcShot=savePaint(mode+'-live-primary.png',alone);
        console.log(mode,'primary live arc verified',alone.tick);
        await page.waitForFunction(()=>state.field.fronts.length===0&&state.enemies[0]?.hp===26);
        // Repeat official scenario (clears charges and restores HP), then
        // grant through the same public command emitted by the F2 button.
        const pre=await page.evaluate(()=>state.session);
        await page.evaluate(c=>command('scenario',{case:c}),scenario);
        await page.waitForFunction(prev=>state.session>prev&&state.enemies.length===1&&state.enemies[0].hp===26,pre);
        const talent=await page.evaluate(()=>config.playable.find(c=>c.id==='pusher.wave.006').effect);
        assert.match(talent,/20%/);
        await page.evaluate(()=>command('grant',{player:me.id,talent:'pusher.wave.006'}));
        await page.waitForFunction(()=>me.levels['pusher.wave.006']===1);
        await page.evaluate(()=>{
          pusherLive.timeline=[];
          pusherLive.shot=null;
          pusherLive.goal='pair';
        });
        await page.mouse.move(990,384);
        await page.mouse.down({button:'left'});
        const pair=await waitPaint();
        verifyArc(pair,true);
        const pairShot=savePaint(mode+'-live-arc-ring.png',pair);
        console.log(mode,'live arc + ring verified',pair.tick);
        await page.waitForFunction(()=>state.enemies.length===0,null,{timeout:10000});
        await page.mouse.up({button:'left'});
        const samples=await page.evaluate(()=>pusherLive.timeline);
        // The F2 downloadable journal proves measured, server-side actual
        // damage. A 26 HP enemy outside the aimed arc now survives 3 casts.
        const [download]=await Promise.all([page.waitForEvent('download'),page.evaluate(()=>command('report'))]);
        const path=join(out,mode+'-live-journal.json');
        await download.saveAs(path);
        const journal=JSON.parse(fs.readFileSync(path,'utf8'));
        const hits=journal.events.filter(v=>v.kind==='enemy_hit').map(v=>({tick:v.tick,amount:v.amount}));
        const raw=journal.events.filter(v=>v.kind==='impact').map(v=>v.raw);
        assert.equal(journal.dropped,0);
        assert.equal(journal.incomplete,false);
        assert.deepEqual(hits.map(v=>v.amount),[8,8,8,2]);
        assert.deepEqual(raw,[8,8,8,8]);
        assert.deepEqual(errors,[]);
        rows.push({mode,initial,talent,arcShot,pairShot,samples,hits,raw,attempt});
        break;
      }catch(err){
        if(!paintTimeout||errors.length||attempt===3)throw err;
        console.warn(mode,'missed the live paint witness; new sandbox',attempt+1);
        if(page)await page.mouse.up({button:'left'}).catch(()=>{});
      }finally{await page?.close();server.kill();}
      }
    }
  }finally{await browser.close();}
  fs.writeFileSync(join(out,'beta-pusher-live.json'),JSON.stringify(rows,null,2)+'\n');
  console.log('PASS natural pointer-held Pusher arcs and 20% full-ring damage, both real renderers');
})().catch(err=>{console.error(err);process.exitCode=1;});
