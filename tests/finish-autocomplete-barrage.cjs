// Isolated Autocomplete secondary barrage (W031–035), real network input.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_BARRAGE_OUTPUT||'tests/_browser/autocomplete/barrage.json';
const cases=[['normal',0,0],['count-one',31,1],['count-three',31,3],['repeat-one',32,1],
  ['repeat-three',32,3],['large',33,1],['restore-control',0,0],['restore',34,1],['charges-control',0,0],['charges',35,1]];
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
    for(const [i,[name,card,level]] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:0,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211}});
      send(session,'pause',{value:true});
      const key='autocomplete.wave.'+String(card).padStart(3,'0');
      if(card)send(session,'level',{player:hello.id,talent:key,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===level);
      const opts={dx:0,dy:0,angle:0,reload:false};
      let seq=0,stockBefore=3;
      const isRestore=name.startsWith('restore'),isCount=name.startsWith('charges');
      send(session,'pause',{value:false});
      if(isRestore){
        send(session,'input',{...opts,seq:++seq,fire:true});
        await read(s=>s.session===session&&s.players?.[0].missiles===2);
        send(session,'input',{...opts,seq:++seq,fire:false});
        stockBefore=2;
      }
      send(session,'input',{...opts,seq:++seq,fire:false,secondary:true});
      const first=await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='barrage'));
      const started=first.bullets.find(b=>b.kind==='barrage').expires-154;
      const beforeUse=first.players[0].secondary_until;
      if(isCount){
        // Keep the first use unambiguous. The next requests are separated by a few sim ticks.
        for(let delay of [6,12]){
          await read(s=>s.session===session&&s.tick>=started+delay);
          send(session,'input',{...opts,seq:++seq,fire:false,secondary:true});
        }
      }
      const end=await read(s=>s.session===session&&s.tick>=started+48&&s.bullets);
      const unique=new Map();
      for(const row of all.filter(s=>s.session===session&&s.bullets&&s.tick<=end.tick)){
        for(const b of row.bullets.filter(b=>b.kind==='barrage'))unique.set(b.id,b);
      }
      const launchSummary={};
      const radii=[];
      for(const b of unique.values()){
        const t=b.expires-154-started;
        launchSummary[t]=(launchSummary[t]||0)+1;
        if(!radii.includes(b.r))radii.push(b.r);
      }
      const row={name,card,level,started,shotCounts:launchSummary,radii,stockBefore,stockAfter:end.players[0].missiles,
        firstDeadline:beforeUse,finalDeadline:end.players[0].secondary_until};
      report.push(row);
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const counts=name=>Object.values(byName[name].shotCounts);
    assert.deepEqual(counts('normal'),[10]);
    assert.deepEqual(counts('count-one'),[13]);
    assert.deepEqual(counts('count-three'),[19]);
    assert.deepEqual(byName['repeat-one'].shotCounts,{0:10,12:10});
    assert.deepEqual(byName['repeat-three'].shotCounts,{0:10,12:10,24:10,36:10});
    assert.equal(byName.normal.radii[0],7);
    assert.equal(byName.large.radii.length,1);
    assert.ok(Math.abs(byName.large.radii[0]-9.1)<0.001);
    assert.equal(byName['restore-control'].stockBefore,2);
    assert.equal(byName['restore-control'].stockAfter,2);
    assert.equal(byName.restore.stockBefore,2);
    assert.equal(byName.restore.stockAfter,3);
    assert.deepEqual(counts('charges-control'),[10]);
    assert.deepEqual(counts('charges'),[10,10]);
    assert.equal(byName.charges.firstDeadline,byName.charges.started+1);
    assert.equal(byName.charges.finalDeadline,byName.charges.started+768);
    assert.ok(report.filter(r=>!r.name.startsWith('restore')).every(r=>r.stockAfter===3));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete barrage counts, periods, size and stock');

  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
