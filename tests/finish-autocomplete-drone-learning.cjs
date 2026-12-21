// Observe actual shots from legendary Autocomplete orbital drones.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'ordinary',cards:[['autocomplete.wave.019',1]]},
  {name:'learning',cards:[['autocomplete.boss.010',1]]},
];
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_LEARNING_OUTPUT||"tests/_browser/autocomplete/learning.json";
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
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:16,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:13.2,armor:0,point:[2020,2320]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      const t=290;
      const end=await read(s=>s.session===session&&s.tick>=t&&s.enemies);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const samples=all.filter(s=>s.session===session&&!s.paused&&s.field&&s.tick<=end.tick);
      const projectiles=new Map();
      for(const row of samples)for(const z of row.bullets)if(['drone','missile'].includes(z.kind)){
        projectiles.set(z.id,{kind:z.kind,id:z.id,launchTick:z.expires-(z.kind==='drone'?64:154)});
      }
      const row={...c,initialTick:ready.tick,stock:end.players[0].missiles,drones:end.field.drones.length,
        projectiles:[...projectiles.values()],impacts:trace.events.filter(r=>r.kind==='impact')
          .map(({tick,attack,executor,target,hp,raw})=>({tick,attack,executor,target,hp,raw})),
         kills:trace.events.filter(r=>r.kind==='enemy_defeated').map(({tick,target})=>({tick,target})),
         sequence:trace.events.filter(r=>r.kind==='enemy_defeated'||r.kind==='impact')
           .map(({kind,tick,raw})=>({kind,tick,raw}))};
      report.push(row);
    }
    for(const row of report){
      let kills=0;
      for(const event of row.sequence){
        if(event.kind==='enemy_defeated')kills++;
        else assert.ok(Math.abs(event.raw-(13+(row.name==='learning'?kills*0.5:0)))<0.002,JSON.stringify(event));
      }
      assert.equal(row.stock,3);
      assert.ok(kills>=3);
    }
    assert.ok(report[1].impacts.some(h=>h.raw>=15));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS each confirmed drone kill adds exactly half a point to subsequent base damage');
    
  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
