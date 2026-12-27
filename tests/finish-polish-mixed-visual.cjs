// Actual seeded eight-class mixed wave packets. The stress fixture refills
// endpoints to observe late density; this is neither survival balance nor
// physical hardware FPS. Compare the exact same packet in two client builds.
const {chromium}=require('playwright'),{spawn}=require('node:child_process'),{once}=require('node:events');
const fs=require('node:fs'),path=require('node:path'),http=require('node:http'),assert=require('node:assert/strict');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-mixed-visual';fs.mkdirSync(out,{recursive:true});
const src=JSON.parse(fs.readFileSync(process.env.SESSION_MIXED_COMBAT,'utf8'));
function staticServer(root){
  const mime={'.html':'text/html','.js':'application/javascript','.json':'application/json','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
  const s=http.createServer((req,res)=>{
    const u=new URL(req.url,'http://localhost').pathname,f=path.resolve(root,'.'+(u.endsWith('/')?u+'index.html':u));
    if(!f.startsWith(path.resolve(root)+path.sep)||!fs.existsSync(f)||!fs.statSync(f).isFile()){res.writeHead(404);return res.end();}
    res.setHeader('Content-Type',mime[path.extname(f)]||'application/octet-stream');fs.createReadStream(f).pipe(res);
  });s.listen(0,'127.0.0.1');return s;
}
(async()=>{
  const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let browser,baseline;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const versions=[['current',url]];
    if(process.env.SESSION_BASELINE_PUBLIC){baseline=staticServer(process.env.SESSION_BASELINE_PUBLIC);await once(baseline,'listening');versions.unshift(['before','http://127.0.0.1:'+baseline.address().port+'/v2/']);}
    const results=[];
    for(const kind of ['hits','warnings']){
      const c=src[kind],frame={...c.frame,replay_label:'actual mixed '+kind};
      assert.ok(frame.enemies.length>=2000&&frame.players.length===8&&frame.events.length>1000);
      for(const renderer of ['webgl2','canvas2d']){
        for(const [version,root] of versions){
          const page=await browser.newPage({viewport:{width:1366,height:768}}),errors=[];
          page.on('pageerror',e=>errors.push(e.message));
          await page.route('**/replay.json',r=>r.fulfill({json:[c.welcome,frame]}));
          await page.goto(root+'?replay'+(renderer==='canvas2d'?'&canvas':''));
          await page.waitForFunction(m=>G.render.mode===m&&lastFrame>0,renderer,{polling:25,timeout:30000});
          const result=await page.evaluate(()=>{
            const R=G.render,os=R.spr,on=R.number;let bodies=0,numbers=0;
            const outlines=[],fills=[];
            R.spr=function(sprite,x,y,w,h,angle,col,alpha){
              if(/^et\d+$/.test(sprite?.name||''))bodies++;
              if(['dangerDash','dangerThin'].includes(sprite?.name)&&alpha!==.96)outlines.push({x,y,r:w*61/128,alpha,kind:sprite.name});
              if(sprite?.name==='disc'&&['#ffb34e','#ff4054','#c6ccd6'].includes(col?.css))fills.push({x,y,r:w*124/256,alpha,color:col.css});
              return os.apply(this,arguments);
            };
            R.number=function(){numbers++;return on.apply(this,arguments)};
            let canvas,inst,calls,culled;
            try{Scene.paint(config,state,me);inst=R.inst;calls=R.calls;culled=R.culled||0;canvas=R.canvas.toDataURL('image/png');}
            finally{R.spr=os;R.number=on;}
            const groups=typeof CombatFeedback!=='undefined'?CombatFeedback.frame(state,me,config.hz):null;
            let expectedOwn=0;
            for(const e of state.events)if(e.kind==='enemy_hit'&&e.actor===me.id&&e.amount>0&&state.tick-e.tick>=0&&state.tick-e.tick<config.hz*.45)expectedOwn+=e.amount;
            const own=groups?.hits.filter(h=>h.kind==='own').reduce((n,h)=>n+h.amount,0);
            const times=[];for(let i=0;i<16;i++){const t=performance.now();Scene.paint(config,state,me);times.push(performance.now()-t);}
            const grouping=[];if(groups)for(let i=0;i<12;i++){const next={...state},t=performance.now();CombatFeedback.frame(next,me,config.hz);grouping.push(performance.now()-t);}
            const visible=state.threats.filter(t=>t.x+t.r+45>=R.camX&&t.x-t.r-45<=R.camX+R.vw&&t.y+t.r+45>=R.camY&&t.y-t.r-45<=R.camY+R.vh);
            const key=(x,y,r,kind)=>[x.toFixed(3),y.toFixed(3),r.toFixed(3),kind].join('/');
            const expected=new Map(),rendered=new Map();let maxFill={warn:0,live:0,fade:0};
            for(const t of visible){const k=key(t.x,t.y,t.r,state.tick<t.active?'dangerDash':'dangerThin');expected.set(k,(expected.get(k)||0)+1);}
            for(const t of outlines){const k=key(t.x,t.y,t.r,t.kind);rendered.set(k,(rendered.get(k)||0)+1);}
            if(outlines.length){
              for(const [k,n] of expected)if(rendered.get(k)!==n)throw Error('missing exact danger outline '+k);
              // Match each authoritative circle's actual fill first; no
              // unrelated effect may contribute to this coverage audit.
              const pool=new Map(),actualFills=[];
              for(const f of fills){const k=key(f.x,f.y,f.r,f.color);if(!pool.has(k))pool.set(k,[]);pool.get(k).push(f);}
              for(const t of visible){
                const color=state.tick<t.active?'#ffb34e':state.tick<t.fade?'#ff4054':'#c6ccd6';
                const f=pool.get(key(t.x,t.y,t.r,color))?.pop();
                if(!f)throw Error('missing exact danger fill '+t.id);
                actualFills.push(f);
              }
              // Sample actual disc coverage; alpha sum is bounded by
              // conservative AABB counts everywhere, not just samples.
              for(let j=0;j<24;j++)for(let i=0;i<36;i++){
                const x=R.camX+R.vw*(i+.5)/36,y=R.camY+R.vh*(j+.5)/24;
                const total={warn:0,live:0,fade:0};
                for(const f of actualFills)if((x-f.x)**2+(y-f.y)**2<=f.r**2){
                  total[f.color==='#ffb34e'?'warn':f.color==='#ff4054'?'live':'fade']+=f.alpha;
                }
                for(const k of Object.keys(total))maxFill[k]=Math.max(maxFill[k],total[k]);
              }
            }
            return {canvas,bodies,numbers,inst,calls,culled,danger:{visible:visible.length,outlines:outlines.length,maxFill},events:state.events.length,enemies:state.enemies.length,bullets:state.bullets.length,lines:state.field.lines.length,own,expectedOwn,groups:groups?.hits.length,ms:times,grouping,tick:state.tick,viewer:me.id};
          });
          if(version==='current'){
            assert.ok(Math.abs(result.own-result.expectedOwn)<1e-4,JSON.stringify({own:result.own,expected:result.expectedOwn}));
            if(process.env.SESSION_COMPARE_DANGER==='1'){
              assert.equal(result.danger.outlines,result.danger.visible,'every actual visible hazard gets exact outline');
              assert.ok(result.danger.visible>12);
              const a=result.danger.maxFill;
              assert.ok(a.warn<=.230001&&a.live<=.420001&&a.fade<=.080001,JSON.stringify(a));
            }
          }
          assert.equal(result.enemies,frame.enemies.length);assert.ok(result.bodies>0);
          const filename=version+'-'+renderer+'-'+kind;
          fs.writeFileSync(path.join(out,filename+'-arena.png'),Buffer.from(result.canvas.split(',')[1],'base64'));
          delete result.canvas;
          // Stable replay, not a live screenshot race. Save the HUD too.
          await captureReplay(page,path.join(out,filename+'-hud.png'));
          assert.deepEqual(errors,[]);
          results.push({version,renderer,kind,...result});
          fs.writeFileSync(path.join(out,'mixed-visual-witness.json'),JSON.stringify(results,null,2)+'\n');
          await page.close();
        }
        if(versions.length>1){
          const a=results.find(r=>r.kind===kind&&r.renderer===renderer&&r.version==='before'),b=results.find(r=>r.kind===kind&&r.renderer===renderer&&r.version==='current');
          assert.equal(a.bodies,b.bodies,'visible/near-visible bodies remain submitted');
          if(process.env.SESSION_COMPARE_DANGER==='1'){assert.ok(b.numbers<=a.numbers);assert.equal(a.danger.visible,b.danger.visible);}
          else assert.ok(b.numbers<a.numbers,'overlapping damage numbers reduced');
          if(renderer==='webgl2')assert.ok(b.inst<a.inst,'less redundant geometry submitted');
        }
      }
    }
    console.log('PASS exact mixed live-engine frames, all bodies retained on both renderers, grouped combat numbers',results.map(r=>({version:r.version,renderer:r.renderer,kind:r.kind,bodies:r.bodies,numbers:r.numbers,inst:r.inst,calls:r.calls})));
  }finally{await browser?.close();server.kill();baseline?.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
