// Orchestrator real agent creation, profiles and multi-shot hits.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'assault',cards:[],profile:0},
  {name:'heavy',cards:[[1,1]],profile:1},
  {name:'sniper',cards:[[2,1]],profile:2},
  {name:'saboteur',cards:[[3,1]],profile:3},
  {name:'reserve',cards:[[4,2]],profile:0},
  {name:'double-create',cards:[[7,1]],profile:0},
  {name:'mass-create',cards:[[8,1]],profile:0},
  {name:'both-create',cards:[[7,1],[8,1]],profile:0},
  {name:'barrel',cards:[[13,1]],profile:0},
  {name:'barrels-seven',cards:[[13,7]],profile:0},
  {name:'double-volley',cards:[[20,1]],profile:0},
  {name:'assault-volley',cards:[[41,1]],profile:0},
  {name:'heavy-volley-control',cards:[[1,1],[41,1]],profile:1},
  {name:'stacked-volley',cards:[[13,2],[20,1],[41,1]],profile:0},
];
const talent=id=>'orchestrator.wave.'+String(id).padStart(3,'0');
async function orchestratorBasics(url,output=process.env.SESSION_ORCHESTRATOR_OUTPUT||'tests/_browser/orchestrator/basics.json'){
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
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2210,2160]}});
      send(session,'pause',{value:true});
      for(const [card,level] of c.cards)send(session,'level',{player:hello.id,talent:talent(card),level,prepare:false});
      await read(s=>s.session===session&&s.paused&&s.players?.[0]&&c.cards.every(([k,l])=>s.players[0].levels[talent(k)]===l));
      send(session,'pause',{value:false});
      const own=s=>s.session===session&&!s.paused&&s.players?.length;
      const opts={seq:1,dx:0,dy:0,angle:0,cursor:142,fire:false,reload:false};
      if(c.profile){
        send(session,'input',{...opts,action:'profile'});
        await read(s=>own(s)&&s.players[0].kit.profile===c.profile);
      }
      const start=await read(s=>own(s)&&s.players[0].kit.stock>0);
      send(session,'input',{...opts,seq:2,fire:true});
      const appear=await read(s=>own(s)&&s.field.units?.some(u=>!u.turret));
      send(session,'input',{...opts,seq:3});
      let spentAll;
      if(['assault','reserve'].includes(c.name)){
        let seq=3;
        let frame=await read(s=>own(s)&&s.tick>=appear.tick+3);
        for(let attempt=2;attempt<=6;attempt++){
          send(session,'input',{...opts,cursor:142+attempt,seq:++seq,fire:true});
          frame=await read(s=>own(s)&&s.tick>=frame.tick+3);
          send(session,'input',{...opts,seq:++seq});
          frame=await read(s=>own(s)&&s.tick>=frame.tick+3);
        }
        spentAll=frame.field.units.length;
      }
      await read(s=>own(s)&&s.tick>=appear.tick+38);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const report=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=report.events.filter(e=>e.kind==='impact'&&e.attack==='agent');
      const first=impacts[0]?.tick;
      const row={...c,spentAll,stock:start.players[0].kit.stock,
        spent:start.players[0].kit.stock-appear.players[0].kit.stock,
        units:appear.field.units.map(u=>({profile:u.profile,hp:u.max_hp})),
        volley:impacts.filter(e=>e.tick===first).map(e=>e.hp)};
      console.log(JSON.stringify(row));rows.push(row);
    }
    const r=Object.fromEntries(rows.map(row=>[row.name,row]));
    for(const [name,profile,hp,damage] of [['assault',0,100,12],['heavy',1,300,45],['sniper',2,60,120],['saboteur',3,90,15]]){
      assert.deepEqual(r[name].units,[{profile,hp}]);
      assert.deepEqual(r[name].volley,[damage]);
    }
    assert.deepEqual([r.assault.stock,r.reserve.stock,r.assault.spentAll,r.reserve.spentAll],[3,5,3,5]);
    for(const [name,n] of [['double-create',2],['mass-create',3],['both-create',4]]){
      assert.equal(r[name].spent,1);
      assert.equal(r[name].units.length,n);
      assert.deepEqual(r[name].volley,Array(n).fill(12));
    }
    for(const [name,n] of [['barrel',2],['barrels-seven',8],['double-volley',2],['assault-volley',3],['stacked-volley',18]]){
      assert.equal(r[name].units.length,1);
      assert.deepEqual(r[name].volley,Array(n).fill(12));
    }
    assert.deepEqual(r['heavy-volley-control'].volley,[45]);
    console.log('PASS Orchestrator profiles, usable charges, real spawn counts and actual simultaneous hits');
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
  } finally {ws.close();}
}

module.exports={orchestratorBasics};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await orchestratorBasics(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
