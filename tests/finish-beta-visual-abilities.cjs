// Paint the actual Rust beta geometry snapshots in the two supported renderers.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta-visual-abilities';
const replay=JSON.parse(fs.readFileSync(process.env.SESSION_BETA_VISUAL_REPLAY,'utf8'));
const labels=['sweep-sector','compiler-primary','compiler-overdrive','orchestrator-special-agent'];
assert.deepEqual(replay.slice(1).map(s=>s.replay_label),labels);
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const rows=[];
    for(const [mode,fail] of [['webgl2',false],['canvas2d',false],['webgl2',true]]){
      const page=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[];let failures=0;
      page.on('pageerror',err=>errors.push(err.message));
      await page.route('**/replay.json',r=>r.fulfill({json:replay}));
      if(fail)await page.route('**/assets/summons/orchestrator_super_agent.svg',r=>{failures++;return r.abort();});
      await page.goto(url+'?replay'+(mode==='canvas2d'?'&canvas':''));
      await page.waitForFunction(mode=>state?.replay_label==='sweep-sector'&&G.render.mode===mode&&lastFrame>0,mode,{timeout:20000});
      await page.evaluate(()=>{
        const r=G.render,original=r.spr,sector=r.sector,paint=Scene.paint,A=G.atlas;
        r.sector=function(x,y,radius,angle,arc,color,alpha){
          if(color.css==='#ff5f55')visualBeta.sectors.push({x,y,radius,angle,arc});
          return sector.apply(this,arguments);
        };
        r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
          if(sprite===A.sprites.white&&['#ff9b46','#ff471f'].includes(color.css)){
            const line=state.field.lines.find(l=>['beam','overdrive'].includes(l.kind));
            if(line&&Math.hypot((line.start[0]+line.end[0])/2-x,(line.start[1]+line.end[1])/2-y)<0.02)
              visualBeta.beams.push({color:color.css,width:h});
          }
          if(state.replay_label==='orchestrator-special-agent'){
            const unit=state.field.units.find(u=>Math.hypot(u.x-x,u.y-y)<0.02);
            if(unit&&['agent','superAgent','ag4'].includes(sprite?.name))
              visualBeta.agents.push({id:unit.id,key:sprite.name,width:w});
            if(unit?.agent_kind===1&&sprite===A.sprites.glow&&color.css==='#dca2ff')
              visualBeta.specialGlow=true;
          }
          return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
        };
        Scene.paint=function(...args){
          window.visualBeta={label:state.replay_label,sectors:[],beams:[],agents:[]};
          return paint.apply(this,args);
        };
      });
      if(fail)assert.equal(failures,1);
      const data=[];
      for(const [i,label] of labels.entries()){
        await page.selectOption('#frame',{index:i});
        await page.waitForFunction(label=>visualBeta?.label===label&&
          (label==='sweep-sector'?visualBeta.sectors.length:
            label.startsWith('compiler')?visualBeta.beams.length:visualBeta.agents.length===2),
          label,{timeout:15000});
        const frame=await page.evaluate(()=>({
          actual:{sweeps:state.sweeps,lines:state.field.lines.filter(l=>['beam','overdrive'].includes(l.kind)),
            units:state.field.units.map(u=>({id:u.id,kind:u.agent_kind||0}))},painted:visualBeta
        }));
        if(i===0){
          assert.equal(frame.painted.sectors.length,1);
          const s=frame.actual.sweeps[0],p=frame.painted.sectors[0];
          assert.equal(p.radius,s.length);
          assert.equal(p.angle,s.angle);
          assert.ok(Math.abs(p.arc-2*Math.asin(s.half_width/s.length))<1e-8);
        }else if(i<3){
          const width=i===1?16:58;
          assert.equal(frame.actual.lines[0].width,width);
          assert.ok(frame.painted.beams.some(b=>b.width===width));
        }else{
          const special=frame.actual.units.find(u=>u.kind===1);
          const regular=frame.actual.units.find(u=>u.kind===0);
          const a=frame.painted.agents.find(u=>u.id===special.id);
          const b=frame.painted.agents.find(u=>u.id===regular.id);
          assert.equal(a.key,'superAgent');
          assert.equal(b.key,'agent');
          assert.ok(frame.painted.specialGlow);
        }
        const file=mode+(fail?'-fallback':'')+'-'+label+'.png';
        await captureReplay(page,join(out,file));
        data.push({label,frame,file});
      }
      assert.deepEqual(errors,[]);
      rows.push({mode,fail,data});
      await page.close();
    }
    fs.writeFileSync(join(out,'beta-visual-abilities.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS actual circle-sector Sweep, 58 px Full Compilation, procedural special agent, even without the old SVG');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
