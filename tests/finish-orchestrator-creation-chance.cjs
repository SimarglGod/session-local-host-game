// Reproducible probability probe with actual Orchestrator placements.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function orchestratorCreationChance(url,output=process.env.SESSION_ORCHESTRATOR_CHANCE_OUTPUT||'tests/_browser/orchestrator/chance.json'){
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
    const trials=Number(process.env.SESSION_ORCHESTRATOR_CHANCE_TRIALS||512);
    assert.ok(Number.isInteger(trials)&&trials>=64&&trials<=2048);
    const rows=[];
    let no=0;
    for(const [freeLevel,extraLevel] of [[0,0],[1,1],[3,2],[5,4]]){
      const samples=[0,0];
      let free=0,extra=0;
      for(let i=0;i<trials;i++){
        const session=base.session+(++no);
        send(session-1,'scenario',{case:{map:'campus',count:0,wave:1,difficulty:1,enemy:'reptiloid',stationary:true,seed:19000+i}});
        if(freeLevel)send(session,'level',{player:hello.id,talent:'orchestrator.wave.005',level:freeLevel,prepare:false});
        if(extraLevel)send(session,'level',{player:hello.id,talent:'orchestrator.wave.006',level:extraLevel,prepare:false});
        send(session,'input',{seq:1,dx:0,dy:0,angle:0,cursor:142,fire:true,reload:false});
        const s=await read(x=>x.session===session&&x.field?.units?.length>0);
        const units=s.field.units.length;
        const stock=s.players[0].kit.stock;
        assert.ok(units===1||units===2);
        assert.ok(stock===2||stock===3);
        samples[units-1]++;
        free+=Number(stock===3);
        extra+=units-1;
      }
      const row={freeLevel,extraLevel,trials,seedRange:[19000,19000+trials-1],free,extra,unitCounts:samples};
      rows.push(row);console.log(JSON.stringify(row));
    }
    const tolerance=Math.max(.055,1.55/Math.sqrt(trials));
    for(const row of rows){
      assert.ok(Math.abs(row.free/trials-row.freeLevel/10)<=tolerance,JSON.stringify(row));
      assert.ok(Math.abs(row.extra/trials-row.extraLevel/5)<=tolerance,JSON.stringify(row));
    }
    assert.deepEqual([rows[0].free,rows[0].extra],[0,0]);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
    console.log('PASS Orchestrator creation probabilities for actual placements');
  } finally {ws.close();}
}

module.exports={orchestratorCreationChance};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await orchestratorCreationChance(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
