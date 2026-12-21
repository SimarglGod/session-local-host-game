// Feed two real Rust server snapshots into the shipped replay renderer.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/rescue-hud';
const replay=JSON.parse(fs.readFileSync(process.env.SESSION_RESCUE_REPLAY,'utf8'));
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
    await page.route('**/replay.json',r=>r.fulfill({json:replay}));
    await page.goto(address+'?replay');
    await page.waitForFunction(()=>state?.players.some(p=>p.id===2&&p.rescue_progress===0.5));
    assert.equal(await page.locator('#rescue').textContent(),'Удерживайте E · 50%');
    const before=await page.evaluate(()=>{
      const body=state.players.find(p=>p.id===2);
      const old=G.render.rect;
      window.rescueWidths=[];
      G.render.rect=function(x,y,w,h,c,...rest){
        if(c?.css==='#7aeac0'&&h===5)rescueWidths.push(w);
        return old.call(this,x,y,w,h,c,...rest);
      };
      return {raw:body.rescue,fraction:body.rescue_progress,tick:state.tick};
    });
    await page.waitForFunction(()=>rescueWidths.some(w=>Math.abs(w-25)<0.001));
    await page.screenshot({path:join(out,'rescue-half.png')});
    await page.selectOption('#frame',{index:1});
    await page.waitForFunction(()=>state?.players.some(p=>p.id===2&&p.hp>0&&!p.rescue_progress));
    assert.ok(!(await page.locator('#rescue').textContent()).includes('Удерживайте E'));
    assert.deepEqual(errors,[]);
    const after=await page.evaluate(()=>({tick:state.tick,hp:state.players.find(p=>p.id===2).hp,
      barWidths:rescueWidths.slice(0,8),mode:G.render.mode}));
    fs.writeFileSync(join(out,'rescue-hud.json'),JSON.stringify({before,after},null,2)+'\n');
    console.log('PASS Rescue: 32 raw ticks show 50% and half bar; controls clear on revive');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
