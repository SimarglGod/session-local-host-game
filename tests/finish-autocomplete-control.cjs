// Observe Autocomplete missile hits and retaliation in a live server room.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'split-control',id:11,level:0,stationary:true,point:[2145,2297],count:2},
  {name:'split',id:11,level:1,stationary:true,point:[2145,2297],count:2},
  {name:'slow-control',id:12,level:0,point:[2300,2160],count:1},
  {name:'slow-one',id:12,level:1,point:[2300,2160],count:1},
  {name:'slow-five',id:12,level:5,point:[2300,2160],count:1},
  {name:'shield-control',id:13,level:0,stationary:true,point:[2180,2160],count:1,shield:500},
  {name:'shield',id:13,level:1,stationary:true,point:[2180,2160],count:1,shield:500},
  {name:'retaliation-control',id:18,level:0,point:[2075,2140],count:1,enemy:'antilev'},
  {name:'retaliation-one',id:18,level:1,point:[2075,2140],count:1,enemy:'antilev'},
  {name:'retaliation-three',id:18,level:3,point:[2075,2140],count:1,enemy:'antilev'},
];
async function controlMissiles(url,output=process.env.SESSION_MISSILE_OUTPUT||'tests/_browser/autocomplete/control-missiles.json'){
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
      if(c.id!==18){
        const p=ready.players[0];
        const angle=Math.atan2(c.point[1]-p.y,c.point[0]-p.x);
        send(session,'input',{seq:1,dx:0,dy:0,angle,fire:true,reload:false});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{seq:2,dx:0,dy:0,angle,fire:false,reload:false});
      }
      const final=c.id===18?100:c.id===12?65:55;
      await read(s=>s.session===session&&s.tick>=initialTick+final&&s.enemies);
      const samples=all.filter(s=>s.enemies&&s.session===session&&!s.paused&&s.tick<=initialTick+final+2);
      const end=samples.at(-1);
      const e=end.enemies.map(x=>({hp:x.hp,shield:x.protection.shield}));
      const ids=new Map();
      for(const row of samples)for(const b of row.bullets.filter(b=>b.kind==='missile'))ids.set(b.id,b.expires-154);
      send(session,'pause',{value:true}); await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const hits=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact'&&r.attack==='missile');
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
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const targets=name=>byName[name].targets.map(t=>t.hp);
    assert.deepEqual(targets('split-control'),[880,1000]);
    assert.deepEqual(targets('split'),[880,880]);
    assert.equal(new Set(byName.split.hits.map(h=>h.target)).size,2);
    assert.equal(byName.split.stock,2);
    const speed=name=>byName[name].delta.perTick;
    assert.ok(speed('slow-control')>1);
    assert.ok(Math.abs(speed('slow-one')/speed('slow-control')-0.9)<0.005);
    assert.ok(Math.abs(speed('slow-five')/speed('slow-control')-0.5)<0.005);
    assert.ok(['slow-control','slow-one','slow-five'].every(name=>byName[name].hits[0].hp===120));
    assert.deepEqual(byName['shield-control'].targets,[{hp:1000,shield:380}]);
    assert.deepEqual(byName.shield.targets,[{hp:1000,shield:320}]);
    for(const name of ['retaliation-control','retaliation-one','retaliation-three']){
      const r=byName[name];
      assert.ok(r.firstPlayerDamage&&r.firstPlayerDamage.hp<90,name);
      assert.equal(r.stock,3,name);
      assert.equal(r.launches.length,2*r.level,`late damage must launch 2 missiles per level: ${name}`);
      assert.ok(r.launches.every(t=>Math.abs(t-r.firstPlayerDamage.at)<=2),name);
    }
    console.log('PASS Autocomplete: split, slow, shield, and retaliation after a real explosion');
  } finally {ws.close();}
}
module.exports={controlMissiles};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await controlMissiles(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
