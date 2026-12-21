// Live missile chain damage and electric fields (Autocomplete W053, W059–066).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[{name:'no-links',cards:[[53,1],[11,3]]},{name:'links',cards:[[53,1],[11,3],[54,1]]}];
const seeds=[211];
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
    const allCases=cases.flatMap(c=>seeds.map(seed=>({...c,seed,point:[2280,2160]})));
    for(const [i,c] of allCases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:8,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:c.seed,hp:1000,armor:0,point:c.point}});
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
      const arcs=trace.events.filter(r=>r.kind==='impact'&&r.attack==='impact'&&Math.abs(r.hp-9)<0.001);
      const ids=[...new Set(arcs.map(r=>r.target))];
      const immobile=ids.filter(id=>{
        const early=samples.filter(r=>r.tick>=first+2&&r.tick<=first+16).map(s=>s.enemies.find(e=>e.id===id));
        const late=samples.at(-1).enemies.find(e=>e.id===id);
        return early.length>=3&&early.every(e=>e&&e.x===early[0].x&&e.y===early[0].y)&&
          late&&Math.hypot(late.x-early[0].x,late.y-early[0].y)>0.5;
      });
      const controlled=Object.keys(impact.field.controlled).map(Number);
      const time=arcs[0]?.tick;
      const frame=all.find(s=>s.session===session&&s.field&&s.tick>=time&&s.tick<=time+2);
      report.push({name:c.name,point:c.point,first,arcHits:arcs.map(r=>({tick:r.tick,target:r.target,hp:r.hp})),
        activeRockets:frame?.bullets.filter(b=>b.kind==='missile').length??0,lines:frame?.field.lines.filter(l=>l.kind==='arc')??[]});

    }
    const [without,withCard]=report;
    assert.deepEqual(without.arcHits,[]);
    assert.ok(withCard.arcHits.length>=1);
    assert.ok(withCard.arcHits.every(h=>h.tick%16===0&&Math.abs(h.hp-9)<0.002));
    assert.ok(withCard.activeRockets>=2);
    assert.ok(withCard.lines.length>=1);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS flying missile link draws a line and causes real damage');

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
