// Live WebSocket acceptance for Autocomplete orbital drones (W019–025).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[['none',[]],['base',[19]],['reserve',[19,20]],['power',[19,21]],['cadence',[19,22]],['multi',[19,23]],['fused',[19,24]],['odd',[19,20,24]],['right-no',[19]],['right',[19,25]],['swarm',[19,72]]];
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_DRONE_OUTPUT||'tests/_browser/autocomplete/drones.json';
const expected={
  none:[0,0,null,0], base:[2,2,43,26], reserve:[3,3,43,39], power:[2,2,43,31.2],
  cadence:[2,2,38,26], multi:[2,4,43,52], fused:[1,1,43,65], odd:[2,2,43,78],
  'right-no':[2,0,null,0], right:[2,2,1,26], swarm:[6,6,43,58.5],
};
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
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2020,2320]}});
      send(session,'pause',{value:true});
      for(const id of cards)send(session,'level',{player:hello.id,talent:'autocomplete.wave.'+String(id).padStart(3,'0'),level:1,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&cards.every(k=>s.players[0].levels['autocomplete.wave.'+String(k).padStart(3,'0')]));
      const initialTick=ready.tick;
      send(session,'pause',{value:false});
      const right=name.startsWith('right');
      if(right)send(session,'input',{seq:1,dx:0,dy:0,angle:0,fire:false,reload:false,secondary:true});
      await read(s=>s.session===session&&s.tick>=initialTick+(right?25:73)&&s.enemies);
      const samples=all.filter(s=>s.enemies&&s.session===session&&!s.paused&&s.tick<=initialTick+(right?26:74));
      const first=samples.find(s=>s.bullets.some(b=>b.kind==='drone'));
      const byId=new Map();
      for(const x of samples)for(const b of x.bullets.filter(b=>b.kind==='drone'))byId.set(b.id,b);
      const end=samples.at(-1),start=samples.find(s=>s.tick>=initialTick+2);
      const radius=start.field.drones.map(d=>Math.hypot(d.x-start.players[0].x,d.y-start.players[0].y));
      const moved=start.field.drones.map((d,j)=>Math.hypot(d.x-end.field.drones[j].x,d.y-end.field.drones[j].y));
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      assert.equal(trace.incomplete,false);
      const droneHits=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact'&&r.attack==='drone');
      const damage=droneHits.reduce((a,r)=>a+Number(r.hp),0);
      const row={name,cards,initialTick,firstShot:first?[...new Set(first.bullets.filter(b=>b.kind==='drone').map(b=>b.expires-64))]:[],
        drones:start.field.drones.length,orbitRadius:radius,orbitMoved:moved,shotCount:byId.size,loss:1000-end.enemies[0].hp,
        missiles:end.players[0].missiles,damage,droneHits};
      const [count,shots,due,landed]=expected[name];
      assert.equal(row.drones,count,name);
      assert.equal(row.shotCount,shots,name);
      assert.ok(radius.every(r=>Math.abs(r-78)<0.001),name);
      assert.ok(moved.every(d=>d>30),name);
      assert.equal(row.missiles,3,name);
      if(due===null)assert.deepEqual(row.firstShot,[],name);
      else {
        assert.equal(row.firstShot.length,1,name);
        assert.ok(Math.abs(row.firstShot[0]-initialTick-due)<=(right?2:0),name);
      }
      assert.ok(Math.abs(damage-landed)<0.002,`${name} expected ${landed}, observed ${damage}, ${JSON.stringify(droneHits)}`);
      if(name==='odd')assert.deepEqual(droneHits.map(h=>h.hp).sort((a,b)=>a-b),[13,65]);
      report.push(row);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete drones: orbit, reserve, power, cadence, multi, fusion, right click');
  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
