// Confirm that critical damage follows the same inherited share as other offense.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'crit-owner',cards:[['autocomplete.wave.043',1],['autocomplete.wave.046',5],['common.boss.006',1]],enemy:'reptiloid'},
  {name:'crit-half',cards:[['autocomplete.wave.043',1],['autocomplete.wave.046',5],['common.boss.006',1],['autocomplete.wave.052',1]],enemy:'reptiloid'},
];
async function inheritedCritical(url,output=process.env.SESSION_CRITICAL_OUTPUT||'tests/_browser/autocomplete/inherited-critical.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
    ws.binaryType='arraybuffer';
    const queue=[],all=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
    await once(ws,'open');ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+13000;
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
      send(session-1,'scenario',{case:{map:'campus',count:4,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2300,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      send(session,'input',{dx:0,dy:0,fire:false,reload:false,angle:0,seq:1,shift:true});
      const start=await read(s=>s.session===session&&s.tick>=ready.tick+4&&s.field);
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+155&&s.field);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      const row={...c,initialTick:ready.tick,control:start.field.controlled,positions:start.enemies.map(e=>({id:e.id,x:e.x,y:e.y})),
        finalHp:end.enemies.map(e=>({id:e.id,hp:e.hp})),impacts};
      report.push(row);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [without,withCard]=report;
    assert.equal(without.impacts.length,9);
    assert.equal(withCard.impacts.length,9);
    assert.ok(without.impacts.every(h=>h.hp===24),'without inheritance all hits stay at 24');
    assert.ok(withCard.impacts.every(h=>h.hp===24||h.hp===48),'an inherited triple becomes a double');
    assert.ok(withCard.impacts.some(h=>h.hp===48),'at least one critical was measured');
    console.log('PASS Command Inheritance: critical damage no longer bypasses the inherited share');
  } finally {ws.close();}
}
module.exports={inheritedCritical};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await inheritedCritical(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
