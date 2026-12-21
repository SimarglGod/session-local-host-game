// Compare an inherited heavy warhead to ordinary automatic rockets.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'ordinary',cards:[['autocomplete.boss.005',1]]},
  {name:'heavy',cards:[['autocomplete.boss.005',1],['autocomplete.wave.004',1]]},
  {name:'additional',cards:[['autocomplete.boss.005',1],['autocomplete.wave.001',2]]},
];
async function fullAutomation(url,output=process.env.SESSION_AUTOMATION_OUTPUT||'tests/_browser/autocomplete/full-automation.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2085,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      const first=await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='auto_missile'));
      const launchTick=first.bullets.find(b=>b.kind==='auto_missile').expires-154;
      await read(s=>s.session===session&&s.tick>=launchTick+29);
      send(session,'pause',{value:true});
      const end=await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const hits=trace.events.filter(r=>r.kind==='impact'&&r.attack==='auto_missile').map(({tick,hp})=>({tick,hp}));
      report.push({name:c.name,initialTick:ready.tick,launchTick,count:first.bullets.filter(b=>b.kind==='auto_missile').length,
        charges:end.players[0].missiles,hits});
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [normal,heavy,extra]=report;
    assert.deepEqual(normal.hits.map(h=>h.hp),[48]);
    assert.deepEqual(heavy.hits.map(h=>h.hp).sort((a,b)=>a-b),[48,96],
      'inherited heavy rocket must keep its double damage');
    assert.deepEqual(extra.hits.map(h=>h.hp),[48,48,48]);
    assert.ok(report.every(r=>r.charges===3&&r.launchTick-r.initialTick===103));
    console.log('PASS Full Automation: extra rockets and a real double-power automatic missile');
  } finally {ws.close();}
}
module.exports={fullAutomation};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await fullAutomation(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
