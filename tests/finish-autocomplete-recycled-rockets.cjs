// Observe actual natural UFO volleys against Autocomplete interception (W026–029).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_RECYCLE_OUTPUT||'tests/_browser/autocomplete/recycled-rockets.json';
const cases=[['intercept',0],['recycled',1]];
(async()=>{
  const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let ws;
  try {
    const [data]=await once(server.stdout,'data');
    ws=new WebSocket(new URL('/ws',String(data).trim().split(' ').pop()).href.replace('http:','ws:'));
    ws.binaryType='arraybuffer';
    const queue=[],all=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
    await once(ws,'open');ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+5500;
      while(Date.now()<end){
        const index=queue.findIndex(match);
        if(index!==-1) return queue.splice(0,index+1).pop();
        await new Promise(r=>setTimeout(r,5));
      }
      throw new Error(JSON.stringify(queue.slice(-5).map(s=>[s.op,s.code,s.tick,s.session,s.enemies?.length])));
    };
    const hello=await read(s=>s.id);
    send(1,'configure',{map:'campus',mode:'sandbox'});
    await read(s=>s.mode==='sandbox');
    send(1,'select',{class:'autocomplete'});send(1,'ready',{value:true});
    await read(s=>s.players?.find(p=>p.id===hello.id&&p.ready));
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const report=[];
    for(const [i,[name,level]] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:3,wave:1,difficulty:1,enemy:'ufo',
        trace:true,stationary:false,seed:211,point:[2300,2160],hp:1000,armor:0}});
      send(session,'pause',{value:true});
      const key=level?'autocomplete.boss.013':'autocomplete.wave.026';
      send(session,'level',{player:hello.id,talent:key,level:1,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&s.players[0].levels[key]===1);
      send(session,'pause',{value:false});
      const end=await read(s=>s.session===session&&s.tick>=200&&s.bullets);
      const samples=all.filter(s=>s.session===session&&s.bullets&&!s.paused&&s.tick<=end.tick);
      const missiles=new Map();
      for(const row of samples)for(const z of row.bullets.filter(b=>b.kind==='missile')){
        if(!missiles.has(z.id)){
          const launch=z.expires-154;
          const previous=samples.findLast(f=>f.tick<launch);
          const incoming=(previous?.bullets??[]).filter(q=>q.kind==='hostile'&&q.vx<0)
            .map(q=>({id:q.id,vx:q.vx,gap:Math.hypot(q.x-z.x,q.y-z.y)}))
            .sort((a,b)=>a.gap-b.gap)[0]??null;
          missiles.set(z.id,{seen:row.tick,launch,x:z.x,y:z.y,vx:z.vx,owner:z.owner,incoming});
        }
      }
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      report.push({name,level,owner:hello.id,stock:end.players[0].missiles,missiles:[...missiles.values()],
         hits:trace.events.filter(r=>r.kind==='impact'&&r.attack==='missile').map(({tick,owner,hp})=>({tick,owner,hp}))});
    }
    const [without,withCard]=report;
    assert.deepEqual(without.missiles,[]);
    assert.deepEqual(without.hits,[]);
    assert.ok(withCard.missiles.length>=2);
    assert.ok(withCard.missiles.every(r=>r.owner===withCard.owner&&r.vx>0));
    assert.ok(withCard.missiles.some(r=>r.incoming?.gap<20&&r.incoming.vx<0));
    assert.ok(withCard.hits.some(r=>r.hp===120&&r.owner===withCard.owner));
    assert.equal(withCard.stock,3);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS intercepted enemy projectiles became outgoing player rockets and hit enemies');

  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
