// Actual dense engine packets. Compare every submitted hostile core/halo
// with its authoritative projectile; never omit, merge or resize it.
// Sparse control uses an explicitly selected subset of the same packet.
const {chromium}=require('playwright'),{spawn}=require('node:child_process'),{once}=require('node:events');
const fs=require('node:fs'),path=require('node:path'),http=require('node:http'),assert=require('node:assert/strict');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-projectile-contrast';fs.mkdirSync(out,{recursive:true});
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
  const variants=[['new',url]];
  if(process.env.SESSION_BASELINE_PUBLIC){baseline=staticServer(process.env.SESSION_BASELINE_PUBLIC);await once(baseline,'listening');variants.unshift(['old','http://127.0.0.1:'+baseline.address().port+'/v2/']);}
  const results=[];
  for(const kind of ['hits','warnings'])for(const renderer of ['webgl2','canvas2d'])for(const [version,root] of variants){
   const {welcome,frame}=src[kind];assert.ok(frame.players.length===8&&frame.bullets.length>3000);
   const p=await browser.newPage({viewport:{width:1366,height:768}}),errors=[];
   p.on('pageerror',err=>errors.push(err.message));
   await p.route('**/replay.json',r=>r.fulfill({json:[welcome,frame]}));
   await p.goto(root+'?replay'+(renderer==='canvas2d'?'&canvas':''));
   await p.waitForFunction(m=>G.render.mode===m&&lastFrame>0,renderer,{polling:25,timeout:30000});
   const data=await p.evaluate(version=>{
    const R=G.render,old=R.spr,source=state,viewer=me;
    let marks=[];
    R.spr=function(sprite,x,y,w,h,angle,color,alpha,...rest){
      if(sprite?.name==='disc'&&color?.css==='#ff365a'||sprite?.name==='ring'&&color?.css==='#fff0ee')
        marks.push({kind:sprite.name,x,y,w,h,alpha});
      return old.call(this,sprite,x,y,w,h,angle,color,alpha,...rest);
    };
    const close=(a,b)=>Math.abs(a-b)<1e-5;
    const counts=(s,player)=>{
      const shots=s.bullets.filter(b=>b.kind==='hostile'),cells=new Map();
      const key=b=>Math.floor(b.x/48)+','+Math.floor(b.y/48);
      for(const b of shots)cells.set(key(b),(cells.get(key(b))||0)+1);
      const n=b=>{
        const row=Math.floor(b.x/48),col=Math.floor(b.y/48);let sum=0;
        for(let y=-1;y<=1;y++)for(let x=-1;x<=1;x++)sum+=cells.get((row+x)+','+(col+y))||0;
        return sum;
      };
      if(marks.length!==shots.length*2)throw Error('wrong hostile draw count: '+marks.length+' vs '+shots.length*2);
      let near=0,large=0,toned=0,farSparse=0,minHalo=1,minCore=1;
      for(const [i,b] of shots.entries()){
        const core=marks[2*i],halo=marks[2*i+1];
        if(core.kind!=='disc'||halo.kind!=='ring'||core.x!==b.x||core.y!==b.y||halo.x!==b.x||halo.y!==b.y||
          !close(core.w,b.r*2)||!close(core.h,b.r*2)||!close(halo.w,b.r*2.6)||!close(halo.h,b.r*2.6))
          throw Error('projectile geometry mismatch '+b.id);
        const imminent=Math.hypot(b.x-player.x,b.y-player.y)<=180+b.r;
        if(imminent)near++;else if(b.r>=14)large++;
        const expected=version==='old'||shots.length<96||imminent||b.r>=14||n(b)<=12?1:Math.max(.42,Math.sqrt(12/n(b)));
        if(!close(halo.alpha,expected)||!close(core.alpha,expected===1?1:.82+.18*expected))
          throw Error('unexpected projectile alpha '+JSON.stringify({id:b.id,core,halo,expected}));
        if(halo.alpha<.99999){toned++;minHalo=Math.min(minHalo,halo.alpha);minCore=Math.min(minCore,core.alpha);}
        else if(!imminent&&b.r<14)farSparse++;
      }
      return {shots:shots.length,marks:marks.length,near,large,toned,farSparse,minHalo,minCore};
    };
    try{
      Scene.paint(config,source,viewer);
      const full=counts(source,viewer),png=R.canvas.toDataURL('image/png');
      // Identical snapshot, different real player camera: local priority
      // follows the viewer, not a cached choice for another player.
      marks=[];const other=source.players.find(q=>q.id!==viewer.id&&q.hp>0);
      Scene.paint(config,source,other);const otherView=counts(source,other);
      marks=[];const sparse={...source,bullets:source.bullets.filter(b=>b.kind==='hostile').slice(0,64)};
      Scene.paint(config,sparse,viewer);const small=counts(sparse,viewer);
      // Explicit controlled boundary: a large far shot amid the same
      // actual crowd stays full contrast. Not a claim that the captured
      // wave contained this radius; keep every other source row unchanged.
      const far=source.bullets.find(b=>b.kind==='hostile'&&b.r<14&&Math.hypot(b.x-viewer.x,b.y-viewer.y)>250);
      if(!far)throw Error('missing far projectile fixture');
      marks=[];const large={...source,bullets:source.bullets.map(b=>b.id===far.id?{...b,r:14}:b)};
      Scene.paint(config,large,viewer);const big=counts(large,viewer);
      if(big.large<1)throw Error('large boundary never submitted');
      return {full,otherView,small,big,png,tick:source.tick,viewer:viewer.id};
    }finally{R.spr=old;}
   },version);
   assert.ok(data.full.shots>3000&&data.full.near>0);
   assert.equal(data.small.toned,0);
   if(version==='new')assert.ok(data.full.toned>100&&data.full.minHalo>=.41999&&data.full.minCore>=.82);
   else assert.equal(data.full.toned,0);
   fs.writeFileSync(path.join(out,version+'-'+renderer+'-'+kind+'.png'),Buffer.from(data.png.split(',')[1],'base64'));
   delete data.png;results.push({version,renderer,kind,...data});
   assert.deepEqual(errors,[]);await p.close();
  }
  fs.writeFileSync(path.join(out,'projectile-contrast.json'),JSON.stringify(results,null,2)+'\n');
  console.log('PASS every actual hostile core and halo, identical radii, full contrast close/large/sparse');
 }finally{await browser?.close();server.kill();baseline?.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
