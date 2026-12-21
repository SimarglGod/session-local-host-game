// A live Bad Launch seeker attempts to damage a base and is intercepted.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=['baseline','intercept'];
async function badLaunch(url,output=process.env.SESSION_BADLAUNCH_OUTPUT||'tests/_browser/badlaunch/seeker.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
    ws.binaryType='arraybuffer';
    const queue=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    const messages=[];
    ws.onmessage=e=>{
      const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());
      queue.push(s);messages.push(s);
    };
    await once(ws,'open');
    ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+6000;
      while(Date.now()<end){
        const index=queue.findIndex(match);
        if(index!==-1) return queue.splice(0,index+1).pop();
        await new Promise(r=>setTimeout(r,5));
      }
      throw new Error(JSON.stringify(queue.slice(-4).map(s=>[s.op,s.code,s.tick,s.session,s.enemies?.length])));
    };
    const hello=await read(s=>s.id);
    send(1,'configure',{map:'campus',mode:'sandbox'});
    await read(s=>s.mode==='sandbox');
    send(1,'select',{class:'autocomplete'});send(1,'ready',{value:true});
    await read(s=>s.players?.find(p=>p.id===hello.id&&p.ready));
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const report=[];
    for (const [i,name] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'badlaunch',
        trace:true,seed:211,hp:name==='intercept'?1:1000,point:[1840,1976]}});
      const start=await read(s=>s.session===session&&s.enemies?.length);
      const e=start.enemies[0],player=start.players[0];
      if(name==='intercept'){
        const angle=Math.atan2(e.y-player.y,e.x-player.x);
        send(session,'input',{seq:1,dx:0,dy:0,angle,fire:true,reload:false});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{seq:2,dx:0,dy:0,angle,fire:false,reload:false});
      }
      const last=await read(s=>s.session===session&&s.tick>=152&&s.enemies);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const samples=messages.filter(s=>s.session===session&&s.players&&s.tick<=last.tick).map(s=>({
        t:s.tick,enemy:s.enemies.find(q=>q.id===e.id)?.x??null,enemyY:s.enemies.find(q=>q.id===e.id)?.y??null,
        hp:s.players[0].hp,base:s.objectives.find(o=>o.critical).hp,hazard:s.threats.filter(q=>q.source===e.id).length,
      }));
      const fired=trace.events.find(r=>r.kind==='objective_hit');
      const killed=trace.events.find(r=>r.kind==='enemy_defeated');
      report.push({name,first:start.tick,start:[e.x,e.y],hit:fired??null,killed:killed??null,finalBase:last.objectives.find(o=>o.critical).hp,
        finalPlayer:last.players[0].hp,lastSeen:samples.findLast(s=>s.enemy!==null),events:trace.events,
        trajectory:samples.filter(s=>s.t%16===0||s.hazard>0)});
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [baseline,intercept]=report;
    assert.equal(baseline.hit.kind,'objective_hit');
    assert.equal(baseline.hit.amount,30);
    assert.deepEqual(baseline.hit.point,[1840,2200]);
    assert.ok(baseline.lastSeen.enemyY>baseline.start[1]+160);
    assert.equal(baseline.finalBase,470);
    assert.equal(baseline.finalPlayer,100);
    assert.equal(intercept.killed.kind,'enemy_defeated');
    assert.ok(intercept.killed.tick<baseline.hit.tick);
    assert.equal(intercept.hit,null);
    assert.equal(intercept.finalBase,500);
    assert.equal(intercept.finalPlayer,100);
    console.log('PASS Bad Launch: natural base siege and interception before detonation');
  } finally {ws.close();}
}
module.exports={badLaunch};
if(require.main===module){
  (async()=>{
    const exec=resolve(process.argv[2]);
    const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try {
      const [data]=await once(server.stdout,'data');
      await badLaunch(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(e=>{console.error(e);process.exitCode=1;});
}
