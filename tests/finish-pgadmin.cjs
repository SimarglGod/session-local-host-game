// Confirm a real WebGL grid is painted before sixteen hostile packets spawn.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/pgadmin';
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
    const prev=await page.evaluate(()=>{
      const {render:r,atlas:a}=G,draw=r.spr;
      window.gridPaint={};
      const h=r.col('#ecb4ff'),v=r.col('#ffd3a0');
      r.spr=function(sprite,x,y,w,height,angle,ink,...rest){
        if(sprite===a.sprites.white&&height===3&&(ink===h||ink===v)){
          if(gridPaint.tick!==state.tick)window.gridPaint={tick:state.tick,h:0,v:0};
          gridPaint[ink===h?'h':'v']++;
        }
        return draw.call(this,sprite,x,y,w,height,angle,ink,...rest);
      };
      command('scenario',{case:{map:'campus',count:1,enemy:'dbadmin',point:[me.x+260,me.y],
        wave:1,seed:211,difficulty:1,attack:0}});
      return state.session;
    });
    const warning=await page.waitForFunction(prev=>{
      const grid=state.field.lines.find(l=>l.kind==='pgadmin_grid');
      if(state.session===prev||!grid||gridPaint.h<4||gridPaint.v<4)return false;
      return {tick:state.tick,start:grid.start,step:grid.width,painted:gridPaint,
        mode:G.render.mode,hp:me.hp,threats:state.threats.length};
    },prev).then(h=>h.jsonValue());
    assert.equal(warning.mode,'webgl2');
    assert.equal(warning.threats,0);
    assert.equal(warning.step,66);
    const seen=page.waitForFunction(()=>{
      const shots=state.bullets.filter(b=>b.kind==='hostile');
      if(shots.length!==16)return false;
      return {tick:state.tick,hp:me.hp,gridGone:!state.field.lines.some(l=>l.kind==='pgadmin_grid'),
        axes:shots.reduce((a,b)=>(a[Math.abs(b.vx)>Math.abs(b.vy)?0:1]++,a),[0,0])};
    },null,{polling:10}).then(h=>h.jsonValue());
    const [salvo]=await Promise.all([seen,page.screenshot({path:join(out,'pgadmin-grid.png')})]);
    assert.deepEqual(salvo.axes,[8,8]);
    assert.ok(salvo.gridGone&&salvo.tick>warning.tick);
    await page.screenshot({path:join(out,'pgadmin-packets.png')});
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'pgadmin-webgl.json'),JSON.stringify({warning,salvo},null,2)+'\n');
    console.log('PASS pgAdmin: eight painted lines and sixteen crossing packets');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
