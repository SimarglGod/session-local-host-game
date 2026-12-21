// Live missile chain damage and electric fields (Autocomplete W053, W059–066).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'none',cards:[]}, {name:'chain',cards:[[53,1]]},
  {name:'boost',cards:[[53,1],[59,2]]}, {name:'long',cards:[[53,1],[60,1]]},
  {name:'many',cards:[[53,1],[61,1]]}, {name:'conductivity',cards:[[53,1],[63,1]],second:true},
  {name:'conductivity-control',cards:[[53,1]],second:true}, {name:'fields',cards:[[53,1],[65,1]]},
  {name:'double',cards:[[53,1],[66,1]]},
];
async function electricChains(url,output=process.env.SESSION_ELECTRIC_OUTPUT||'tests/_browser/autocomplete/electric-chains.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:8,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2180,2160]}});
      send(session,'pause',{value:true});
      const key=id=>'autocomplete.wave.'+String(id).padStart(3,'0');
      for(const [id,level] of c.cards)send(session,'level',{player:hello.id,talent:key(id),level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([id,level])=>s.players[0].levels[key(id)]===level));
      send(session,'pause',{value:false});
      const opts={dx:0,dy:0,angle:0,reload:false};
      let seq=0,attackCount=0;
      const shot=async()=>{
        send(session,'input',{...opts,fire:true,seq:++seq});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{...opts,fire:false,seq:++seq});
        const start=await read(s=>s.session===session&&s.bullets&&s.players[0].missiles===2-attackCount&&s.bullets.every(b=>b.kind!=='missile'));
        attackCount++;
        return start;
      };
      const first=await shot();
      if(c.second){
        await read(s=>s.session===session&&s.tick>=ready.tick+36);
        await shot();
        await read(s=>s.session===session&&s.tick>=ready.tick+155);
        await shot();
      }
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+(c.name==='fields'?170:c.second?178:32));
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      report.push({name:c.name,cards:c.cards,missiles:end.players[0].missiles,
        firstFields:first.field.electric,lastFields:end.field.electric,impacts});
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const hits=(name,n=0)=>{
      const r=byName[name], shot=r.impacts.filter(h=>h.attack==='missile')[n];
      assert.ok(shot,name);
      assert.equal(shot.hp,120,name);
      return r.impacts.filter(h=>h.tick===shot.tick&&h.attack==='impact');
    };
    const exact=(name,count,injury,shot=0)=>{
      const actual=hits(name,shot);
      assert.equal(actual.length,count,name);
      assert.ok(actual.every(h=>Math.abs(h.hp-injury)<0.002),name);
    };
    exact('none',0,0);
    exact('chain',3,42);
    exact('boost',3,54.6);
    exact('long',4,42);
    exact('many',5,42);
    exact('double',6,42);
    assert.equal(new Set(hits('double').map(h=>h.target)).size,3);
    exact('conductivity',3,42);
    const conductive=byName.conductivity.impacts.filter(r=>r.attack==='missile');
    assert.ok(conductive[2].tick-conductive[0].tick>128);
    assert.ok(conductive[2].tick-conductive[1].tick<128);
    for(const n of [1,2]){
      exact('conductivity',3,50.4,n);
      exact('conductivity-control',3,42,n);
    }
    const fields=byName.fields;
    const fieldStart=fields.impacts.find(r=>r.attack==='missile').tick;
    assert.equal(fields.firstFields.length,3);
    assert.ok(fields.firstFields.every(f=>f.end-fieldStart===128));
    assert.deepEqual(fields.lastFields,[]);
    const later=fields.impacts.filter(h=>h.tick>fieldStart);
    assert.ok(later.length>100&&later.every(h=>h.tick<fieldStart+128&&Math.abs(h.hp-8.4)<0.002));
    for(const row of report){
      const impacts=row.impacts;
      row.damageByTick=Object.entries(Object.groupBy(impacts,r=>r.tick)).map(([t,rows])=>({
        tick:Number(t),count:rows.length,distinct:new Set(rows.map(r=>r.target)).size,
        damage:rows.reduce((a,r)=>a+r.hp,0)
      }));
      if(row.name==='fields')row.impacts=impacts.filter(r=>r.tick<=fieldStart+1);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete electricity: realistic chain hits, timed fields and conductivity refresh');
  } finally {ws.close();}
}
module.exports={electricChains};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await electricChains(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
