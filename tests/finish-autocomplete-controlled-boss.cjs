// A real minion changes sides and hits the teacher (Autocomplete W050).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_CONTROL_OUTPUT||'tests/_browser/autocomplete/control-boss.json';
const cases=[
  {name:'boss-control',cards:[['autocomplete.wave.043',1]],enemy:'shizik'},
  {name:'boss-target',cards:[['autocomplete.wave.043',1],['autocomplete.wave.050',1]],enemy:'shizik'},
];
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
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:c.enemy,attack:2,
        trace:true,stationary:false,seed:211,hp:5000,armor:0,point:[2300,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      await read(s=>s.session===session&&s.enemies?.some(e=>e.art==='antilev'));
      send(session,'input',{dx:0,dy:0,fire:false,reload:false,angle:0,seq:1,shift:true});
      const start=await read(s=>s.session===session&&s.field&&Object.keys(s.field.controlled).length>=1);
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+78&&s.field);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      const row={...c,initialTick:ready.tick,control:start.field.controlled,positions:start.enemies.map(e=>({id:e.id,x:e.x,y:e.y})),
        finalHp:end.enemies.map(e=>({id:e.id,hp:e.hp})),impacts};
      report.push(row);console.log(JSON.stringify(row));
    }
    for(const [i,row] of report.entries()){
      assert.equal(row.impacts.length,2);
      assert.ok(row.impacts.every(hit=>hit.target===row.positions[0].id&&hit.hp===24*(i+1)));
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS controlled minion damage against teacher: 24 / 48');



  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
