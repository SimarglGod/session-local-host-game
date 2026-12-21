// Natural Skip casts, live Autocomplete through WebSocket (W036–040).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_SKIP_OUTPUT||'tests/_browser/autocomplete/skip.json';
const cases=[['normal',[]],['reserve',[[36,2]]],['resource-control',[]],['resource',[[37,2]]],
  ['shield',[[38,2]]],['rocket',[[39,1]]],['arc-control',[[53,1]]],['arc',[[53,1],[40,1]]]];
(async()=>{
  const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let ws;
  try {
    const [data]=await once(server.stdout,'data');
    ws=new WebSocket(new URL('/ws',String(data).trim().split(' ').pop()).href.replace('http:','ws:'));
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
    for(const [i,[name,cards]] of cases.entries()){
      const session=base.session+i+1;
      const isArc=name.startsWith('arc'),isResource=name.startsWith('resource');
      send(session-1,'scenario',{case:{map:'campus',count:isArc?1:0,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2160,2160]}});
      send(session,'pause',{value:true});
      const key=id=>'autocomplete.wave.'+String(id).padStart(3,'0');
      for(const [id,level] of cards)send(session,'level',{player:hello.id,talent:key(id),level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&cards.every(([id,level])=>s.players[0].levels[key(id)]===level));
      const opts={dx:0,dy:0,fire:false,reload:false,angle:0};
      let seq=0,stockBefore=3;
      send(session,'pause',{value:false});
      if(isResource){
        send(session,'input',{...opts,seq:++seq,fire:true});
        const first=await read(s=>s.session===session&&s.players?.[0].missiles===2);
        for(let delay of [8,16,24,32,38]){
          await read(s=>s.session===session&&s.players&&s.tick>=first.tick+delay);
          send(session,'input',{...opts,seq:++seq,fire:true});
        }
        await read(s=>s.session===session&&s.players?.[0].missiles===1);
        send(session,'input',{...opts,seq:++seq,fire:false});
        stockBefore=1;
      }
      const pos=()=>all.findLast(s=>s.session===session&&s.players&&s.players[0]);
      const moves=[];
      let before=pos();
      for(const angle of (['normal','reserve'].includes(name)?[0,Math.PI,0,Math.PI]:[0])){
        send(session,'input',{...opts,seq:++seq,shift:true,angle});
        const after=await read(s=>s.session===session&&s.tick>=before.tick+4&&s.players);
        moves.push({from:[before.players[0].x,before.players[0].y],to:[after.players[0].x,after.players[0].y],
          at:after.tick,shiftUntil:after.players[0].shift_until});
        before=after;
      }
      const end=await read(s=>s.session===session&&s.tick>=before.tick+4&&s.bullets);
      const arc=all.find(s=>s.session===session&&s.field?.lines.some(l=>l.kind==='arc'))?.field.lines.find(l=>l.kind==='arc')??null;
      const row={name,cards,initialTick:ready.tick,stockBefore,stockAfter:end.players[0].missiles,moves,
        playerShield:end.players[0].protection.shield,enemyHP:end.enemies[0]?.hp??null,
        missiles:end.bullets.filter(b=>b.kind==='missile').length,arc};
      report.push(row);
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const moved=name=>byName[name].moves.filter(m=>Math.hypot(m.to[0]-m.from[0],m.to[1]-m.from[1])>279).length;
    assert.equal(moved('normal'),1);
    assert.equal(moved('reserve'),3);
    assert.equal(byName['resource-control'].stockBefore,1);
    assert.equal(byName['resource-control'].stockAfter,1);
    assert.equal(byName.resource.stockBefore,1);
    assert.equal(byName.resource.stockAfter,3);
    assert.equal(byName.normal.playerShield,0);
    assert.equal(byName.shield.playerShield,40);
    assert.equal(byName.normal.missiles,0);
    assert.equal(byName.rocket.missiles,1);
    assert.equal(byName.rocket.stockAfter,3);
    assert.equal(byName['arc-control'].enemyHP,1000);
    assert.equal(byName['arc-control'].arc,null);
    assert.equal(byName.arc.enemyHP,958);
    assert.deepEqual(byName.arc.arc.start,[2020,2160]);
    assert.deepEqual(byName.arc.arc.end,[2300,2160]);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete Skip: reserve, charge, barrier, free rocket and real electric-path damage');


  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
