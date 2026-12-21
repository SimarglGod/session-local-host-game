// An actual late Antilev explosion triggers an electrical response once per cooldown.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[0,1].map(level=>({
  name:'electric-return',id:58,level,point:[2085,2160],count:4,enemy:'antilev',
}));
async function returnElectric(url,output=process.env.SESSION_RETALIATE_OUTPUT||'tests/_browser/autocomplete/return-electric.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:c.count,wave:1,difficulty:1,enemy:c.enemy||'reptiloid',
        trace:true,stationary:c.stationary||false,seed:211,hp:1000,armor:0,shield:c.shield,point:c.point}});
      send(session,'pause',{value:true});
      const key='autocomplete.wave.'+String(c.id).padStart(3,'0');
      if(c.level)send(session,'level',{player:hello.id,talent:key,level:c.level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===c.level);
      const initialTick=ready.tick;
      send(session,'pause',{value:false});
      if(c.id!==58){
        const p=ready.players[0];
        const angle=Math.atan2(c.point[1]-p.y,c.point[0]-p.x);
        send(session,'input',{seq:1,dx:0,dy:0,angle,fire:true,reload:false});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{seq:2,dx:0,dy:0,angle,fire:false,reload:false});
      }
      const final=105;
      await read(s=>s.session===session&&s.tick>=initialTick+final&&s.enemies);
      const samples=all.filter(s=>s.enemies&&s.session===session&&!s.paused&&s.tick<=initialTick+final+2);
      const end=samples.at(-1);
      const e=end.enemies.map(x=>({hp:x.hp,shield:x.protection.shield}));
      const ids=new Map();
      for(const row of samples)for(const b of row.bullets.filter(b=>b.kind==='missile'))ids.set(b.id,b.expires-154);
      send(session,'pause',{value:true}); await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const hits=trace.events.filter(r=>r.tick<=end.tick&&['impact','player_hit','telegraph','cancel'].includes(r.kind));
      const hitAt=hits[0]?.tick;
      const slowRows=samples.filter(s=>s.tick>=hitAt+2&&s.tick<=hitAt+18);
      const delta=slowRows.length>1&&slowRows[0].enemies.length?{
        from:slowRows[0].tick,to:slowRows.at(-1).tick,
        perTick:Math.hypot(slowRows.at(-1).enemies[0].x-slowRows[0].enemies[0].x,slowRows.at(-1).enemies[0].y-slowRows[0].enemies[0].y)/(slowRows.at(-1).tick-slowRows[0].tick)
      }:null;
      const playerHit=samples.find(s=>s.players[0].hp<ready.players[0].hp);
      report.push({name:c.name,id:c.id,level:c.level,initialTick,targets:e,
        launches:[...ids.values()],stock:end.players[0].missiles,hits,delta,
        firstPlayerDamage:playerHit?{at:playerHit.tick,hp:playerHit.players[0].hp}:null});

    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [without,withCard]=report;
    for(const row of report){
      assert.ok(row.firstPlayerDamage&&row.firstPlayerDamage.hp<90);
      assert.equal(row.stock,3);
      assert.equal(row.launches.length,0);
    }
    assert.equal(without.hits.filter(h=>h.kind==='impact').length,0);
    const arcs=withCard.hits.filter(h=>h.kind==='impact');
    assert.equal(arcs.length,3,'the first late explosion must trigger a three-target chain');
    assert.equal(new Set(arcs.map(h=>h.tick)).size,1,'no repeat inside the cooldown');
    assert.ok(arcs.every(h=>Math.abs(h.hp-42)<0.002));
    assert.ok(Math.abs(arcs[0].tick-withCard.firstPlayerDamage.at)<=2);
    console.log('PASS late electrical retaliation: three hits and no second chain inside one second');
  } finally {ws.close();}
}
module.exports={returnElectric};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await returnElectric(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
