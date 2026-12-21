// Two live players check the actual recipient effects of Context support.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,join,dirname}=require('node:path');
const fs=require('node:fs');
const vm=require('node:vm');
const assert=require('node:assert/strict');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const wsConnect=async url=>{
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  const write=o=>ws.send(Buffer.from(JSON.stringify(o)));
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);};
  await once(ws,'open');write({v:8});
  const read=async match=>{
    const end=Date.now()+6500;
    while(Date.now()<end){
      const index=queue.findIndex(match);
      if(index!==-1) return queue.splice(0,index+1).pop();
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-5).map(s=>[s.op,s.code,s.tick,s.session,s.players?.map(p=>p.hp),s.phase,s.enemies?.length])));
  };
  return {ws,send:(session,op,extra={})=>write({session,command:{op,...extra}}),read,hello:await read(s=>s.id)};
};
const cases=[
  {name:'combat-no',card:0,kind:'combat'},{name:'combat',card:47,kind:'combat'},
  {name:'move-no',card:0,kind:'move'},{name:'move',card:48,kind:'move'},
  {name:'armor-no',card:0,kind:'armor'},{name:'armor',card:49,kind:'armor'},
  {name:'regen-no',card:0,kind:'regen'},{name:'regen',card:50,kind:'regen'},
  {name:'rate-no',card:0,kind:'rate'},{name:'rate',card:51,kind:'rate'},
  {name:'haste-no',card:0,kind:'haste'},{name:'haste',card:52,kind:'haste'},
  {name:'shield-no',card:0,kind:'shield'},{name:'shield',card:53,kind:'shield'},
];
async function supportAuras(url,output=process.env.SESSION_SUPPORT_OUTPUT||'tests/_browser/context/support.json'){
  const report=[];
  let a,b;
  try {
    a=await wsConnect(url);b=await wsConnect(url);
    a.send(1,'configure',{map:'campus',mode:'sandbox'});
    await b.read(s=>s.mode==='sandbox');
    a.send(1,'select',{class:'context'});b.send(1,'select',{class:'spammer'});
    a.send(1,'ready',{value:true});b.send(1,'ready',{value:true});
    await a.read(s=>s.players?.length===2&&s.players.every(p=>p.ready));
    a.send(1,'start');
    const base=await a.read(s=>s.phase==='practice');
    const self=s=>s.players?.find(p=>p.id===a.hello.id);
    const peer=s=>s.players?.find(p=>p.id===b.hello.id);
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      const combat=c.kind==='combat';
      const armor=c.kind==='armor'||c.kind==='regen';
      a.send(session-1,'scenario',{case:{map:'campus',count:(combat||armor)?1:0,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:combat,seed:211,hp:5000,armor:0,point:combat?[1900,2287]:[1967,2350]}});
      const key='context.wave.'+String(c.card).padStart(3,'0');
      if(c.card)a.send(session,'level',{player:a.hello.id,talent:key,level:1,prepare:false});
      const ready=await a.read(s=>s.session===session&&self(s)&&peer(s)&&Number(self(s).levels[key]??0)===Number(!!c.card));
      const opts={seq:1,dx:0,dy:0,fire:false,reload:false,angle:Math.PI};
      const row={...c};
      if(combat){
        b.send(session,'input',{...opts,fire:true});
        await a.read(s=>s.session===session&&s.bullets?.some(z=>z.owner===b.hello.id));
        b.send(session,'input',{...opts,seq:2});
        await a.read(s=>s.session===session&&s.tick>=ready.tick+44);
        a.send(session,'report');
        const t=await a.read(s=>s.session===session&&s.op==='lab_report');
        row.bullet=t.events.find(e=>e.kind==='impact'&&e.owner===b.hello.id&&e.attack==='bullet')?.hp;
        row.aura=t.events.find(e=>e.kind==='impact'&&e.owner===a.hello.id&&e.attack==='aura')?.hp;
      }
      if(c.kind==='move'){
        b.send(session,'input',{...opts,dx:1});
        const start=await a.read(s=>s.session===session&&peer(s)?.x>peer(ready).x);
        const end=await a.read(s=>s.session===session&&s.tick>=start.tick+12&&peer(s));
        b.send(session,'input',{...opts,seq:2});
        row.speed=(peer(end).x-peer(start).x)/(end.tick-start.tick);
      }
      if(c.kind==='armor'){
        await a.read(s=>s.session===session&&peer(s)?.hp<100);
        a.send(session,'report');
        const t=await a.read(s=>s.session===session&&s.op==='lab_report');
        row.hostile=t.events.find(e=>e.kind==='player_hit'&&e.target===b.hello.id)?.amount;
      }
      if(c.kind==='regen'){
        const before=await a.read(s=>s.session===session&&s.tick>=62&&peer(s));
        assert.ok(peer(before).hp<100);
        const after=await a.read(s=>s.session===session&&s.tick>=64&&peer(s));
        row.healed=peer(after).hp-peer(before).hp;
      }
      if(c.kind==='rate'){
        const shot={...opts,fire:true};
        let seq=1;
        b.send(session,'input',{...shot,seq});
        for(let i=1;i<=16;i++){
          await a.read(s=>s.session===session&&s.tick>=ready.tick+i*4&&peer(s));
          b.send(session,'input',{...shot,seq:++seq});
        }
        b.send(session,'input',{...opts,seq:++seq});
        const end=await a.read(s=>s.session===session&&s.tick>=ready.tick+66&&peer(s));
        row.shots=40-peer(end).ammo;
      }
      if(c.kind==='haste'){
        b.send(session,'input',{...opts,shift:true});
        const active=await a.read(s=>s.session===session&&peer(s)?.shift_until>s.tick&&peer(s)?.gauges.shift[1]>0);
        const [from,to]=peer(active).gauges.shift;
        row.delay=to-from;
      }
      if(c.kind==='shield'){
        const state=await a.read(s=>s.session===session&&s.tick>=192&&peer(s)&&self(s));
        row.allyShield=peer(state).protection.shield;
        row.ownShield=self(state).protection.shield;
      }
      report.push(row);console.log(JSON.stringify(row));
    }
    const r=Object.fromEntries(report.map(row=>[row.name,row]));
    const near=(got,want,tolerance=.003)=>assert.ok(Math.abs(got-want)<=tolerance,JSON.stringify({got,want}));
    assert.equal(r['combat-no'].bullet,10);
    assert.equal(r.combat.bullet,11);
    near(r['combat-no'].aura,16);
    near(r.combat.aura,17.6);
    near(r.move.speed/r['move-no'].speed,1.076923);
    near(r['armor-no'].hostile,8/1.1);
    near(r.armor.hostile,8/1.15);
    near(r.regen.healed-r['regen-no'].healed,1);
    assert.ok(r.rate.shots>r['rate-no'].shots);
    assert.equal(r['haste-no'].delay,256);
    assert.equal(r.haste.delay,223);
    assert.equal(r['shield-no'].allyShield,0);
    assert.equal(r['shield-no'].ownShield,0);
    assert.equal(r.shield.allyShield,20);
    assert.equal(r.shield.ownShield,20);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Context support changes actual damage, movement, armor, healing, attack rate, ability timing, and shields');
  } finally {a?.ws.close();b?.ws.close();}
}
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await supportAuras(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
