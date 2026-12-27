// Confirm a real browser cannot reuse an old script from the previous
// standalone build at the same localhost origin. The visible badge names both
// the actual welcome packet and the current client, not the package filename.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/build-fresh';
fs.mkdirSync(out,{recursive:true});
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const staticFiles=['/v2/','/v2/client.js','/v2/scene.js','/v2/combat-feedback.js','/v2/audio.js','/v2/world-art.js','/v2/intel.js','/v2/hud.js','/v2/progression.js','/v2/pacing.js','/v2/style.css','/js/atlas.js','/js/render.js','/assets/sprites.json'];
    const replies=[];
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    page.on('response',resp=>{
      const u=new URL(resp.url());
      if(staticFiles.includes(u.pathname))replies.push({path:u.pathname,query:u.search,status:resp.status(),cache:resp.headers()['cache-control']});
    });
    for(let i=0;i<2;i++){
      const before=replies.length;
      await page.goto(url+'?v=b5ui');
      await page.waitForFunction(()=>config?.build==='2.1.3 • Бета 5'&&document.getElementById('buildBadge')?.textContent==='2.1.3 Б5'&&document.querySelector('.slot'));
      const actual=replies.slice(before);
      for(const path of staticFiles){
        const row=actual.find(x=>x.path===path);
        assert.ok(row,JSON.stringify({path,actual}));
        assert.equal(row.status,200);
        assert.equal(row.cache,'no-store');
        if(path.endsWith('.js')||path.endsWith('.css'))assert.equal(row.query,'?v=b5ui');
      }
    }
    assert.deepEqual(errors,[]);
    const witness=await page.evaluate(()=>({title:document.title,server:config.build,badge:document.getElementById('buildBadge').textContent}));
    fs.writeFileSync(join(out,'build-fresh.json'),JSON.stringify({witness,replies},null,2)+'\n');
    console.log('PASS actual browser: Beta 5 badge, versioned scripts and fresh static resources after reload');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
