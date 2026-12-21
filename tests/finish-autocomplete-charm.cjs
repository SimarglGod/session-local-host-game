// Paired game seeds for the real effect of missile control (W041, W045, W047).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_CHARM_OUTPUT||'tests/_browser/autocomplete/charm.json';
const trials=64;
(async()=>{
  const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let ws;
  try {
    const [data]=await once(server.stdout,'data');
    ws=new WebSocket(new URL('/ws',String(data).trim().split(' ').pop()).href.replace('http:','ws:'));
    ws.binaryType='arraybuffer';
    const queue=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);};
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
    let session=base.session;
    const cases=[
      {name:'manual-control',cards:[],shots:trials},
      {name:'manual-25',cards:[[41,1]],shots:trials},
      {name:'manual-35',cards:[[41,1],[47,1]],shots:trials},
      {name:'manual-75',cards:[[41,1],[47,5]],shots:trials},
      {name:'right-control',cards:[],shots:12,right:true},
      {name:'right-guaranteed',cards:[[45,1]],shots:12,right:true},
    ];
    const key=id=>'autocomplete.wave.'+String(id).padStart(3,'0');
    for(const c of cases){
      const charmed=[];
      for(let seed=0;seed<c.shots;seed++){
        send(session++,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
          trace:true,stationary:true,seed,point:[2085,2160],hp:1000,armor:0}});
        send(session,'pause',{value:true});
        for(const [id,level] of c.cards)send(session,'level',{player:hello.id,talent:key(id),level,prepare:false});
        const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([id,level])=>s.players[0].levels[key(id)]===level));
        assert.equal(ready.players[0].missiles,3);
        send(session,'pause',{value:false});
        send(session,'input',{seq:1,dx:0,dy:0,angle:0,fire:!c.right,reload:false,secondary:!!c.right});
        if(!c.right){
          await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
          send(session,'input',{seq:2,dx:0,dy:0,angle:0,fire:false,reload:false});
        }
        const impact=await read(s=>s.session===session&&s.enemies?.[0]?.hp<1000&&s.field);
        assert.equal(impact.players[0].missiles,c.right?3:2,c.name);
        if(impact.field.controlled[impact.enemies[0].id]>impact.tick)charmed.push(seed);
        send(session,'pause',{value:true});
      }
      report.push({name:c.name,cards:c.cards,hitCount:c.shots,charmedCount:charmed.length,charmedSeeds:charmed});
    }
    const [none,p25,p35,p75,rightNo,rightYes]=report;
    assert.equal(none.charmedCount,0);
    assert.ok(p25.charmedCount>=9&&p25.charmedCount<=24);
    assert.ok(p35.charmedCount>p25.charmedCount);
    assert.ok(p75.charmedCount>=37&&p75.charmedCount<=58);
    assert.ok(p25.charmedSeeds.every(seed=>p35.charmedSeeds.includes(seed)));
    assert.ok(p35.charmedSeeds.every(seed=>p75.charmedSeeds.includes(seed)));
    assert.equal(rightNo.charmedCount,0);
    assert.equal(rightYes.charmedCount,rightYes.hitCount);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log(report.map(r=>[r.name,r.charmedCount,r.hitCount]));
  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
