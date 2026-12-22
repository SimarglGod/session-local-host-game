// Natural attacks must not hurt friendly controlled enemies. The actual B014
// death route is covered by last_signal_fires_after_actual_critical_rift_death.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'control',cards:[['autocomplete.wave.043',1]],enemy:'reptiloid'},
  {name:'last-signal',cards:[['autocomplete.wave.043',1],['autocomplete.boss.014',1]],enemy:'reptiloid'},
];
async function lastSignal(url,output=process.env.SESSION_LAST_SIGNAL_OUTPUT||'tests/_browser/autocomplete/last-signal.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:4,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,stationary:true,seed:211,hp:150,armor:0,point:[2300,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      send(session,'input',{dx:0,dy:0,fire:false,reload:false,angle:0,seq:1,shift:true});
      const start=await read(s=>s.session===session&&s.tick>=ready.tick+4&&s.field);
      const player=start.players.find(p=>p.id===hello.id);
      const target=start.enemies.find(e=>!Object.hasOwn(start.field.controlled,e.id));
      assert.ok(player&&target,'controlled and hostile actors must be present before firing');
      const aim=Math.atan2(target.y-player.y,target.x-player.x);
      send(session,'input',{dx:0,dy:0,fire:true,reload:false,angle:aim,seq:2});
      await read(s=>s.session===session&&s.enemies?.length<4);
      send(session,'input',{dx:0,dy:0,fire:false,reload:false,angle:0,seq:3});
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+32&&s.field);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      const row={...c,initialTick:ready.tick,control:start.field.controlled,positions:start.enemies.map(e=>({id:e.id,x:e.x,y:e.y})),
        aim,target:target.id,fireTick:start.tick,finalHp:end.enemies.map(e=>({id:e.id,hp:e.hp})),impacts,kills:trace.events.filter(r=>r.kind==='enemy_defeated').map(({tick,target})=>({tick,target})),
        alliedKills:trace.events.filter(r=>r.kind==='ally_defeated').map(({tick,target})=>({tick,target}))};
      report.push(row);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log(JSON.stringify(report));
    for(const row of report){
      assert.equal(Object.keys(row.control).length,3);
      assert.equal(row.kills.length,1);
      assert.equal(row.kills[0].target,row.target);
      assert.ok(row.kills[0].tick<row.fireTick+32,'manual rocket must kill before the next controlled volley');
      assert.ok(!Object.hasOwn(row.control,row.kills[0].target),
        'the manual rocket must pass controlled allies and kill the hostile target');
      assert.equal(row.alliedKills.length,0);
      assert.equal(row.finalHp.length,3);
      assert.ok(row.finalHp.every(e=>Object.hasOwn(row.control,e.id)&&e.hp===150),
        'all three controlled allies must survive without any loss of HP');
      assert.ok(row.impacts.some(e=>e.attack==='missile'&&e.target===row.kills[0].target),
        'the actual rocket must reach the hostile target');
    }
    console.log('PASS rockets preserve controlled allies with or without Last Signal');
  } finally {ws.close();}
}
module.exports={lastSignal};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await lastSignal(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
