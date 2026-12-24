// Real Rust snapshots, asset success and deliberate individual SVG failures.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/deployer-visual';
const [welcome,barrels]=JSON.parse(fs.readFileSync(process.env.SESSION_BARREL_REPLAY,'utf8'));
const [,disabled,online]=JSON.parse(fs.readFileSync(process.env.SESSION_SERVER_REPLAY,'utf8'));
const replay=[welcome,barrels,disabled,online];
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    const rows=[];
    for(const [mode,fail] of [['webgl2',false],['webgl2',true],['canvas2d',true]]){
      browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
        args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
      const page=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[];let failures=0;
      page.on('pageerror',err=>errors.push(err.message));
      await page.route('**/replay.json',r=>r.fulfill({json:replay}));
      if(fail)await page.route('**/assets/structures/{deployer_server,deployer_auto_turret_barrel}.svg',r=>{failures++;return r.abort();});
      await page.goto(url+'?replay'+(mode==='canvas2d'?'&canvas':''));
      await page.waitForFunction(mode=>state?.replay_label==='barrels'&&G.render.mode===mode&&lastFrame>0,mode,{timeout:20000});
      await page.evaluate(()=>{
        const r=G.render,original=r.spr,scene=Scene.paint,A=G.atlas;
        const hash=key=>{
          const s=A.sprites[key];let h=2166136261;
          for(const b of A.ctx.getImageData(s.x,s.y,s.w,s.h).data)h=Math.imul(h^b,16777619);
          return h>>>0;
        };
        window.visualAtlas={server:hash('st8'),ordinary:hash('st0'),barrel:hash('barrel0'),
          st8:A.sprites.st8.name,barrel0:A.sprites.barrel0.name};
        r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
          const u=state.field.units.find(u=>u.profile===8);
          if(sprite===A.sprites.barrel0)visualUnits.barrels.push(angle);
          if(u&&Math.hypot(u.x-x,u.y-y)<0.02&&sprite===A.sprites.st8)
            visualUnits.server={alpha,x,y};
          if(u&&Math.hypot(u.x-x,u.y-y)<0.02&&sprite===A.sprites.st0)
            visualUnits.wrong=true;
          return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
        };
        Scene.paint=function(...args){
          window.visualUnits={label:state.replay_label,barrels:[]};return scene.apply(this,args);
        };
      });
      const atlas=await page.evaluate(()=>visualAtlas);
      assert.equal(atlas.st8,'st8');assert.equal(atlas.barrel0,'barrel0');assert.notEqual(atlas.server,atlas.ordinary);
      if(fail)assert.equal(failures,2);
      for(const [i,label] of ['barrels','server-disabled','server-online'].entries()){
        await page.selectOption('#frame',{index:i});
        await page.waitForFunction(label=>visualUnits.label===label&&(label==='barrels'?visualUnits.barrels.length===10:visualUnits.server),label,{timeout:15000});
        const data=await page.evaluate(()=>({
          actual:state.field.units.map(u=>({profile:u.profile,angles:u.barrel_angles,disabled:u.disabled,x:u.x,y:u.y})),
          painted:visualUnits,tick:state.tick
        }));
        if(i===0){
          assert.deepEqual(data.painted.barrels,data.actual.find(u=>u.profile===0).angles);
          assert.ok(new Set(data.painted.barrels).size>1);
        }else{
          assert.equal(data.painted.wrong,undefined);
          assert.equal(data.actual.find(u=>u.profile===8).disabled,i===1);
          assert.equal(data.painted.server.alpha,i===1?0.35:1);
        }
        const file=mode+(fail?'-fallback':'-svg')+'-'+label+'.png';
        rows.push({mode,fail,label,data,atlas,file});
        fs.writeFileSync(join(out,'deployer-visual-assertions.json'),JSON.stringify(rows,null,2)+'\n');
        await captureReplay(page,join(out,file));
      }
      assert.deepEqual(errors,[]);
      await page.close();
      await browser.close();browser=undefined;
    }
    assert.equal(rows.length,9);
    fs.writeFileSync(join(out,'deployer-visual.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS actual ten independent barrel angles and different server sprite even on SVG failure, WebGL and Canvas2D');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
