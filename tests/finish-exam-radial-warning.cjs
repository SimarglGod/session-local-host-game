// Display authoritative pre-release and release snapshots, not a crafted scene.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {join,resolve}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/exam-radial-warning';
const replay=JSON.parse(fs.readFileSync(process.env.SESSION_EXAM_WARNING_REPLAY,'utf8'));
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.route('**/replay.json',r=>r.fulfill({json:replay}));
    await page.goto(url+'?replay');
    await page.waitForFunction(()=>state?.replay_label==='warning'&&G.render.mode==='webgl2'&&lastFrame>0);
    await page.selectOption('#quality','high');
    await page.evaluate(()=>{
      const r=G.render,original=r.spr,scene=Scene.paint;
      let strokes=0;
      window.examObservation={};
      r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
        if(sprite===G.atlas.sprites.white&&color===r.col('#ffb34e')&&Math.abs(h-3)<0.001)strokes++;
        return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
      };
      Scene.paint=function(...args){
        strokes=0;scene.apply(this,args);
        examObservation={label:state.replay_label,strokes};
      };
    });
    const data={};
    for(const [index,label,strokes] of [[0,'warning',12],[1,'release',0]]){
      await page.selectOption('#frame',{index});
      await page.waitForFunction(({label,strokes})=>examObservation.label===label&&examObservation.strokes===strokes,
        {label,strokes},{timeout:15000});
      data[label]=await page.evaluate(()=>({tick:state.tick,hp:me.hp,strokes:examObservation.strokes,
        boss:state.enemies.find(e=>e.art==='chistoe_zlo').id,threats:state.threats,bullets:state.bullets.filter(b=>b.kind==='hostile')}));
      await page.screenshot({path:join(out,label+'.png')});
    }
    const warning=data.warning.threats.find(t=>t.source===data.warning.boss&&t.active===t.fade&&t.fade===t.end);
    assert.ok(warning);
    assert.equal(warning.active-data.warning.tick,32);
    assert.equal(data.release.tick,warning.active);
    assert.ok(data.release.threats.every(t=>t.id!==warning.id));
    assert.equal(data.warning.bullets.length,0);
    assert.equal(data.release.bullets.length,9);
    assert.equal(data.warning.hp,data.release.hp);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'exam-radial-warning-webgl.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS actual IX warning, 12 amber dashes, original release tick and nine rounds');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
