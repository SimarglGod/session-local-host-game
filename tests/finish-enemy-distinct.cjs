// Live shared enemy profiles: pursuit, sidestep, fire cadence and removal.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function distinctEnemyProfiles(url,output=process.env.SESSION_DISTINCT_ENEMIES_OUTPUT||'tests/_browser/roster/distinct.json'){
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
      {enemy:'ginger',horizon:290,pos:[2335,2160],barrier:true},
      {enemy:'pointer',horizon:300,pos:[2355,2160],barrier:true},
      {enemy:'dbrat',horizon:310,pos:[2180,2326],barrier:true},
      {enemy:'tracemode',horizon:1240,pos:[2270,2160],barrier:true,ranged:true,children:true},
    ];
    const rows=[];
    const killParent=process.env.SESSION_TRACE_KILL==='1';
    const selected=process.env.SESSION_TRACE_ONLY==='1'?cases.filter(c=>c.children):cases.filter(c=>!c.children);
    for(const [i,c] of selected.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,seed:211,point:c.pos,...(killParent&&c.children?{hp:90}:{})}});
      const own=s=>s.session===session&&s.players?.length===1&&s.enemies;
      const start=await read(s=>own(s)&&s.enemies.length===1);
      const target=start.enemies[0].id;
      if(c.barrier)send(session,'sandbox',{action:'barrier'});
      if(c.children){
        for(let t=64;t<c.horizon;t+=64){
          await read(s=>own(s)&&s.tick>=t&&s.enemies.some(e=>e.id===target));
          send(session,'sandbox',{action:'heal'});
          send(session,'sandbox',{action:'barrier'});
        }
      }
      const observation=await read(s=>own(s)&&s.tick>=c.horizon&&s.enemies.some(e=>e.id===target));
      const frames=all.filter(s=>own(s)&&s.tick<=observation.tick&&s.enemies.some(e=>e.id===target));
      const active=observation.players[0];
      if(!c.children)assert.ok(active.hp>0,JSON.stringify({enemy:c.enemy,hp:active.hp}));
      let state=observation,dead=null,afterParent=[];
      if(killParent&&c.children){
        for(let j=1;j<=90;j++){
          const player=state.players[0], e=state.enemies.find(e=>e.id===target);
          if(!e){dead=state;break;}
          if(j%6===1){
            send(session,'sandbox',{action:'heal'});
            send(session,'sandbox',{action:'barrier'});
          }
          const a=Math.atan2(e.y-player.y,e.x-player.x);
          send(session,'input',{seq:j,dx:Math.cos(a+Math.PI/2),dy:Math.sin(a+Math.PI/2),
            angle:a,fire:true,reload:false});
          state=await read(s=>own(s)&&(s.tick>=state.tick+7||!s.enemies.some(e=>e.id===target)));
        }
        assert.ok(dead,JSON.stringify({enemy:c.enemy,tick:state.tick,hp:state.enemies.find(e=>e.id===target)?.hp}));
        send(session,'input',{seq:1000,dx:0,dy:0,angle:0,fire:false,reload:false});
        for(let t=dead.tick+32;t<=dead.tick+288;t+=32){
          const s=await read(s=>own(s)&&s.tick>=t);
          afterParent.push([s.tick,s.enemies.filter(e=>e.art==='trace_inst').map(e=>[e.id,e.x,e.y,e.hp])]);
          send(session,'sandbox',{action:'heal'});
          send(session,'sandbox',{action:'barrier'});
        }
      }
      for(let j=1;!c.children&&j<=18;j++){
        const player=state.players[0], e=state.enemies[0];
        if(!e){dead=state;break;}
        send(session,'input',{seq:j,dx:0,dy:0,angle:Math.atan2(e.y-player.y,e.x-player.x),fire:true,reload:false});
        state=await read(s=>own(s)&&(s.tick>=state.tick+7||s.enemies.length===0));
        if(!state.enemies.length){dead=state;break;}
      }
      if(!c.children)assert.ok(dead,JSON.stringify({enemy:c.enemy,hp:state.enemies[0]?.hp}));
      dead??=observation;
      if(!afterParent.length)send(session,'input',{seq:19,dx:0,dy:0,angle:0,fire:false,reload:false});
      if(!afterParent.length)await read(s=>own(s)&&s.tick>=dead.tick+24);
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
      const track=frames.map(s=>{const e=s.enemies.find(e=>e.id===target);return [s.tick,e.x,e.y];});
      const maxStep=Math.max(...track.slice(1).map((p,i)=>p[0]>track[i][0]
        ?Math.hypot(p[1]-track[i][1],p[2]-track[i][2])/(p[0]-track[i][0]):0));
      const timings=[...new Set(frames.flatMap(s=>(s.field.lines??[]).filter(l=>l.kind==='roll').map(l=>l.until)))];
      const children=[...new Set(frames.flatMap(s=>s.enemies.filter(e=>e.art==='trace_inst').map(e=>e.id)))];
      const y=frames.map(s=>s.enemies[0].y),gap=frames.map(s=>Math.hypot(s.enemies[0].x-s.players[0].x,s.enemies[0].y-s.players[0].y));
      const row={...c,target,hp:start.enemies[0].max_hp,range:[Math.min(...gap),Math.max(...gap)],
        maxStep,timings,children,sideExcursion:Math.max(...y)-Math.min(...y),devHp:[start.objectives[0].hp,dead.objectives[0].hp],
        shots:timeline,speeds:[...new Set([...shots.values()].map(q=>Math.round(q.speed)))],
        hits:report.events.filter(e=>e.kind==='player_hit'&&e.tick<=observation.tick).map(e=>[e.tick,e.amount]),
        defeated:report.events.filter(e=>e.kind==='enemy_defeated'&&e.target===target).map(e=>e.tick),
        devHits:report.events.filter(e=>e.kind==='objective_hit').map(e=>[e.tick,e.amount]),
        lastEnemyCount:state.enemies.length,...(killParent?{
          parentDeathObserved:dead.tick,remaining:afterParent,
          postDeathHits:report.events.filter(e=>e.kind==='player_hit'&&e.tick>dead.tick).map(e=>[e.tick,e.actor,e.amount]),
        }:{})};
      if(!c.children)assert.equal(row.defeated.length,1);
      if(!c.children)assert.equal(row.lastEnemyCount,0);
      if(row.devHp[1]<row.devHp[0])assert.ok(row.devHits.length>0);
      console.log(JSON.stringify(row));rows.push(row);
    }
    if(selected[0].children){
      assert.ok(rows[0].children.length>=2&&rows[0].children.length<=3);
      if(killParent){
        const trace=rows[0];
        assert.equal(trace.defeated.length,1);
        assert.equal(trace.lastEnemyCount,3);
        assert.equal(trace.remaining.length,9);
        for(const [,children] of trace.remaining){
          assert.deepEqual(children.map(([id])=>id).sort(),[...trace.children].sort());
        }
        assert.ok(trace.postDeathHits.length>=5);
        assert.ok(trace.postDeathHits.every(([, ,hp])=>Math.abs(hp-9.090909)<.003));
        assert.deepEqual(trace.speeds,[]);
      }
    }else{
      const [ginger,pointer,rat]=rows;
      assert.ok(Math.abs(ginger.maxStep-8.125)<.01&&ginger.hits.length>=3&&!ginger.timings.length);
      assert.ok(Math.abs(pointer.maxStep-4.5135)<.01&&pointer.timings.length>=2&&pointer.hits.length>=1);
      assert.ok(rat.maxStep>5.3&&rat.devHits.length>=2&&!rat.hits.length);
      assert.ok(rat.devHits.every(e=>Math.abs(e[1]-3.6)<.003));
    }
    console.log('PASS distinct live enemy movement and attack profiles');
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
  } finally {ws.close();}
}

module.exports={distinctEnemyProfiles};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await distinctEnemyProfiles(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
