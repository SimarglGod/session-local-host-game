// Live shared enemy profiles: pursuit, sidestep, fire cadence and removal.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function commonEnemyProfiles(url,output=process.env.SESSION_COMMON_ENEMIES_OUTPUT||'tests/_browser/roster/common.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[],all=[];
  const packet=o=>ws.send(Buffer.from(JSON.stringify(o)));
  const send=(session,op,extra={})=>packet({session,command:{op,...extra}});
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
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
    send(1,'select',{class:'spammer'});send(1,'ready',{value:true});
    await read(s=>s.players?.[0]?.ready);
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const cases=[
      {enemy:'reptiloid',horizon:232},
      {enemy:'bug',horizon:232},
      {enemy:'dbrow',horizon:232},
      {enemy:'ufo',horizon:460,ranged:true},
      {enemy:'textbook',horizon:360,ranged:true},
      {enemy:'process',horizon:386,ranged:true,barrier:true},
    ];
    const rows=[];
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,seed:211,point:[2265,2160]}});
      const own=s=>s.session===session&&s.players?.length===1&&s.enemies;
      const start=await read(s=>own(s)&&s.enemies.length===1);
      const target=start.enemies[0].id;
      if(c.barrier)send(session,'sandbox',{action:'barrier'});
      const observation=await read(s=>own(s)&&s.tick>=c.horizon&&s.enemies.length===1);
      const frames=all.filter(s=>own(s)&&s.tick<=observation.tick&&s.enemies.length===1);
      const active=observation.players[0];
      assert.ok(active.hp>0,JSON.stringify({enemy:c.enemy,hp:active.hp}));
      let state=observation,dead=null;
      for(let j=1;j<=16;j++){
        const player=state.players[0], e=state.enemies[0];
        if(!e){dead=state;break;}
        send(session,'input',{seq:j,dx:0,dy:0,angle:Math.atan2(e.y-player.y,e.x-player.x),fire:true,reload:false});
        state=await read(s=>own(s)&&(s.tick>=state.tick+7||s.enemies.length===0));
        if(!state.enemies.length){dead=state;break;}
      }
      assert.ok(dead,JSON.stringify({enemy:c.enemy,hp:state.enemies[0]?.hp}));
      send(session,'input',{seq:17,dx:0,dy:0,angle:0,fire:false,reload:false});
      await read(s=>own(s)&&s.tick>=dead.tick+24);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const report=await read(s=>s.session===session&&s.op==='lab_report');
      const shots=new Map();
      for(const s of frames){
        for(const z of s.bullets??[]){
          if(z.kind==='hostile'&&z.owner===target)shots.set(z.id,{born:z.expires-384,speed:Math.hypot(z.vx,z.vy)});
        }
      }
      const timeline={};
      for(const shot of shots.values()){
        timeline[shot.born]=(timeline[shot.born]??0)+1;
      }
      const y=frames.map(s=>s.enemies[0].y),gap=frames.map(s=>Math.hypot(s.enemies[0].x-s.players[0].x,s.enemies[0].y-s.players[0].y));
      const row={...c,target,hp:start.enemies[0].max_hp,range:[Math.min(...gap),Math.max(...gap)],
        sideExcursion:Math.max(...y)-Math.min(...y),devHp:[start.objectives[0].hp,dead.objectives[0].hp],
        shots:timeline,speeds:[...new Set([...shots.values()].map(q=>Math.round(q.speed)))],
        hits:report.events.filter(e=>e.kind==='player_hit'&&e.tick<=observation.tick).map(e=>[e.tick,e.amount]),
        defeated:report.events.filter(e=>e.kind==='enemy_defeated'&&e.target===target).map(e=>e.tick),
        devHits:report.events.filter(e=>e.kind==='objective_hit').map(e=>[e.tick,e.amount]),
        lastEnemyCount:state.enemies.length};
      assert.equal(row.defeated.length,1);
      assert.equal(row.lastEnemyCount,0);
      if(!c.ranged)assert.equal(row.devHp[0],row.devHp[1]);
      if(row.devHp[1]<row.devHp[0])assert.ok(row.devHits.length>0);
      console.log(JSON.stringify(row));rows.push(row);
    }
    const r=Object.fromEntries(rows.map(row=>[row.enemy,row]));
    const near=(got,want,tol=.005)=>assert.ok(Math.abs(got-want)<=tol,JSON.stringify({got,want}));
    for(const [name,damage] of [['reptiloid',8],['bug',8],['dbrow',9]]){
      const enemy=r[name];
      assert.ok(enemy.range[0]<29&&enemy.range[1]>=244);
      assert.deepEqual(enemy.shots,{});
      assert.ok(enemy.hits.length>=2);
      near(enemy.hits[0][1],damage/1.1);
      assert.equal(enemy.hits[1][0]-enemy.hits[0][0],52);
    }
    assert.equal(r.reptiloid.sideExcursion,0);
    assert.ok(r.bug.sideExcursion>35&&r.dbrow.sideExcursion>35);
    assert.deepEqual(r.ufo.shots,{71:3,225:3,379:3});
    assert.deepEqual(r.textbook.shots,{56:1,178:1,300:1});
    assert.deepEqual(r.ufo.speeds,[250]);
    assert.deepEqual(r.textbook.speeds,[270]);
    assert.ok(r.ufo.sideExcursion>200&&r.textbook.sideExcursion>160);
    assert.ok(r.ufo.range[0]>230&&r.textbook.range[0]>230);
    near(r.ufo.devHits[0]?.[1],5.4);
    assert.deepEqual(Object.keys(r.process.shots).map(Number),[17,53,89,125,269,305,341,377]);
    assert.deepEqual(r.process.speeds,[260]);
    assert.ok(r.process.range[0]<32&&r.process.hits.length>=10);
    console.log('PASS six live enemy profiles, actual fire/contact timing and removal on defeat');
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
  } finally {ws.close();}
}

module.exports={commonEnemyProfiles};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await commonEnemyProfiles(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
