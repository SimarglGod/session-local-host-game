// Observe actual charge use over identical scenario seeds (Autocomplete W006).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_CHARGE_OUTPUT||'tests/_browser/autocomplete/charge-use.json';
const trials=96;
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
    for(const level of [0,1,5]){
      const saved=[];
      for(let seed=0;seed<trials;seed++){
        send(session++,'scenario',{case:{map:'campus',count:0,wave:1,difficulty:1,enemy:'reptiloid',
          trace:true,stationary:true,seed}});
        send(session,'pause',{value:true});
        if(level>0)send(session,'level',{player:hello.id,talent:'autocomplete.wave.006',level,prepare:false});
        const ready=await read(s=>s.session===session&&s.paused&&s.players&&
          Number(s.players[0].levels['autocomplete.wave.006']??0)===level);
        assert.equal(ready.players[0].missiles,3);
        send(session,'pause',{value:false});
        send(session,'input',{seq:1,dx:0,dy:0,angle:0,fire:true,reload:false});
        const attack=await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{seq:2,dx:0,dy:0,angle:0,fire:false,reload:false});
        send(session,'pause',{value:true});
        assert.equal(attack.bullets.filter(b=>b.kind==='missile').length,1);
        assert.ok([2,3].includes(attack.players[0].missiles));
        if(attack.players[0].missiles===3)saved.push(seed);
      }
      report.push({level,savedCount:saved.length,trials,savedSeeds:saved});
    }
    assert.equal(report[0].savedCount,0);
    assert.ok(report[1].savedCount>=4&&report[1].savedCount<=18);
    assert.ok(report[2].savedCount>=35&&report[2].savedCount<=65);
    assert.ok(report[1].savedSeeds.every(seed=>report[2].savedSeeds.includes(seed)));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log(report.map(r=>[r.level,r.savedCount]));
  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
