// Node 22+, Playwright from the project's tests directory. Run on a local ZIP.
'use strict';
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const {createRequire} = require('node:module');
const {resolve, join} = require('node:path');
const {writeFileSync} = require('node:fs');
const {chromium} = createRequire(resolve(__dirname,'../../../tests/v2.cjs'))('playwright');
const root = resolve(process.argv[2]);
const server = spawn(join(root,'session-server.exe'),['127.0.0.1:0'],{cwd:root,windowsHide:true});
server.stderr.pipe(process.stderr);

async function run(){
  const [line] = await once(server.stdout,'data');
  const url = String(line).trim().split(' ').pop();
  const browser = await chromium.launch({headless:true,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
  const pages = [], errors = [], rounds = [];
  const wait = {polling:100,timeout:30000};
  try {
    for(let i=0;i<8;i++){
      const p=await browser.newPage({viewport:{width:960,height:620},deviceScaleFactor:0.75});
      p.on('pageerror',err=>errors.push(err.message));
      p.on('dialog',d=>d.accept());
      await p.goto(url);
      await p.locator('.slot').nth(i).click();
      await p.waitForFunction(role=>me?.class===role,i);
      await p.selectOption('#quality',['high','medium','low'][i%3]);
      await p.click('#display summary');
      await p.selectOption('#fpsLimit','10');
      await p.selectOption('#sceneScale','0.5');
      await p.keyboard.press('Escape');
      await p.click('#ready');
      await p.waitForFunction(()=>me.ready);
      pages.push(p);
    }
    const ids=await Promise.all(pages.map(p=>p.evaluate(()=>me.id)));
    assert.equal(new Set(ids).size,8);
    const allOnline=async session=>Promise.all(pages.map((p,i)=>p.waitForFunction(
      ({session,ids,i})=>state?.session===session && state.phase==='practice' &&
        state.host===ids[0] && me?.id===ids[i] && me.class===i &&
        state.players.length===8 && state.players.every(q=>q.online) &&
        ws.readyState===WebSocket.OPEN && G.render.mode==='webgl2' && G.render.inst>0,
      {session,ids,i},wait)));
    const drop=async slots=>{
      await Promise.all(slots.map(i=>pages[i].evaluate(()=>ws.close())));
      const observer=pages.find((_,i)=>!slots.includes(i));
      await observer.waitForFunction(()=>state?.players.filter(p=>!p.online).length===6,null,wait);
    };
    await pages[0].click('#start');
    await allOnline(2);
    for(const before of [true,false]){
      const session=before?3:4;
      const slots=before?[1,2,3,4,5,6]:[0,1,2,3,5,7];
      if(before)await drop(slots);
      await pages[0].click('#restart');
      if(!before){
        await allOnline(session);
        await Promise.all(pages.map(p=>p.waitForFunction(
          ()=>historySeconds.some(s=>s.server&&s.packed&&s.fps>0),null,wait)));
        await drop(slots);
      }
      await allOnline(session);
      const samples=await Promise.all(pages.map(async(p,i)=>{
        const ack=await p.evaluate(()=>me.ack);
        await p.keyboard.down('KeyA');
        await p.waitForFunction(last=>me?.ack>last,ack,wait);
        await p.keyboard.up('KeyA');
        await p.waitForFunction(()=>historySeconds.some(s=>s.server&&s.packed&&s.resumes===resumes),null,wait);
        const info=await p.evaluate(()=>({id:me.id,role:me.class,tick:state.tick,
          session:state.session,resumes,ack:me.ack,
          initialSample:historySeconds.some(s=>s.resumes===0&&s.server&&s.packed>0)}));
        assert.equal(info.session,session);
        assert.equal(info.id,ids[i]);
        assert.equal(info.role,i);
        assert.equal(info.resumes,!before&&slots.includes(i)?1:0);
        assert.ok(info.initialSample);
        return info;
      }));
      rounds.push({session,beforeRestart:before,slots,samples});
      console.log('Passed',session,before?'before':'after');
    }
    assert.deepEqual(errors,[]);
    writeFileSync(process.argv[3],JSON.stringify({chromium:browser.version(),rounds},null,2)+'\n');
  }finally{await browser.close();}
}
run().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>server.kill());
