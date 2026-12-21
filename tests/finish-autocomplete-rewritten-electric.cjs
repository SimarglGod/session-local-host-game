// Observe actual controlled-enemy attacks triggered by Skip.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'control',cards:[['autocomplete.wave.043',1],['autocomplete.boss.008',1]],enemy:'reptiloid'},
  {name:'rewrite-chain',cards:[['autocomplete.wave.043',1],['autocomplete.boss.008',1],['autocomplete.wave.053',1]],enemy:'reptiloid'},
  {name:'rewrite-fields',cards:[['autocomplete.wave.043',1],['autocomplete.boss.008',1],['autocomplete.wave.053',1],['autocomplete.wave.065',1]],enemy:'reptiloid'},
];
async function controlSources(url,output=process.env.SESSION_REWRITE_OUTPUT||'tests/_browser/autocomplete/rewrite-chain.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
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
      send(session-1,'scenario',{case:{map:'campus',count:6,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2300,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      send(session,'input',{dx:0,dy:0,fire:false,reload:false,angle:0,seq:1,shift:true});
      const start=await read(s=>s.session===session&&s.tick>=ready.tick+4&&s.field);
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+58&&s.field);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      const row={...c,initialTick:ready.tick,control:start.field.controlled,positions:start.enemies.map(e=>({id:e.id,x:e.x,y:e.y})),
        finalHp:end.enemies.map(e=>({id:e.id,hp:e.hp})),fields:end.field.electric,impacts};
      report.push(row);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [control,chain,fields]=report;
    assert.equal(control.impacts.filter(h=>h.attack==='missile').length,3);
    assert.ok(control.impacts.every(h=>h.attack==='missile'&&h.hp===24));
    for(const row of [chain,fields]){
      const controlled=new Set(Object.keys(row.control).map(Number));
      assert.ok(row.finalHp.filter(e=>controlled.has(e.id)).every(e=>e.hp===1000),
        'electric effects of a controlled missile cannot harm allied controlled enemies');
      assert.ok(row.impacts.some(h=>h.attack==='impact'&&!controlled.has(h.target)&&Math.abs(h.hp-8.4)<0.002));
      assert.ok(row.impacts.every(h=>!controlled.has(h.target)));
    }
    assert.ok(fields.fields.length>0);
    assert.ok(fields.impacts.some(h=>h.attack==='impact'&&Math.abs(h.hp-1.68)<0.002));
    console.log('PASS rewritten missiles retain real electric damage without friendly fire, including fields');
  } finally {ws.close();}
}
module.exports={controlSources};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await controlSources(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
