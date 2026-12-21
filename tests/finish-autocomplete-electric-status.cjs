// Live missile chain damage and electric fields (Autocomplete W053, W059–066).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'control',cards:[[53,1]]},{name:'stun',cards:[[53,1],[62,5]]},
  {name:'charm',cards:[[53,1],[67,5]]},
];
const seeds=[3,9,18,24,51,211,419,741];
async function electricStatus(url,output=process.env.SESSION_SIGNAL_OUTPUT||'tests/_browser/autocomplete/electric-status.json'){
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
    const allCases=cases.flatMap(c=>seeds.map(seed=>({...c,seed}))).concat([
      {name:'crossing-control',cards:[[53,1]],seed:211,againstWall:true},
      {name:'crossing',cards:[[53,1],[64,1]],seed:211,againstWall:true},
    ]);
    for(const [i,c] of allCases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:8,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:!!c.againstWall,seed:c.seed,hp:1000,armor:0,point:c.againstWall?[2427,2160]:[2300,2160]}});
      send(session,'pause',{value:true});
      const key=id=>'autocomplete.wave.'+String(id).padStart(3,'0');
      for(const [id,level] of c.cards)send(session,'level',{player:hello.id,talent:key(id),level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([id,level])=>s.players[0].levels[key(id)]===level));
      send(session,'pause',{value:false});
      const opts={dx:0,dy:0,angle:0,reload:false};
      send(session,'input',{...opts,fire:true,seq:1});
      await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
      send(session,'input',{...opts,fire:false,seq:2});
      const impact=await read(s=>s.session===session&&s.enemies?.some(e=>e.hp<1000)&&s.field);
      const end=await read(s=>s.session===session&&s.tick>=impact.tick+26&&s.enemies);
      const samples=all.filter(s=>s.session===session&&s.enemies&&!s.paused&&s.tick>=impact.tick&&s.tick<=end.tick);
      send(session,'pause',{value:true}); await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const first=trace.events.find(r=>r.kind==='impact'&&r.attack==='missile').tick;
      const arcs=trace.events.filter(r=>r.tick===first&&r.kind==='impact'&&r.attack==='impact');
      const ids=[...new Set(arcs.map(r=>r.target))];
      const immobile=ids.filter(id=>{
        const early=samples.filter(r=>r.tick>=first+2&&r.tick<=first+16).map(s=>s.enemies.find(e=>e.id===id));
        const late=samples.at(-1).enemies.find(e=>e.id===id);
        return early.length>=3&&early.every(e=>e&&e.x===early[0].x&&e.y===early[0].y)&&
          late&&Math.hypot(late.x-early[0].x,late.y-early[0].y)>0.5;
      });
      const controlled=Object.keys(impact.field.controlled).map(Number);
      report.push({name:c.name,seed:c.seed,first,arcHits:arcs.map(r=>({target:r.target,hp:r.hp})),immobile,controlled});

    }
    const rows=name=>report.filter(r=>r.name===name);
    assert.ok(rows('control').every(r=>r.immobile.length===0&&r.controlled.length===0));
    const stunned=rows('stun').flatMap(r=>r.immobile);
    assert.ok(stunned.length>=6);
    assert.ok(rows('stun').every(r=>r.immobile.every(id=>r.arcHits.some(h=>h.target===id))));
    const captured=rows('charm').flatMap(r=>r.controlled);
    assert.ok(captured.length>=6);
    assert.ok(rows('charm').every(r=>r.controlled.every(id=>r.arcHits.some(h=>h.target===id&&Math.abs(h.hp-42)<0.002))));
    const control=rows('crossing-control')[0], crossing=rows('crossing')[0];
    assert.equal(new Set(control.arcHits.map(r=>r.target)).size,3);
    assert.ok(new Set(crossing.arcHits.map(r=>r.target)).size>=5);
    assert.ok(crossing.arcHits.length>control.arcHits.length);
    assert.ok(crossing.arcHits.every(h=>Math.abs(h.hp-42)<0.002));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS electric stun and release, signal control and actual crossing damage');
  } finally {ws.close();}
}
module.exports={electricStatus};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await electricStatus(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
