// Observe actual shots from legendary Autocomplete orbital drones.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'ordinary',cards:[['autocomplete.wave.019',1]]},
  {name:'army-two',cards:[['autocomplete.boss.002',1]]},
  {name:'army-three',cards:[['autocomplete.boss.002',1],['autocomplete.wave.020',1]]},
  {name:'rockets',cards:[['autocomplete.boss.003',1]]},
  {name:'merged-two',cards:[['autocomplete.boss.011',1]]},
  {name:'merged-three',cards:[['autocomplete.boss.011',1],['autocomplete.wave.020',1]]},
  {name:'laser',cards:[['autocomplete.boss.012',1]]},
];
const exec=resolve(process.argv[2]);
const output=process.env.SESSION_LEGEND_DRONES_OUTPUT||"tests/_browser/autocomplete/legend-drones.json";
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
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:c.name==='laser'?6:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2020,2320]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      const t=c.name==='rockets'?228:72;
      const end=await read(s=>s.session===session&&s.tick>=t&&s.enemies);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const samples=all.filter(s=>s.session===session&&!s.paused&&s.field&&s.tick<=end.tick);
      const projectiles=new Map();
      for(const row of samples)for(const z of row.bullets)if(['drone','missile'].includes(z.kind)){
        projectiles.set(z.id,{kind:z.kind,id:z.id,launchTick:z.expires-(z.kind==='drone'?64:154)});
      }
      const row={...c,initialTick:ready.tick,stock:end.players[0].missiles,drones:end.field.drones.length,
        projectiles:[...projectiles.values()],impacts:trace.events.filter(r=>r.kind==='impact')
          .map(({tick,attack,executor,target,hp,raw})=>({tick,attack,executor,target,hp,raw}))};
      report.push(row);
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const hit=(name,attack)=>byName[name].impacts.filter(r=>r.attack===attack);
    const time=name=>byName[name].projectiles[0].launchTick-byName[name].initialTick;
    assert.equal(time('ordinary'),43);
    assert.equal(time('army-two'),41);
    assert.equal(time('army-three'),39);
    assert.equal(byName['army-two'].drones,2);
    assert.equal(byName['army-three'].drones,3);
    const approx=(rows,count,damage)=>{
      assert.equal(rows.length,count);
      assert.ok(rows.every(h=>Math.abs(h.hp-damage)<0.002));
    };
    approx(hit('ordinary','drone'),2,13);
    approx(hit('army-two','drone'),2,14.3);
    approx(hit('army-three','drone'),3,15.6);
    assert.deepEqual(byName.rockets.projectiles.filter(z=>z.kind==='missile').map(z=>z.launchTick),[96,96,192,192]);
    approx(hit('rockets','missile'),4,120);
    assert.equal(byName['merged-two'].drones,1);
    assert.equal(byName['merged-three'].drones,1);
    approx(hit('merged-two','drone'),1,78);
    approx(hit('merged-three','drone'),1,117);
    const laser=hit('laser','impact');
    assert.ok(new Set(laser.map(r=>r.target)).size>=3);
    assert.ok(laser.every(r=>Math.abs(r.hp-13)<0.002));
    assert.deepEqual(hit('ordinary','impact'),[]);
    assert.ok(report.every(r=>r.stock===3));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS four legendary drone cards on their actual shots and impacts');
    
  } finally {ws?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
