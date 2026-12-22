// Confirm live network casts produce the authored WebGL rings and expiring HUD.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/network';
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
    await page.evaluate(()=>{
      const r=G.render,original=r.spr;
      const colors={nping:r.col('#ffb360'),nrouter:r.col('#ba68c8'),
        nfirewall:r.col('#ef8766'),ndhcp:r.col('#81c784')};
      window.networkPaint={};
      const near=(a,b)=>Math.abs(a-b)<0.001;
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        if(state&&window.networkCase&&!networkPaint[networkCase]&&sprite===G.atlas.sprites.ring&&color===colors[networkCase]){
          const key=networkCase;
          if(key==='nping'&&me.stats.marked_until>state.tick&&near(x,me.x)&&near(y,me.y)){
            networkPaint[key]={tick:state.tick,x,y,w,alpha,until:me.stats.marked_until,
              vulnerability:me.stats.vulnerable_until,hint:document.querySelector('#hint').textContent};
          }else if(key!=='nping'){
            const kind={nrouter:'network_router',nfirewall:'network_firewall',ndhcp:'network_dhcp'}[key];
            const line=state.field.lines.find(l=>l.kind===kind&&l.until>state.tick&&near(x,l.start[0])&&near(y,l.start[1]));
            if(line)networkPaint[key]={tick:state.tick,x,y,w,alpha,until:line.until,radius:line.width,kind};
          }
        }
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
    });
    const data={};
    for(const enemy of ['nping','nrouter','nfirewall','ndhcp']){
      const prev=await page.evaluate(enemy=>{
        window.networkCase=enemy;
        const old=state.session;
        command('scenario',{case:{map:'campus',count:1,enemy,point:[me.x+255,me.y],
          wave:1,seed:211,difficulty:1,attack:1}});
        return old;
      },enemy);
      await page.waitForFunction(({enemy,prev})=>state.session!==prev&&Boolean(networkPaint[enemy]),{enemy,prev});
      const paint=await page.evaluate(enemy=>networkPaint[enemy],enemy);
      assert.ok(paint.alpha>0&&paint.tick<paint.until,JSON.stringify(paint));
      if(enemy==='nping'){
        assert.equal(paint.w,78);
        await page.waitForFunction(()=>document.querySelector('#hint').textContent.includes('Отмечен')&&
          document.querySelector('#hint').textContent.includes('Повышенный входящий урон'));
        await page.screenshot({path:join(out,'ping.png')});
        await page.waitForFunction(until=>state.tick>=until&&!document.querySelector('#hint').textContent.includes('Отмечен'),paint.until);
        assert.ok(!await page.locator('#hint').textContent().then(s=>s.includes('Повышенный входящий урон')));
      }else{
        assert.equal(paint.radius,{nrouter:210,nfirewall:190,ndhcp:330}[enemy]);
        assert.ok(Math.abs(paint.w-paint.radius*128/61)<0.01);
        await page.screenshot({path:join(out,enemy+'.png')});
      }
      data[enemy]=paint;
    }
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'network-webgl.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS network: live WebGL marks and pulse rings; HUD expires');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
