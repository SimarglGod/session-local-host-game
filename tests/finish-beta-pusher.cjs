// Confirm both the curved front and the separate ring in actual Rust snapshots.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta-pusher';
const replay=JSON.parse(fs.readFileSync(process.env.SESSION_PUSHER_ARC_REPLAY,'utf8'));
assert.equal(replay[1].replay_label,'pusher-arc-ring');
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const rows=[];
    for(const mode of ['webgl2','canvas2d']){
      const page=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[];
      page.on('pageerror',err=>errors.push(err.message));
      await page.route('**/replay.json',r=>r.fulfill({json:replay}));
      await page.goto(url+'?replay'+(mode==='canvas2d'?'&canvas':''));
      await page.waitForFunction(mode=>state?.replay_label==='pusher-arc-ring'&&G.render.mode===mode&&lastFrame>0,mode,{timeout:20000});
      await page.evaluate(()=>{
        const r=G.render,original=r.spr,scene=Scene.paint,A=G.atlas;
        r.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
          if(color?.css==='#e3fff8'&&sprite===A.sprites.white&&h===4)
            visualPusher.segments.push({x,y,w,angle});
          if(color?.css==='#9cc9ff'&&sprite===A.sprites.auraEdge)visualPusher.rings.push({x,y,w,h});
          return original.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
        };
        Scene.paint=function(...args){
          window.visualPusher={segments:[],rings:[]};
          return scene.apply(this,args);
        };
      });
      await page.waitForFunction(()=>window.visualPusher?.segments.length>=6&&visualPusher.rings.length===1,null,{timeout:15000});
      const data=await page.evaluate(()=>({actual:state.field.fronts,painted:visualPusher,tick:state.tick}));
      const arc=data.actual.find(w=>!w.circle),ring=data.actual.find(w=>w.circle);
      assert.ok(arc&&ring);
      const [x,y]=arc.origin,d=arc.d,w=arc.width;
      const sag=Math.min(w*0.65,d),r=(w*w+sag*sag)/(2*sag),c=Math.cos(arc.angle),s=Math.sin(arc.angle);
      const cx=x+c*(d-r),cy=y+s*(d-r);
      const points=data.painted.segments.flatMap(seg=>[-1,1].map(sign=>[
        seg.x+sign*Math.cos(seg.angle)*seg.w/2,
        seg.y+sign*Math.sin(seg.angle)*seg.w/2
      ]));
      for(const [u,v] of points)
        assert.ok(Math.abs(Math.hypot(u-cx,v-cy)-r)<0.02,'drawn vertex is not on physical arc');
      const along=points.map(([u,v])=>(u-x)*c+(v-y)*s);
      assert.ok(Math.abs(Math.min(...along)-(d-sag))<0.02);
      assert.ok(Math.max(...along)>d-2);
      assert.ok(Math.max(...along)-Math.min(...along)>50,'front remained shallow');
      const paintedRing=data.painted.rings[0];
      assert.deepEqual([paintedRing.x,paintedRing.y],ring.origin);
      assert.ok(Math.abs(paintedRing.w-ring.d*128/63)<0.01);
      assert.deepEqual(errors,[]);
      const file=mode+'-pusher-arc-ring.png';
      await captureReplay(page,join(out,file));
      rows.push({mode,data,file});
      await page.close();
    }
    fs.writeFileSync(join(out,'beta-pusher.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS actual Pusher circular arc and ring in WebGL2 and Canvas2D');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
