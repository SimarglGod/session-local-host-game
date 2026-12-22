// Replay real authoritative snapshots of the same rift, before and after harm.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/rift-warning';
const replay=JSON.parse(fs.readFileSync(process.env.SESSION_RIFT_REPLAY,'utf8'));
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
    await page.waitForFunction(()=>state?.replay_label==='warning'&&G.render.mode==='webgl2'&&lastFrame>0);
    await page.selectOption('#quality','high');
    await page.evaluate(()=>{
      const r=G.render,original=r.spr,scene=Scene.paint,paint=Gauges.paint;
      const ctx=document.getElementById('gauges').getContext('2d'),fill=ctx.fillText;
      let strokes=0,labels=[];
      window.riftObservation={};
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        if(sprite===G.atlas.sprites.white&&color===r.col('#ff5367')&&Math.abs(h-3)<0.001)
          strokes++;
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
      ctx.fillText=function(text,...args){
        if(text.includes('Урон через')||text.includes('Критический'))labels.push(text);
        return fill.call(this,text,...args);
      };
      Gauges.paint=function(...args){
        labels=[];paint.apply(this,args);riftObservation.labels=labels.slice();
      };
      Scene.paint=function(...args){
        strokes=0;scene.apply(this,args);
        riftObservation.edge=strokes;riftObservation.label=state.replay_label;
      };
    });
    const data={};
    for(const [index,label,strokes,phrase] of [[0,'warning',32,'Урон через'],[1,'active',64,'Критический']]){
      await page.selectOption('#frame',{index});
      await page.waitForFunction(({label,strokes,phrase})=>riftObservation.label===label&&
        riftObservation.edge===strokes&&riftObservation.labels?.some(t=>t.includes(phrase)),
        {label,strokes,phrase},{timeout:15000});
      data[label]=await page.evaluate(()=>({tick:state.tick,hp:me.hp,deadline:state.field.rifts[0].danger_at,
        area:state.field.rifts[0].size,strokes:riftObservation.edge,labels:riftObservation.labels}));
      await page.screenshot({path:join(out,label+'.png')});
    }
    assert.equal(data.warning.deadline,data.active.tick);
    assert.ok(data.warning.hp>data.active.hp);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'rift-warning-webgl.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS Rift: real 32-tick warning, dashed then solid WebGL border, HUD countdown and actual HP loss');
  } finally {await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
