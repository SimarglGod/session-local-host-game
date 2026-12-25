// The owner's three diagrams are the source of these exact map gate counts
// and coordinates. Verify the actual packaged server, not a local mock.
const {chromium}=require('playwright');
const {captureReplay}=require('./capture-replay.cjs');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta-map-spawns';
fs.mkdirSync(out,{recursive:true});
const expected={
  campus:[[640,480],[1840,480],[3040,480],[640,2080],[3040,2080]],
  twin:[[2240,520],[2240,1640],[2240,2760]],
  complex:[[1720,1480],[3520,1160],[5320,1480],[1720,4280],[3520,4600],[5320,4280]]
};
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const rows=[];
  try{
    for(const [map,points] of Object.entries(expected)){
      const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});
      const page=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[];
      page.on('pageerror',e=>errors.push(e.message));
      try{
        const url=String((await once(server.stdout,'data'))[0]).trim().split(' ').pop();
        await page.goto(url);
        await page.selectOption('#mapChoice',map);
        await page.waitForFunction(m=>state?.map_id===m,map);
        await page.selectOption('#modeChoice','campaign');
        await page.waitForFunction(()=>state?.mode==='campaign');
        await page.selectOption('#difficulty','1');
        await page.waitForFunction(()=>state?.run.difficulty===1);
        await page.locator('.slot').nth(2).click();
        await page.click('#ready');
        await page.waitForFunction(()=>me.ready);
        assert.deepEqual(await page.evaluate(m=>config.maps[m].esp,map),points);
        await page.evaluate(()=>{
          window.firstSpawn=null;
          const previous=update;
          update=function(next){
            previous(next);
            if(!window.firstSpawn&&next.phase==='practice'&&next.enemies.length)
              window.firstSpawn={tick:next.tick,enemies:next.enemies.map(({id,x,y,r,art})=>({id,x,y,r,art})),objectives:next.objectives};
          };
        });
        await page.click('#start');
        await page.waitForFunction(()=>window.firstSpawn!==null,null,{timeout:30000});
        const data=await page.evaluate(()=>window.firstSpawn);
        assert.ok(data.enemies.length>=1);
        for(const e of data.enemies){
          assert.ok(points.some(([x,y])=>Math.hypot(e.x-x,e.y-y)<=140),JSON.stringify({map,e}));
          assert.ok(data.objectives.every(o=>Math.hypot(e.x-o.x,e.y-o.y)>=o.r+e.r+245));
        }
        await captureReplay(page,join(out,map+'.png'));
        assert.deepEqual(errors,[]);
        rows.push({map,points,first:data});
      }finally{await page.close();server.kill();}
    }
    fs.writeFileSync(join(out,'map-spawns.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real marked gates Campus 5, Twin 3, Complex 6, no developer-room deployments');
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
