// Live Context aura impacts, positional effects and enemy cadence.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
   {name:'slow-control',card:0,level:0,enemy:'reptiloid',point:[2170,2160],horizon:23},
   {name:'slow',card:41,level:1,enemy:'reptiloid',point:[2170,2160],horizon:23},
   {name:'weaken-control',card:0,level:0,enemy:'reptiloid',point:[2080,2160],horizon:65},
   {name:'weaken',card:42,level:3,enemy:'reptiloid',point:[2080,2160],horizon:65},
   {name:'exposure-control',card:0,level:0,enemy:'reptiloid',point:[2085,2160],horizon:40},
   {name:'exposure',card:43,level:1,enemy:'reptiloid',point:[2085,2160],horizon:40},
   {name:'push-control',card:0,level:0,enemy:'reptiloid',point:[2085,2160],pulse:true,horizon:198},
   {name:'push',card:44,level:2,enemy:'reptiloid',point:[2085,2160],pulse:true,horizon:198},
   {name:'shield-control',card:0,level:0,enemy:'reptiloid',point:[2085,2160],shield:500,horizon:40},
   {name:'shield',card:46,level:1,enemy:'reptiloid',point:[2085,2160],shield:500,horizon:40},
   {name:'cadence-control',card:0,level:0,enemy:'ufo',point:[2270,2160],wide:true,horizon:530},
   {name:'cadence',card:45,level:1,enemy:'ufo',point:[2270,2160],wide:true,horizon:530},
   {name:'charged-control',card:0,level:0,enemy:'capacitor',point:[2265,2160],wide:true,horizon:1660},
   {name:'charged',card:45,level:1,enemy:'capacitor',point:[2265,2160],wide:true,horizon:1660},
];
async function contextAura(url,output=process.env.SESSION_AURA_OUTPUT||'tests/_browser/context/aura.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
    ws.binaryType='arraybuffer';
    const queue=[],all=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
    await once(ws,'open');ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+35000;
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
    send(1,'select',{class:'context'});send(1,'ready',{value:true});
    await read(s=>s.players?.find(p=>p.id===hello.id&&p.ready));
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const report=[];
    const selected=process.env.SESSION_CONTEXT_CHARGED_ONLY==='1'?cases.filter(c=>c.enemy==='capacitor'):cases;
    for(const [i,c] of selected.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,stationary:!!(c.pulse||c.shield||c.name.startsWith('exposure')),seed:211,hp:5000,armor:0,point:c.point,shield:c.shield}});
      send(session,'pause',{value:true});
      const key='context.wave.'+String(c.card).padStart(3,'0');
      if(c.wide)send(session,'level',{player:hello.id,talent:'context.shop.004',level:4,prepare:false});
      if(c.enemy==='capacitor')send(session,'level',{player:hello.id,talent:'context.wave.089',level:1,prepare:false});
      if(c.pulse)send(session,'level',{player:hello.id,talent:'context.wave.032',level:1,prepare:false});
      if(c.card)send(session,'level',{player:hello.id,talent:key,level:c.level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===c.level);
      send(session,'pause',{value:false});
      const end=await read(s=>s.session===session&&s.players&&s.tick>=ready.tick+c.horizon);
      send(session,'pause',{value:true}); await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const shots=new Map();
      const life=(c.enemy==='capacitor'?3:6)*64;
      for(const row of all.filter(s=>s.session===session&&s.bullets&&s.tick<=end.tick&&!s.paused)){
        for(const z of row.bullets.filter(b=>b.kind==='hostile') ){
          // Profile bullets have a fixed lifetime. Use the server deadline,
          // not the first received snapshot; Windows can skip busy frames.
          if(!shots.has(z.id))shots.set(z.id,{born:z.expires-life,seen:row.tick});
        }
      }
      const movement=all.filter(s=>s.session===session&&!s.paused&&s.tick>=ready.tick+4&&s.tick<=end.tick&&s.enemies);
      const startMove=movement[0],endMove=movement.at(-1);
      const speed=(endMove.enemies[0].x-startMove.enemies[0].x)/(endMove.tick-startMove.tick);
      report.push({name:c.name,card:c.card,level:c.level,speed,extent:Math.hypot(end.enemies[0].x-c.point[0],end.enemies[0].y-c.point[1]),
        firstHit:trace.events.find(e=>e.kind==='player_hit')??null,
        firstAura:trace.events.find(e=>e.kind==='impact'&&e.attack==='aura')??null,
        shotTicks:[...new Set([...shots.values()].map(q=>q.born))].sort((a,b)=>a-b),
        firstSeen:[...new Set([...shots.values()].map(q=>q.seen))],rounds:shots.size,
        warnings:trace.events.filter(e=>e.kind==='telegraph').map(e=>e.tick)});
      console.log(JSON.stringify(report.at(-1)));
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const rows=Object.fromEntries(report.map(r=>[r.name,r]));
    const near=(got,want,tolerance=.003)=>assert.ok(Math.abs(got-want)<=tolerance,
      `expected ${want}, observed ${got}`);
    const normal=rows['charged-control'], charged=rows.charged;
    const gaps=a=>a.slice(1,3).map((tick,i)=>tick-a[i]);
    assert.equal(normal.shotTicks[0],charged.shotTicks[0]);
    assert.deepEqual(gaps(normal.shotTicks),[487,487]);
    assert.deepEqual(gaps(charged.shotTicks),[696,696]);
    for(const row of [normal,charged]){
      assert.deepEqual(row.shotTicks.slice(0,3).map((t,i)=>t-row.warnings[i]),[55,55,55]);
      assert.equal(row.rounds,54);
    }
    if(selected===cases){
      near(rows.slow.speed/rows['slow-control'].speed,.9);
      near(rows.weaken.firstHit.amount/rows['weaken-control'].firstHit.amount,.76);
      near(rows.exposure.firstAura.hp/rows['exposure-control'].firstAura.hp,1.15);
      assert.equal(rows['push-control'].extent,0);
      assert.equal(rows.push.extent,60);
      near(rows['shield-control'].firstAura.shield,16);
      near(rows.shield.firstAura.shield,24);
      assert.equal(rows.shield.firstAura.hp,0);
      const natural=rows['cadence-control'].shotTicks;
      const suppressed=rows.cadence.shotTicks;
      assert.ok(natural.length>=3&&suppressed.length>=2);
      assert.equal(natural[0],suppressed[0]);
      assert.deepEqual(natural.slice(1).map((tick,i)=>tick-natural[i]),[154,154]);
      assert.deepEqual(suppressed.slice(1).map((tick,i)=>tick-suppressed[i]),[220,220]);
    }
    console.log('PASS Context aura changes normal and charged enemy cadence without changing armed warnings');
    
  } finally {ws.close();}
}
module.exports={contextAura};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await contextAura(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
