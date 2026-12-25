// Eight real clients share one sandbox. Geometry checks apply to visible
// HUD elements, with chat open. This is not a GPU performance benchmark.
const {chromium}=require('playwright');
const {captureReplay}=require('./capture-replay.cjs');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/layout';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]});
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    const pages=[],errors=[],rows=[];
    for(let i=0;i<8;i++){
      const p=await browser.newPage({viewport:{width:1280,height:720},deviceScaleFactor:i%2?1.25:1});
      pages.push(p);
      p.on('pageerror',err=>errors.push(err.message));
      await p.goto(url+'?canvas');
      if(i===0){
        await p.selectOption('#modeChoice','sandbox');
        await p.waitForFunction(()=>state?.mode==='sandbox');
      }
      await p.locator('.slot').nth(i).click();
      await p.click('#display summary');
      await p.selectOption('#fpsLimit','10');
      await p.selectOption('#sceneScale','0.5');
      await p.keyboard.press('Escape');
      await p.click('#ready');
      await p.waitForFunction(()=>me.ready);
    }
    const host=pages[0];
    await host.click('#start');
    await host.waitForFunction(()=>state?.phase==='practice');
    await host.evaluate(()=>command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}}));
    await host.waitForFunction(()=>state.session===3&&state.players.length===8);
    await host.evaluate(()=>command('talk',{body:'Подходим к разработчику. Нужна помощь у южного входа.',help:false}));
    for(const [width,height] of [[1280,720],[1366,768],[1920,1080]]){
      await Promise.all(pages.map(p=>p.setViewportSize({width,height})));
      for(const preset of ['low','medium','high']){
        await Promise.all(pages.map(async(p,i)=>{
          await p.selectOption('#quality',preset);
          await p.keyboard.press('Enter');
          await p.waitForSelector('#chat',{state:'visible'});
          await p.waitForTimeout(330);
          const row=await p.evaluate(()=>{
            const rect=id=>{
              const el=document.getElementById(id);
              if(!el.getClientRects().length)return null;
              const {left,top,right,bottom}=el.getBoundingClientRect();
              return [left,top,right,bottom];
            };
            const box=rect('gauges');
            const fields=['player','developer','chat','messages','timing','minimap','rescue','team','hint','status'];
            const boxes=Object.fromEntries(fields.map(id=>[id,rect(id)]));
            const overlaps=fields.filter(id=>{
              const b=boxes[id];
              return b&&Math.max(box[0],b[0])<Math.min(box[2],b[2])&&Math.max(box[1],b[1])<Math.min(box[3],b[3]);
            });
            return {role:me.class,players:state.players.filter(p=>p.online).length,resumes,quality:$('quality').value,
              size:[innerWidth,innerHeight],ratio:devicePixelRatio,tick:state.tick,box,boxes,overlaps};
          });
          rows.push(row);
          assert.equal(row.role,i);
          assert.equal(row.quality,preset);
          assert.equal(row.players,8);
          assert.equal(row.resumes,0);
          assert.ok(row.boxes.chat&&row.boxes.player&&row.boxes.developer);
          assert.ok(row.box[0]>=0&&row.box[1]>=0&&row.box[2]<=width&&row.box[3]<=height);
          if(width===1280&&preset==='high')await captureReplay(p,join(out,'chat-'+i+'.png'));
          await p.keyboard.press('Escape');
        }));
        console.log(width,preset,rows.length);
      }
    }
    rows.sort((a,b)=>a.size[0]-b.size[0]||a.quality.localeCompare(b.quality)||a.role-b.role);
    fs.writeFileSync(join(out,'layout.json'),JSON.stringify(rows,null,2)+'\n');
    assert.equal(rows.length,72);
    assert.deepEqual(rows.flatMap(r=>r.overlaps),[]);
    assert.deepEqual(errors,[]);
    console.log('PASS 8 classes × 3 sizes × 3 presets');
  }finally{await browser.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
