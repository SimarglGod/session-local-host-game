// Confirm a live phase toggle changes the same monster's rendered body and aura.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/imaginary';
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
      window.imaginaryPaint={};
      const index=config.roster.findIndex(t=>t.key==='imaginary');
      let pendingRing=null;
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        const e=state?.enemies.find(e=>e.art==='imaginary');
        if(e&&color===r.col('#c7a6ff')&&sprite===G.atlas.sprites.ring&&alpha===0.82){
          pendingRing={x,y};
        }
        if(e&&sprite===G.atlas.sprites['et'+index]){
          const key=alpha===0.68?'ghost':'solid';
          const ring=Boolean(pendingRing&&pendingRing.x===x&&pendingRing.y===y);
          if(!imaginaryPaint[key]&&state.tick>=(key==='ghost'?28:175)){
            imaginaryPaint[key]={tick:state.tick,id:e.id,alpha,color,hp:e.hp,ring,spectral:e.spectral===true};
          }
          pendingRing=null;
        }
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
      command('scenario',{case:{map:'campus',count:1,enemy:'imaginary',point:[me.x+240,me.y],
        wave:1,seed:211,difficulty:1,trace:true}});
      return state.session;
    });
    const pauseAt=async kind=>{
      await page.waitForFunction(({kind,prev})=>state.session!==prev&&imaginaryPaint[kind]?.tick>=(kind==='ghost'?28:175),{kind,prev});
      await page.evaluate(()=>command('pause',{value:true}));
      await page.waitForFunction(()=>state.paused);
      await page.screenshot({path:join(out,kind+'.png')});
      const paint=await page.evaluate(kind=>({...imaginaryPaint[kind],mode:G.render.mode}),kind);
      await page.evaluate(()=>command('pause',{value:false}));
      return paint;
    };
    const ghost=await pauseAt('ghost');
    const solid=await pauseAt('solid');
    assert.equal(ghost.mode,'webgl2');
    assert.equal(ghost.alpha,0.68);
    assert.equal(ghost.ring,true);
    assert.equal(ghost.spectral,true);
    assert.ok(ghost.tick<155);
    assert.equal(solid.mode,'webgl2');
    assert.equal(solid.alpha,1);
    assert.equal(solid.id,ghost.id);
    assert.equal(solid.hp,ghost.hp);
    assert.equal(solid.ring,false);
    assert.equal(solid.spectral,false);
    assert.ok(solid.tick>=175);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'imaginary-webgl.json'),JSON.stringify({ghost,solid},null,2)+'\n');
    console.log('PASS Imaginary: live WebGL body and ring for both phases');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
