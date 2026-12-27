// Optional local ABBA scene-CPU comparison with identical actual dense packets.
// Software rendering, not GPU or physical FPS. No gameplay clock is modified.
const {chromium}=require('playwright'),fs=require('node:fs'),path=require('node:path'),http=require('node:http'),{once}=require('node:events');
const src=JSON.parse(fs.readFileSync(process.env.SESSION_MIXED_COMBAT,'utf8'));
const out=process.env.SESSION_QA_OUTPUT;
if(!out||!process.env.SESSION_BASELINE_PUBLIC)throw Error('Provide baseline public root and JSON output file');
const iterations=Number(process.env.SESSION_PROJECTILE_PROFILE_ITERATIONS||8),kinds=process.env.SESSION_PROJECTILE_PROFILE_KIND?[process.env.SESSION_PROJECTILE_PROFILE_KIND]:['hits','warnings'];
function staticServer(root){
 const mime={'.html':'text/html','.js':'application/javascript','.json':'application/json','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
 const s=http.createServer((req,res)=>{
  const u=new URL(req.url,'http://localhost').pathname,f=path.resolve(root,'.'+(u.endsWith('/')?u+'index.html':u));
  if(!f.startsWith(path.resolve(root)+path.sep)||!fs.existsSync(f)||!fs.statSync(f).isFile()){res.writeHead(404);return res.end();}
  res.setHeader('Content-Type',mime[path.extname(f)]||'application/octet-stream');fs.createReadStream(f).pipe(res);
 });s.listen(0,'127.0.0.1');return s;
}
(async()=>{
 const A=staticServer(process.env.SESSION_BASELINE_PUBLIC),B=staticServer(path.resolve(__dirname,'../public'));
 await Promise.all([once(A,'listening'),once(B,'listening')]);
 const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
 const results=[];
 try{
  for(const kind of kinds)for(const renderer of ['webgl2','canvas2d']){
   const {welcome,frame}=src[kind];
   async function load(server){
    const p=await browser.newPage({viewport:{width:1366,height:768}});
    await p.route('**/replay.json',r=>r.fulfill({json:[welcome,frame]}));
    await p.goto('http://127.0.0.1:'+server.address().port+'/v2/?replay'+(renderer==='canvas2d'?'&canvas':''));
    await p.waitForFunction(m=>G.render.mode===m&&lastFrame>0,renderer,{polling:25,timeout:30000});
    // Prevent the unattended immutable replay repainting during the other
    // variant's measurement. Direct actual Scene.paint is unchanged.
    await p.evaluate(()=>{const raf=window.requestAnimationFrame;window.requestAnimationFrame=fn=>fn===draw?0:raf(fn);});
    return p;
   }
   const a=await load(A),b=await load(B);
   try{
    for(const [tag,p] of [['A1',a],['B1',b],['B2',b],['A2',a]]){
     const samples=await p.evaluate(iterations=>{
      const source=state,viewer=me,rows=[];
      for(const fresh of [false,true,true,false]){
       Scene.paint(config,source,viewer);
       const ms=[];
       for(let i=0;i<iterations;i++){const t=performance.now();Scene.paint(config,fresh?{...source}:source,viewer);ms.push(performance.now()-t);}
       rows.push({fresh,ms});
      }
      return rows;
     },iterations);
     results.push({kind,renderer,tag,samples});fs.writeFileSync(out,JSON.stringify(results,null,2));console.log(kind,renderer,tag);
    }
   }finally{await a.close();await b.close();}
  }
 }finally{await browser.close();A.close();B.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
