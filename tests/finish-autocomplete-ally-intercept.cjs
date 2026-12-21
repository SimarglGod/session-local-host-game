// Natural UFO attacks aimed at the ally, outside the Autocomplete interception radius.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const fs=require('node:fs');
const assert=require('node:assert/strict');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const wsConnect=async url=>{
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  const write=o=>ws.send(Buffer.from(JSON.stringify(o)));
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);};
  await once(ws,'open');write({v:8});
  const read=async match=>{
    const end=Date.now()+6500;
    while(Date.now()<end){
      const index=queue.findIndex(match);
      if(index!==-1) return queue.splice(0,index+1).pop();
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-5).map(s=>[s.op,s.code,s.tick,s.session,s.players?.map(p=>p.hp),s.phase,s.enemies?.length])));
  };
  return {ws,send:(session,op,extra={})=>write({session,command:{op,...extra}}),read,hello:await read(s=>s.id)};
};
async function allyIntercept(url,output=process.env.SESSION_ALLY_INTERCEPT_OUTPUT||'tests/_browser/autocomplete/ally-intercept.json'){
  const report=[];
  let a,b;
  try {
    a=await wsConnect(url);b=await wsConnect(url);
    a.send(1,'configure',{map:'campus',mode:'sandbox'});
    await b.read(s=>s.mode==='sandbox');
    a.send(1,'select',{class:'autocomplete'});b.send(1,'select',{class:'spammer'});
    a.send(1,'ready',{value:true});b.send(1,'ready',{value:true});
    await a.read(s=>s.players?.length===2&&s.players.every(p=>p.ready));
    a.send(1,'start');
    const base=await a.read(s=>s.phase==='practice');
    const self=s=>s.players?.find(p=>p.id===a.hello.id);
    const peer=s=>s.players?.find(p=>p.id===b.hello.id);
    for(const level of [0,1]){
      const session=base.session+1+level;
      a.send(session-1,'scenario',{case:{map:'campus',count:3,wave:1,difficulty:1,enemy:'ufo',
        trace:true,stationary:false,seed:211,point:[1695,2290]}});
      a.send(session,'level',{player:a.hello.id,talent:'autocomplete.wave.026',level:1,prepare:false});
      if(level)a.send(session,'level',{player:a.hello.id,talent:'autocomplete.wave.030',level:1,prepare:false});
      const first=await a.read(s=>s.session===session&&self(s)?.levels['autocomplete.wave.026']&&Number(self(s).levels['autocomplete.wave.030']??0)===level);
      const samples=[first];
      while(samples.at(-1).tick<210){
        const prev=samples.at(-1).tick;
        samples.push(await a.read(s=>s.session===session&&s.players&&s.tick>prev));
      }
      const gone=[],spawned=new Set();
      for(let j=1;j<samples.length;j++){
        const s=samples[j-1],t=samples[j];
        const host=self(s),ally=peer(s);
        const next=new Set(t.bullets.filter(q=>q.kind==='hostile').map(q=>q.id));
        for(const q of next)spawned.add(q);
        for(const q of s.bullets.filter(q=>q.kind==='hostile')){
          if(next.has(q.id)||q.expires<=t.tick)continue;
          const ownerDistance=Math.hypot(q.x-host.x,q.y-host.y);
          const allyDistance=Math.hypot(q.x-ally.x,q.y-ally.y);
          if(ownerDistance>125&&allyDistance>=40&&allyDistance<=122)gone.push({id:q.id,tick:t.tick,ownerDistance,allyDistance});
        }
      }
      const end=samples.at(-1);
      report.push({level,spawned:spawned.size,removedByAlly:gone,hostHp:self(end).hp,allyHp:peer(end).hp,hostStock:self(end).missiles});
    }
    const [without,withCard]=report;
    assert.equal(without.spawned,withCard.spawned);
    assert.ok(without.spawned>=6);
    assert.deepEqual(without.removedByAlly,[]);
    assert.ok(withCard.removedByAlly.length>=2);
    assert.ok(withCard.removedByAlly.some(q=>q.ownerDistance>190&&q.allyDistance<122));
    assert.ok(withCard.allyHp>without.allyHp+7);
    assert.equal(without.hostHp,withCard.hostHp);
    assert.equal(withCard.hostStock,3);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete intercepts protect the ally beyond the owner radius');
  } finally {a?.ws.close();b?.ws.close();}
}
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await allyIntercept(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
