// A live Bad Launch seeker attempts to damage a base and is intercepted.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=['drift','breakup'];
async function spaceJunk(url,output=process.env.SESSION_SPACEJUNK_OUTPUT||'tests/_browser/spacejunk/drift.json'){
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
      const end=Date.now()+17000;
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
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'spacejunk',
        trace:true,seed:211,hp:name==='breakup'?1:3000,point:[2530,2160]}});
      const start=await read(s=>s.session===session&&s.enemies?.length);
      const e=start.enemies[0],player=start.players[0];
      if(name==='breakup'){
        const angle=Math.atan2(e.y-player.y,e.x-player.x);
        send(session,'input',{seq:1,dx:0,dy:0,angle,fire:true,reload:false});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{seq:2,dx:0,dy:0,angle,fire:false,reload:false});
      }
      const last=await read(s=>s.session===session&&s.tick>=(name==='drift'?840:125)&&s.enemies);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const samples=messages.filter(s=>s.session===session&&s.players&&s.tick<=last.tick).map(s=>({
        t:s.tick,enemy:s.enemies.find(q=>q.id===e.id)?.x??null,enemyY:s.enemies.find(q=>q.id===e.id)?.y??null,
        hp:s.players[0].hp,debris:s.enemies.filter(x=>x.art==='debris').map(x=>x.id),
      }));
      const childTicks=new Map();
      for(const row of samples)for(const id of row.debris)if(!childTicks.has(id))childTicks.set(id,row.t);
      const killed=trace.events.find(r=>r.kind==='enemy_defeated'&&r.target===e.id);
      report.push({name,first:start.tick,start:[e.x,e.y],killed:killed??null,children:[...childTicks],finalPlayer:last.players[0].hp,lastSeen:samples.findLast(s=>s.enemy!==null),
        crossing:samples.find(s=>s.enemy!==null&&s.enemy<2440)??null,
        insideWall:samples.find(s=>s.enemy>=2440&&s.enemy<=2480)??null,
        events:trace.events,trajectory:samples.filter(s=>s.t%32===0)});
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [drift,breakup]=report;
    assert.ok(drift.insideWall&&drift.crossing&&drift.insideWall.t<drift.crossing.t);
    assert.ok(drift.crossing.enemy<2440&&drift.start[0]>2480);
    assert.equal(drift.children.length,4,'a fifth periodic child would exceed the cap');
    assert.ok(drift.trajectory.at(-1).t>=832);
    const ticks=drift.children.map(([,tick])=>tick);
    assert.ok(ticks.slice(1).every((tick,i)=>tick-ticks[i]===192));
    assert.ok(breakup.killed&&breakup.killed.tick<ticks[1]);
    assert.equal(breakup.children.filter(([,tick])=>tick>=breakup.killed.tick).length,3);
    assert.equal(breakup.finalPlayer,100);
    console.log('PASS Space Junk: wall drift, periodic four-child cap, three death fragments');
  } finally {ws.close();}
}
module.exports={spaceJunk};
if(require.main===module){
  (async()=>{
    const exec=resolve(process.argv[2]);
    const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try {
      const [data]=await once(server.stdout,'data');
      await spaceJunk(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(e=>{console.error(e);process.exitCode=1;});
}
