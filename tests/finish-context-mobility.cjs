// Live Context overload and Shift: check actual hit, movement and charge use.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const groups=[
  ['orbit',68],['overload-reserve',69],['overload-ring',70],['overload-guard',71],
  ['duration',72],['speed',73],['shift-shield',74],['heal',75],['cleanse',76],
  ['echo',77],['shift-reserve',78],['shift-guard',79],
];
const talent=id=>'context.wave.'+String(id).padStart(3,'0');
async function contextMobility(url,output=process.env.SESSION_MOBILITY_OUTPUT||'tests/_browser/context/mobility.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[],frames=[];
  const packet=o=>ws.send(Buffer.from(JSON.stringify(o)));
  const send=(session,op,extra={})=>packet({session,command:{op,...extra}});
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);frames.push(s);};
  const read=async match=>{
    const timeout=Date.now()+9500;
    while(Date.now()<timeout){
      const err=queue.find(s=>s.code);
      if(err)throw new Error(JSON.stringify(err));
      const i=queue.findIndex(match);
      if(i>=0)return queue.splice(0,i+1).at(-1);
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-4).map(s=>[s.op,s.tick,s.session,s.players?.[0]?.stats?.rooted_until,s.players?.[0]?.boost_until])));
  };
  const rows=[];
  try {
    await once(ws,'open');packet({v:8});
    const hello=await read(s=>s.id);
    send(1,'configure',{map:'campus',mode:'sandbox'});
    await read(s=>s.mode==='sandbox');
    send(1,'select',{class:'context'});send(1,'ready',{value:true});
    await read(s=>s.players?.[0]?.ready);send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const selected=process.env.SESSION_MOBILITY_CARDS?.split(',').map(Number);
    let n=0;
    for(const [name,id] of groups.filter(([,id])=>!selected||selected.includes(id))){
      for(const enabled of [false,true]){
        const session=base.session+(++n);
        const secondary=id<=71;
        const clean=id===76;
        const fixed=[68,70,77].includes(id);
        const noEnemy=[69,72,73,78].includes(id);
        send(session-1,'scenario',{case:{map:'campus',count:noEnemy?0:1,wave:1,difficulty:1,enemy:clean?'dblock':'reptiloid',
          trace:true,stationary:fixed,seed:211,hp:5000,armor:0,attack:clean?0:undefined,
          point:[id===68?1599:clean?2370:2080,2160]}});
        send(session,'pause',{value:true});
        const grant=id===68?[4]:[];
        if(enabled)grant.push(id);
        for(const card of grant)send(session,'level',{player:hello.id,talent:talent(card),level:1,prepare:false});
        await read(s=>s.session===session&&s.paused&&s.players?.[0]&&grant.every(i=>s.players[0].levels[talent(i)]===1));
        send(session,'pause',{value:false});
        const own=s=>s.session===session&&!s.paused&&s.players?.length;
        const live=await read(s=>own(s)&&(id===75?s.players[0].hp<127:clean?s.players[0].stats.rooted_until>s.tick:true));
        let seq=0;
        const control=extra=>send(session,'input',{seq:++seq,dx:0,dy:0,angle:0,fire:false,reload:false,...extra});
        const moving=[73,76,77].includes(id);
        control({shift:!secondary,secondary,dx:moving?-1:0});
        const endOfEffect=s=>secondary?s.players[0].gauges.aux:s.players[0].boost_until;
        const effect=await read(s=>own(s)&&endOfEffect(s)>s.tick);
        const from=endOfEffect(effect)-(secondary?166:id===72&&enabled?160:128);
        const row={name,card:id,enabled,from,castSeen:effect.tick,until:endOfEffect(effect),hpBefore:live.players[0].hp,hpAfter:effect.players[0].hp,
          roots:[live.players[0].stats.rooted_until??0,effect.players[0].stats.rooted_until??0],
          shield:effect.players[0].protection.shield,orbs:effect.field.shapes?.filter(o=>o.orb).length};
        if([69,78].includes(id)){
          // Wait for consumption of the first command before sending a new edge.
          await read(s=>own(s)&&s.tick>=from+10);
          control({shift:!secondary,secondary});
          const second=await read(s=>own(s)&&s.tick>=from+19);
          row.second=endOfEffect(second)!==row.until;
          control({shift:!secondary,secondary});
          const third=await read(s=>own(s)&&s.tick>=from+28);
          row.third=endOfEffect(third)!==endOfEffect(second);
        }
        if(moving){
          let start,last;
          for(let offset=4;offset<=48;offset+=4){
            last=await read(s=>own(s)&&s.tick>=from+offset);
            if(!start)start=last;
            control({dx:-1});
          }
          row.dx=start.players[0].x-last.players[0].x;
          row.speed=row.dx/(last.tick-start.tick);
          control({});
        }
        const horizon=[71,77,79].includes(id)?202:id===70?166:id===72?162:[69,78].includes(id)?30:54;
        const final=await read(s=>own(s)&&s.tick>=from+horizon);
        row.tailShield=final.players[0].protection.shield;
        row.tailHp=final.players[0].hp;
        const seen=new Set();
        for(const frame of frames.filter(s=>own(s)&&s.tick<=final.tick)){
          for(const ring of frame.field.rings??[])seen.add(ring.start);
        }
        row.ringStarts=[...seen].sort((a,b)=>a-b);
        send(session,'pause',{value:true});
        await read(s=>s.session===session&&s.paused);
        send(session,'report');
        const t=await read(s=>s.session===session&&s.op==='lab_report');
        row.received=t.events.filter(e=>e.kind==='player_hit').map(e=>[e.tick,e.amount]);
        row.impacts=t.events.filter(e=>e.kind==='impact').map(e=>[e.tick,e.attack,e.hp]);
        console.log(JSON.stringify(row));rows.push(row);
      }
    }
    const near=(got,want,tol=.005)=>assert.ok(Math.abs(got-want)<=tol,JSON.stringify({got,want}));
    const impacts=(row,attack)=>row.impacts.filter(e=>e[1]===attack);
    for(const [name,id] of groups.filter(([,id])=>!selected||selected.includes(id))){
      const [a,b]=rows.filter(r=>r.card===id);
      if(id===68){
        assert.deepEqual([a.orbs,b.orbs],[1,2]);
        assert.equal(impacts(a,'orb').length,0);
        assert.equal(impacts(b,'orb')[0]?.[2],20);
      }
      if([69,78].includes(id)){
        assert.deepEqual([a.second,a.third,b.second,b.third],[false,false,true,false]);
      }
      if(id===70){
        assert.deepEqual(a.ringStarts,[]);
        assert.deepEqual(b.ringStarts,[64,128]);
        assert.deepEqual(impacts(b,'impact').map(e=>e[2]),[25,25]);
      }
      if([71,79].includes(id)){
        near(b.received[0][1]/a.received[0][1],.5);
        near(b.received.at(-1)[1],a.received.at(-1)[1]);
        assert.ok(b.received.at(-1)[0]-b.from>=(id===71?166:128));
      }
      if(id===72){
        near(a.until-a.castSeen,128,6);
        near(b.until-b.castSeen,160,6);
        assert.ok(b.until-b.castSeen-(a.until-a.castSeen)>=26);
      }
      if(id===73){
        near(a.speed,252/64*1.8);
        near(b.speed,252/64*2);
      }
      if(id===74){
        assert.deepEqual([a.shield,b.shield],[0,30]);
        near(b.tailShield,30-a.received[0][1]);
        near(b.tailHp,140);
        assert.ok(a.tailHp<b.tailHp);
      }
      if(id===75){
        near(a.hpAfter-a.hpBefore,0);
        near(b.hpAfter-b.hpBefore,14);
      }
      if(id===76){
        assert.ok(a.roots[1]>a.from&&b.roots[0]>b.from);
        assert.equal(b.roots[1],0);
        assert.equal(a.dx,0);
        assert.ok(b.dx>290);
      }
      if(id===77){
        assert.equal(impacts(a,'impact').length,0);
        assert.ok(impacts(b,'impact').some(e=>e[0]>=60&&e[2]===8));
        assert.ok(!impacts(b,'aura').some(e=>e[0]>=64));
      }
      console.log('PASS Context '+name);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
  } finally {ws.close();}
}
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await contextMobility(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
