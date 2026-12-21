// Live missile chain damage and electric fields (Autocomplete W053, W059–066).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'orb-control',cards:[[53,1]],mode:'main'},
  {name:'orb',cards:[[53,1],[55,1]],mode:'main'},
  {name:'drone-control',cards:[[19,1],[22,20],[24,1]],mode:'drone'},
  {name:'drone-chain',cards:[[19,1],[22,20],[24,1],[56,1]],mode:'drone'},
  {name:'barrage-control',cards:[],mode:'alt'},
  {name:'barrage-chain',cards:[[57,1]],mode:'alt'},
];
async function electricSources(url,output=process.env.SESSION_SOURCE_OUTPUT||'tests/_browser/autocomplete/electric-sources.json'){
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
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:c.mode==='main'?[2340,2160]:[2180,2160]}});
      send(session,'pause',{value:true});
      const key=id=>'autocomplete.wave.'+String(id).padStart(3,'0');
      for(const [id,level] of c.cards)send(session,'level',{player:hello.id,talent:key(id),level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([id,level])=>s.players[0].levels[key(id)]===level));
      send(session,'pause',{value:false});
      const opts={dx:0,dy:0,angle:0,reload:false};
      if(c.mode==='main'){
        send(session,'input',{...opts,fire:true,seq:1});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{...opts,fire:false,seq:2});
      }
      if(c.mode==='alt')send(session,'input',{...opts,fire:false,seq:1,secondary:true});
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+44&&s.enemies);
      const samples=all.filter(s=>s.session===session&&s.field&&!s.paused&&s.tick<=end.tick);
      const fields=samples.filter(s=>s.field.electric.length).map(s=>({tick:s.tick,cells:s.field.electric}));
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      report.push({name:c.name,cards:c.cards,missiles:end.players[0].missiles,fields,impacts});
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const hits=name=>byName[name].impacts;
    const indirect=name=>hits(name).filter(r=>r.attack==='impact');
    const exact=(rows,want)=>assert.ok(rows.every(h=>Math.abs(h.hp-want)<0.002));
    assert.deepEqual(byName['orb-control'].fields,[]);
    const orbs=byName.orb.fields.flatMap(f=>f.cells);
    assert.ok(new Set(orbs.map(f=>f.pos.join('/'))).size>=2);
    const missile=hits('orb').find(h=>h.attack==='missile');
    assert.ok(indirect('orb').some(h=>h.tick<missile.tick&&h.hp===8));
    assert.ok(byName.orb.missiles===2);
    assert.deepEqual(indirect('drone-control'),[]);
    assert.deepEqual(indirect('barrage-control'),[]);
    assert.equal(indirect('drone-chain').length,3*hits('drone-chain').filter(r=>r.attack==='drone').length);
    assert.ok(indirect('drone-chain').length>=6);
    exact(indirect('drone-chain'),22.75);
    assert.equal(indirect('barrage-chain').length,3*hits('barrage-chain').filter(r=>r.attack==='barrage').length);
    assert.ok(indirect('barrage-chain').length>=9);
    exact(indirect('barrage-chain'),42);
    assert.equal(byName['drone-chain'].missiles,3);
    assert.equal(byName['barrage-chain'].missiles,3);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS smart rocket field, drone chain and secondary electrical chain');
  } finally {ws.close();}
}
module.exports={electricSources};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await electricSources(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
