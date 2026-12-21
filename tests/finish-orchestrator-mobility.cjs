// Agent command formation, mobility, physical walls and attacks in motion.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function orchestratorMobility(url,output=process.env.SESSION_ORCHESTRATOR_MOTION_OUTPUT||'tests/_browser/orchestrator/mobility.json'){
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
    const rows=[];
    let i=0;
    for(const index of [10,11,12]){
      for(const enabled of [false,true]){
        const session=base.session+(++i);
        send(session-1,'scenario',{case:{map:'campus',count:index===11?1:0,wave:1,difficulty:1,enemy:'reptiloid',
          trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2328,2160]}});
        send(session,'pause',{value:true});
        const talent='orchestrator.wave.0'+index;
        if(enabled)send(session,'level',{player:hello.id,talent,level:1,prepare:false});
        await read(s=>s.session===session&&s.paused&&s.players?.[0]&&Boolean(s.players[0].levels[talent])===enabled);
        send(session,'pause',{value:false});
        const own=s=>s.session===session&&!s.paused&&s.players?.length;
        const opts={seq:1,dx:0,dy:0,angle:0,cursor:{10:275,11:220,12:548}[index],fire:false,reload:false};
        send(session,'input',{...opts,action:'cycle'});
        await read(s=>own(s)&&s.players[0].kit.order===1);
        send(session,'input',{...opts,seq:2,fire:true});
        const start=await read(s=>own(s)&&s.field.units?.length===1);
        send(session,'input',{...opts,seq:3});
        const end=await read(s=>own(s)&&s.tick>=start.tick+(index===12?65:16));
        send(session,'pause',{value:true});
        await read(s=>s.session===session&&s.paused);
        send(session,'report');
        const report=await read(s=>s.session===session&&s.op==='lab_report');
        const impacts=report.events.filter(e=>e.kind==='impact'&&e.attack==='agent'&&e.tick<=end.tick);
        const row={index,enabled,from:start.tick,to:end.tick,x0:start.field.units[0].x,x1:end.field.units[0].x,
          speed:(start.field.units[0].x-end.field.units[0].x)/(end.tick-start.tick),
          hits:impacts.map(e=>[e.tick,e.hp])};
        console.log(JSON.stringify(row));rows.push(row);
      }
    }
    const [normal,search,wait,shoot,wall,phase]=rows;
    assert.ok(Math.abs(normal.speed-260/64)<.003&&Math.abs(search.speed-520/64)<.003);
    assert.ok(wait.speed>3&&shoot.speed>3);
    assert.deepEqual(wait.hits,[]);
    assert.equal(shoot.hits[0]?.[1],12);
    assert.ok(wall.x1>=2494&&phase.x1<2440);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
    console.log('PASS Orchestrator double pursuit-free movement, fire while moving and phase movement');
  } finally {ws.close();}
}

module.exports={orchestratorMobility};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await orchestratorMobility(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
