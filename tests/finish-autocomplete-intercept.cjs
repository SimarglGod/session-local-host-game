// Observe actual natural UFO volleys against Autocomplete interception (W026–029).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_INTERCEPT_OUTPUT||'tests/_browser/autocomplete/interception.json';
const cases=[['none',[]],['base',[[26,1]]],['wide',[[26,1],[27,1]]],['fast',[[26,1],[28,1]]],['multi',[[26,1],[29,2]]]];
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
    for(const [i,[name,cards]] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:3,wave:1,difficulty:1,enemy:'ufo',
        trace:true,stationary:false,seed:211,point:[2300,2160]}});
      send(session,'pause',{value:true});
      const key=id=>'autocomplete.wave.'+String(id).padStart(3,'0');
      for(const [id,level] of cards)send(session,'level',{player:hello.id,talent:key(id),level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&cards.every(([id,level])=>s.players[0].levels[key(id)]===level));
      send(session,'pause',{value:false});
      const end=await read(s=>s.session===session&&s.tick>=200&&s.bullets);
      const samples=all.filter(s=>s.session===session&&s.bullets&&!s.paused&&s.tick<=end.tick);
      const gone=[],spawned=new Set(),controlLost=[];
      for(let j=1;j<samples.length;j++){
        const a=samples[j-1],b=samples[j];
        const player=a.players[0];
        const prior=a.bullets.filter(q=>q.kind==='hostile'),next=new Set(b.bullets.filter(q=>q.kind==='hostile').map(q=>q.id));
        for(const q of next)spawned.add(q);
        for(const q of prior){
          if(next.has(q.id))continue;
          const distance=Math.hypot(q.x-player.x,q.y-player.y);
          if(distance>=40&&distance<=150&&q.expires>b.tick){
            gone.push({id:q.id,from:a.tick,at:b.tick,distance});
          }
        }
        if(a.players[0].hp>b.players[0].hp)controlLost.push({observed:b.tick,loss:a.players[0].hp-b.players[0].hp});
      }
      const row={name,cards,initial:ready.tick,spawned:spawned.size,removedBeforeContact:gone,hpLoss:controlLost,stock:end.players[0].missiles};
      report.push(row);
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const hits=name=>byName[name].hpLoss.reduce((a,x)=>a+x.loss,0);
    const removed=name=>byName[name].removedBeforeContact;
    const moments=name=>[...new Set(removed(name).map(q=>q.at))];
    assert.ok(report.every(r=>r.spawned===9&&r.stock===3));
    assert.ok(hits('none')>hits('base')&&hits('base')>hits('multi'));
    const control=new Set(removed('none').map(q=>q.id));
    assert.ok(removed('base').some(q=>!control.has(q.id)&&q.distance>100&&q.distance<122));
    assert.ok(removed('wide').some(q=>q.distance>122&&q.distance<132&&
      removed('base').some(other=>other.id===q.id&&other.at-q.at>=12)));
    assert.ok(moments('base').slice(1).every((t,i)=>t-moments('base')[i]===16));
    assert.ok(moments('fast').slice(1).every((t,i)=>t-moments('fast')[i]===14));
    const first=moments('multi')[0];
    assert.equal(removed('multi').filter(q=>q.at===first).length,3);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete intercepts: protection, range, rate, three removals on one pulse');

  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
