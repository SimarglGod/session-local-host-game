// The same hostile shot should visibly announce a quarter turn and then turn.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/bezumets';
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
    await page.waitForFunction(()=>state?.phase==='practice'&&me.class===0);
    await page.waitForFunction(()=>G.render.mode==='webgl2'&&G.render.inst>0&&lastFrame>0);
    assert.equal(await page.evaluate(()=>{
      const f=document.querySelector('#scenario').elements;
      f.enemy.value='bezumets'; f.enemy.onchange();
      return f.attack.querySelector('option[value="3"]')?.textContent;
    }),'Умножение на j');
    const prev=await page.evaluate(()=>{
      const r=G.render, original=r.spr, ink=r.col('#b9a2ff');
      window.complexTurnPainted=[];
      r.spr=function(sprite,x,y,w,h,angle,color,...rest){
        if(color===ink&&complexTurnPainted.at(-1)!==state.tick){
          complexTurnPainted.push(state.tick);
          if(!window.firstComplexPaint){
            const count=state.field.lines.filter(l=>l.kind==='teacher_j_after').length;
            window.firstComplexPaint={count,tick:state.tick,painted:state.tick};
          }
        }
        return original.call(this,sprite,x,y,w,h,angle,color,...rest);
      };
      const session=state.session;
      window.turnSamples=[];
      let pausedAtWarning=false;
      const ticker=setInterval(()=>{
        if(state.session===session)return;
        if(state.tick>100){clearInterval(ticker);return;}
        if(turnSamples.at(-1)?.tick===state.tick)return;
        const shots=state.bullets.filter(b=>b.kind==='hostile').map(({id,vx,vy})=>({id,vx,vy}));
        const lines=state.field.lines.map(l=>l.kind);
        turnSamples.push({tick:state.tick,shots,mode:G.render.mode,lines});
        if(!pausedAtWarning&&lines.includes('teacher_j_after')){
          pausedAtWarning=true;
          command('pause',{value:true});
        }
      },8);
      command('scenario',{case:{map:'campus',count:1,enemy:'bezumets',point:[me.x-330,me.y],
        wave:4,seed:211,difficulty:1,attack:3}});
      return session;
    });
    const first=await page.waitForFunction(prev=>{
      if(!state||state.session===prev)return false;
      for(const row of turnSamples){
        if(row.tick>=36)break;
        const shot=row.shots.find(b=>b.vy< -220&&Math.abs(b.vx)<80);
        if(shot)return {...shot,tick:row.tick,mode:row.mode};
      }
      return false;
    },prev,{polling:10,timeout:9000}).then(h=>h.jsonValue()).catch(async error=>{
      throw new Error(JSON.stringify(await page.evaluate(()=>({
        session:state?.session,tick:state?.tick,phase:state?.phase,
        enemy:state?.enemies.map(e=>[e.art,e.x,e.y]),status:document.querySelector('#status').textContent,
        opening:turnSamples.slice(0,4)
      }))),{cause:error});
    });
    assert.equal(first.mode,'webgl2');
    const changed=page.waitForFunction(first=>{
      const shot=state.bullets.find(b=>b.id===first.id);
      return shot&&Math.hypot(shot.vx+first.vy,shot.vy-first.vx)<0.05&&
        {id:shot.id,tick:state.tick,vx:shot.vx,vy:shot.vy,x:shot.x,y:shot.y,painted:complexTurnPainted.slice()};
    },first,{polling:10}).then(h=>h.jsonValue());
    const warning=await page.waitForFunction(()=>window.firstComplexPaint&&state.paused&&window.firstComplexPaint,
      null,{polling:10,timeout:9000}).then(h=>h.jsonValue()).catch(async error=>{
      const trace=await page.evaluate(()=>({painted:complexTurnPainted,errors:document.querySelector('#status').textContent,
        turnSamples:turnSamples.map(({tick,shots,lines})=>[tick,shots.length,lines])}));
      throw new Error(JSON.stringify(trace),{cause:error});
    });
    await page.screenshot({path:join(out,'j-warning.png')});
    await page.evaluate(()=>command('pause',{value:false}));
    const turned=await changed;
    assert.ok(warning.painted>=36&&warning.painted<59);
    assert.ok(turned.tick>=59&&turned.tick>warning.painted);
    assert.equal(turned.id,first.id);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'bezumets-turn-webgl.json'),JSON.stringify({first,warning,turned},null,2)+'\n');
    console.log('PASS Bezumets: painted warning and delta keeps the same turning shot');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
