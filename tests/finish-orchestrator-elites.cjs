// Orchestrator elite creation chance and actual elite damage.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function orchestratorElites(url,output=process.env.SESSION_ORCHESTRATOR_ELITE_OUTPUT||'tests/_browser/orchestrator/elites.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  const packet=o=>ws.send(Buffer.from(JSON.stringify(o)));
  const send=(session,op,extra={})=>packet({session,command:{op,...extra}});
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);};
  const read=async match=>{
    const timeout=Date.now()+20000;
    while(Date.now()<timeout){
      const err=queue.find(s=>s.code);
      if(err)throw new Error(JSON.stringify(err));
      const i=queue.findIndex(match);
      if(i>=0)return queue.splice(0,i+1).at(-1);
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-4).map(s=>[s.op,s.tick,s.session,s.players?.[0]?.gauges])));
  };
  try {
    await once(ws,'open');packet({v:8});
    const hello=await read(s=>s.id);
    send(1,'configure',{map:'campus',mode:'sandbox'});
    await read(s=>s.mode==='sandbox');
    send(1,'select',{class:'orchestrator'});send(1,'ready',{value:true});
    await read(s=>s.players?.[0]?.ready);
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const trials=512;
    const rows=[];
    let no=0;
    for(const level of [0,1,2,3]){
      let elite=0,firstSeed=null;
      for(let i=0;i<trials;i++){
        const seed=21000+i;
        const session=base.session+(++no);
        send(session-1,'scenario',{case:{map:'campus',count:0,wave:1,difficulty:1,enemy:'reptiloid',stationary:true,seed}});
        if(level)send(session,'level',{player:hello.id,talent:'orchestrator.wave.019',level,prepare:false});
        send(session,'input',{seq:1,dx:0,dy:0,angle:0,cursor:142,fire:true,reload:false});
        const s=await read(x=>x.session===session&&x.field?.units?.length===1);
        const hp=s.field.units[0].max_hp;
        assert.ok(hp===100||hp===300);
        if(hp===300){
          elite++;
          firstSeed??=seed;
        }
      }
      const row={level,trials,seedRange:[21000,21511],elite,firstSeed};
      assert.ok(Math.abs(elite/trials-level*.25)<=.07,JSON.stringify(row));
      rows.push(row);console.log(JSON.stringify(row));
    }
    assert.equal(rows[0].elite,0);
    const damage=[];
    const seed=rows[3].firstSeed;
    assert.ok(seed);
    for(const level of [0,3]){
      const session=base.session+(++no);
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed,hp:5000,armor:0,point:[2210,2160]}});
      if(level)send(session,'level',{player:hello.id,talent:'orchestrator.wave.019',level,prepare:false});
      send(session,'input',{seq:1,dx:0,dy:0,angle:0,cursor:142,fire:true,reload:false});
      const s=await read(x=>x.session===session&&x.field?.units?.length===1);
      const hp=s.field.units[0].max_hp;
      await read(x=>x.session===session&&x.tick>=s.tick+18);
      send(session,'report');
      const report=await read(x=>x.session===session&&x.op==='lab_report');
      const hit=report.events.find(e=>e.kind==='impact'&&e.attack==='agent');
      damage.push({level,seed,hp,hpLost:hit?.hp});
    }
    assert.deepEqual(damage.map(row=>[row.hp,row.hpLost]),[[100,12],[300,36]]);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify({rows,damage},null,2)+'\n');
    console.log('PASS Orchestrator elite probability and triple health and attack damage');
  } finally {ws.close();}
}

module.exports={orchestratorElites};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await orchestratorElites(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
