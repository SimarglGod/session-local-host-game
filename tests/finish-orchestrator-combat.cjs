// Orchestrator real agent death refunds, penetration and shield attacks.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function orchestratorCombat(url,output=process.env.SESSION_ORCHESTRATOR_COMBAT_OUTPUT||'tests/_browser/orchestrator/combat.json'){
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
    const cases=[
      ...[0,1,3,5].map(level=>({name:'loss',index:9,level})),
      {name:'removal',index:9,level:5,manual:true},
      ...[0,1,5].map(level=>({name:'pierce',index:14,level})),
      ...[0,1,3,5].map(level=>({name:'armor',index:15,level})),
      ...[0,1,3,5].map(level=>({name:'shield',index:15,level,shield:100})),
    ];
    const rows=[];
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      const loss=c.index===9&&!c.manual;
      const pierce=c.index===14;
      send(session-1,'scenario',{case:{map:'campus',count:c.manual?0:pierce?2:1,wave:loss?3600:1,difficulty:loss?3:1,enemy:'reptiloid',
        trace:true,stationary:!loss,seed:211,hp:5000,armor:c.index===15?100:0,shield:c.shield,point:[2210,2160]}});
      send(session,'pause',{value:true});
      const talent='orchestrator.wave.0'+String(c.index).padStart(2,'0');
      if(c.level)send(session,'level',{player:hello.id,talent,level:c.level,prepare:false});
      await read(s=>s.session===session&&s.paused&&s.players?.[0]&&Number(s.players[0].levels[talent]??0)===c.level);
      send(session,'pause',{value:false});
      const own=s=>s.session===session&&!s.paused&&s.players?.length;
      const opts={seq:1,dx:0,dy:0,angle:pierce?Math.atan2(94.55,86.8):0,cursor:pierce?Math.hypot(94.55,86.8):loss?183:142,fire:true,reload:false};
      send(session,'input',opts);
      const start=await read(s=>own(s)&&s.players[0].gauges.bars.length>0);
      send(session,'input',{...opts,seq:2,fire:false});
      if(c.manual){
        await read(s=>own(s)&&s.tick>=start.tick+4);
        send(session,'input',{...opts,seq:3,fire:false,action:'remove'});
      }
      const end=await read(s=>own(s)&&s.tick>=start.tick+33);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const report=await read(s=>s.session===session&&s.op==='lab_report');
      const placed=report.events.find(e=>e.kind==='placed');
      const row={...c,placed:placed?.tick,deadline:end.players[0].gauges.bars[0]?.[1],
        units:end.field.units?.length,unitHits:report.events.filter(e=>e.kind==='unit_hit').map(e=>[e.tick,e.amount]),
        hits:report.events.filter(e=>e.kind==='impact'&&e.attack==='agent').map(e=>[e.tick,e.hp,e.shield,e.target])};
      console.log(JSON.stringify(row));rows.push(row);
    }
    const by=(name,level)=>rows.find(r=>r.name===name&&r.level===level);
    const near=(got,want,tol=.005)=>assert.ok(Math.abs(got-want)<=tol,JSON.stringify({got,want}));
    for(const level of [0,1,3,5]){
      const r=by('loss',level);
      assert.equal(r.units,0);
      assert.ok(r.unitHits.some(e=>e[1]===100));
      assert.equal(r.deadline-r.placed,1280-128*level);
    }
    const manual=by('removal',5);
    assert.deepEqual(manual.unitHits,[]);
    assert.equal(manual.units,0);
    assert.equal(manual.deadline-manual.placed,1280);
    assert.equal(new Set(by('pierce',0).hits.map(x=>x[3])).size,1);
    assert.equal(new Set(by('pierce',1).hits.map(x=>x[3])).size,2);
    assert.equal(new Set(by('pierce',5).hits.map(x=>x[3])).size,2);
    for(const level of [0,1,3,5]){
      const divisor=1+1-Math.min(1,.2*level);
      near(by('armor',level).hits[0][1],12/divisor);
      near(by('shield',level).hits[0][2],12*(1+.25*level)/divisor);
      assert.equal(by('shield',level).hits[0][1],0);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real agent casualty, manual removal, penetration and shield impacts');
  } finally {ws.close();}
}

module.exports={orchestratorCombat};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await orchestratorCombat(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
