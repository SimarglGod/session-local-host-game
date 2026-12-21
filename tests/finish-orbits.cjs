// Exercise a playable (non-saturated) build through real browser controls.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/orbits';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const browser=await chromium.launch();
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]});
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    page.setDefaultTimeout(25000);
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.goto(url+'?canvas');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').nth(2).click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice');
    const build=[[4,1],[15,1],[5,1],[6,1],[7,1],[8,1],[9,1],[10,1],[11,1],[12,1],[13,1],
      [16,1],[17,1],[18,1],[19,1],[20,1],[22,1],[23,1],[24,1],[25,1],[26,1],[28,1],[29,1],[30,1]];
    const data=[];
    const capture=async name=>{
      const row=await page.evaluate(()=>({
        tick:state.tick,session:state.session,resumes,levels:me.levels,
        balls:state.field.shapes.filter(x=>x.orb).length,
        bars:state.field.shapes.filter(x=>!x.orb).length,
        sizes:[...new Set(state.field.shapes.map(x=>x.r))],
        cancel:state.field.shapes.every(x=>x.cancel),
        arcs:state.field.lines.filter(x=>x.kind==='arc').length,
        rings:state.field.rings.map(x=>({r:x.r,count:x.count||1,returning:x.returning,n:1+(x.others?.length||0)})),
        boost:me.boost_until>state.tick,aura:me.aura,
      }));
      console.log(name,row.balls,row.bars,row.tick);
      data.push({name,...row});
      assert.equal(row.resumes,0);
      await page.screenshot({path:join(out,name+'.png')});
      return row;
    };
    for(const reverse of [false,true]){
      console.log('order',reverse);
      const old=await page.evaluate(()=>{
        command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}});
        return state.session;
      });
      await page.waitForFunction(s=>state.session!==s&&state.phase==='practice',old);
      const select=async rows=>{
        const ids=rows.map(([id,n])=>['context.wave.'+String(id).padStart(3,'0'),n]);
        await page.evaluate(rows=>{
          for(const [talent,level] of rows)command('level',{player:me.id,talent,level,prepare:false});
        },ids);
        await page.waitForFunction(rows=>rows.every(([k,v])=>me.levels[k]===v),ids);
      };
      await select(reverse?[...build.slice(0,2),...build.slice(2).reverse()]:build);
      await page.waitForFunction(()=>state.field.lines.filter(x=>x.kind==='arc').length===16);
      const row=await capture(reverse?'reverse':'base');
      assert.deepEqual([row.balls,row.bars,row.arcs,row.cancel],[8,8,16,true]);
      assert.deepEqual(row.sizes,[21.6,15]);
      await page.mouse.click(840,265);
      await page.waitForFunction(()=>state.field.rings.length&&me.aura>180);
      const primary=await capture('primary-'+Number(reverse));
      assert.ok(primary.rings.some(r=>r.n===8));
      await page.mouse.click(840,265,{button:'right'});
      await page.keyboard.press('Shift');
      await page.waitForFunction(()=>state.field.shapes.length===24&&me.boost_until>state.tick);
      const over=await capture('overload-'+Number(reverse));
      assert.deepEqual([over.balls,over.bars,over.boost],[8,16,true]);
      await select([[14,1],[27,1]]);
      await page.waitForFunction(()=>state.field.shapes.filter(x=>x.orb).length===4&&
        state.field.shapes.filter(x=>!x.orb).length===8).catch(async err=>{console.log(await page.evaluate(()=>[state.tick,me.levels,state.field.shapes.length,me.aura]));throw err;});
      await capture('fusion-'+Number(reverse));
      await select([[1,5],[2,5],[3,1],[21,5],[31,1],[32,1],[33,1],[34,1],[35,7],[36,7],[37,7],[38,1]]);
      await page.keyboard.down('d');
      await page.waitForFunction(()=>state.field.echoes.length>0);
      await page.keyboard.up('d');
      await page.waitForFunction(()=>state.field.rings.some(w=>w.count>1));
      await page.waitForFunction(()=>state.field.rings.some(w=>w.returning));
      const late=await capture('return-'+Number(reverse));
      assert.equal(Object.keys(late.levels).length,38);
    }
    assert.deepEqual(data[0].levels,data[5].levels);
    assert.deepEqual(data[4].levels,data[9].levels);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'actions.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS Context: two acquisition orders, arcs, fire, overload, Shift, fusion, expiry');
  }finally{await browser.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
