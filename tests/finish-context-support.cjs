// Two live players check the actual recipient effects of Context support.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const fs=require('node:fs');
const assert=require('node:assert/strict');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const wsConnect=async url=>{
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[],frames=[];
  const write=o=>ws.send(Buffer.from(JSON.stringify(o)));
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);frames.push(s);};
  await once(ws,'open');write({v:8});
  const read=async match=>{
    const end=Date.now()+12000;
    while(Date.now()<end){
      const index=queue.findIndex(match);
      if(index!==-1) return queue.splice(0,index+1).pop();
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-5).map(s=>[s.op,s.code,s.tick,s.session,s.players?.map(p=>p.hp),s.phase,s.enemies?.length])));
  };
  return {ws,frames,send:(session,op,extra={})=>write({session,command:{op,...extra}}),read,hello:await read(s=>s.id)};
};
const cases=[
  {name:'combat-no',card:0,kind:'combat'},{name:'combat',card:47,kind:'combat'},
  {name:'amplified',card:56,kind:'combat'},
  {name:'support-tradeoff',card:90,kind:'combat'},
  {name:'legend-support',card:10,boss:true,kind:'combat'},
  {name:'ally-echo-no',card:0,kind:'echo'},{name:'ally-echo',card:6,boss:true,kind:'echo'},
  {name:'rescue-no',card:0,kind:'rescue'},{name:'rescue',card:13,boss:true,kind:'rescue'},
  {name:'rescue-outside',card:13,boss:true,kind:'rescue',outside:true},
  {name:'linger-no',card:47,kind:'linger'},{name:'linger',card:57,kind:'linger'},
  {name:'move-no',card:0,kind:'move'},{name:'move',card:48,kind:'move'},
  {name:'armor-no',card:0,kind:'armor'},{name:'armor',card:49,kind:'armor'},
  {name:'regen-no',card:0,kind:'regen'},{name:'regen',card:50,kind:'regen'},
  {name:'rate-no',card:0,kind:'rate'},{name:'rate',card:51,kind:'rate'},
  {name:'haste-no',card:0,kind:'haste'},{name:'haste',card:52,kind:'haste'},
  {name:'resist-no',card:0,kind:'resist'},{name:'resist',card:54,kind:'resist'},
  {name:'resist-mid',card:54,level:2,kind:'resist'},{name:'resist-max',card:54,level:4,kind:'resist'},
  {name:'projectile-no',card:0,kind:'projectile'},{name:'projectile',card:55,kind:'projectile'},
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
    const selected=process.env.SESSION_SUPPORT_ONLY==='defense'?cases.filter(c=>['resist','projectile'].includes(c.kind))
      :process.env.SESSION_SUPPORT_ONLY==='tradeoff'?cases.filter(c=>['combat','support-tradeoff'].includes(c.name))
      :process.env.SESSION_SUPPORT_ONLY==='rate'?cases.filter(c=>c.kind==='rate')
      :process.env.SESSION_SUPPORT_ONLY==='legend'?cases.filter(c=>c.kind!=='rescue'&&(c.boss||['combat-no','combat','ally-echo-no'].includes(c.name)))
      :process.env.SESSION_SUPPORT_ONLY==='rescue'?cases.filter(c=>c.kind==='rescue'):cases;
    for(const [i,c] of selected.entries()){
      const session=base.session+i+1;
      const combat=c.kind==='combat';
      const linger=c.kind==='linger';
      const echo=c.kind==='echo';
      const rescue=c.kind==='rescue';
      const armor=c.kind==='armor'||c.kind==='regen';
      const resist=c.kind==='resist', projectile=c.kind==='projectile';
      a.send(session-1,'scenario',{case:{map:'campus',count:(combat||armor||linger||resist||projectile||echo||rescue)?1:0,wave:rescue?3600:1,difficulty:rescue?3:1,enemy:resist?'syserror':projectile?'ufo':'reptiloid',
        trace:true,stationary:combat||linger||echo,seed:211,hp:5000,armor:0,point:rescue?[1967,2410]:combat?[1900,2287]:echo?[1967,2400]:linger?[1730,2287]:resist||projectile?[1617,2287]:[1967,2350]}});
      const key='context.'+(c.boss?'boss.':'wave.')+String(c.card).padStart(3,'0');
      if([56,57,90].includes(c.card))a.send(session,'level',{player:a.hello.id,talent:'context.wave.047',level:1,prepare:false});
      const level=c.level??Number(!!c.card);
      if(level)a.send(session,'level',{player:a.hello.id,talent:key,level,prepare:false});
      const ready=await a.read(s=>s.session===session&&self(s)&&peer(s)&&Number(self(s).levels[key]??0)===level);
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
      if(rescue){
        if(c.outside){
          for(let offset=2,seq=1;offset<=38;offset+=4,seq++){
            a.send(session,'input',{...opts,seq,dy:-1});
            await a.read(s=>s.session===session&&s.tick>=ready.tick+offset&&peer(s)&&self(s));
          }
          a.send(session,'input',{...opts,seq:20});
        }
        const sample=await a.read(s=>s.session===session&&peer(s)&&(peer(s).hp<=0||peer(s).protection.immune_until>s.tick));
        const first=peer(sample);
        row.first={tick:sample.tick,hp:first.hp,immune:first.protection.immune_until,
          range:Math.hypot(first.x-self(sample).x,first.y-self(sample).y)};
        if(first.hp>0){
          const guarded=await a.read(s=>s.session===session&&s.tick>=first.protection.immune_until-6&&peer(s));
          row.beforeExpiry=peer(guarded).hp;
          const down=await a.read(s=>s.session===session&&peer(s)?.hp<=0);
          row.down=down.tick;
        }
      }
      if(echo){
        await a.read(s=>s.session===session&&s.tick>=108);
        a.send(session,'report');
        const t=await a.read(s=>s.session===session&&s.op==='lab_report');
        row.echo=t.events.filter(e=>e.kind==='impact'&&e.owner===a.hello.id).map(e=>[e.tick,e.attack,e.hp]);
      }
      if(linger){
        let seq=1;
        b.send(session,'input',{...opts,dx:-1,seq});
        let outside;
        for(let i=1;i<=12;i++){
          outside=await a.read(s=>s.session===session&&s.tick>=ready.tick+i*4&&peer(s));
          if(peer(outside).x<=1865)break;
          b.send(session,'input',{...opts,dx:-1,seq:++seq});
        }
        assert.ok(peer(outside).x<=1865&&Math.hypot(peer(outside).x-self(outside).x,peer(outside).y-self(outside).y)>180);
        b.send(session,'input',{...opts,fire:true,seq:++seq});
        await a.read(s=>s.session===session&&s.bullets?.some(z=>z.owner===b.hello.id));
        b.send(session,'input',{...opts,seq:++seq});
        await a.read(s=>s.session===session&&s.tick>=outside.tick+8*64+3&&peer(s));
        b.send(session,'input',{...opts,fire:true,seq:++seq});
        await a.read(s=>s.session===session&&s.bullets?.some(z=>z.owner===b.hello.id));
        b.send(session,'input',{...opts,seq:++seq});
        await a.read(s=>s.session===session&&s.tick>=outside.tick+8*64+48);
        a.send(session,'report');
        const t=await a.read(s=>s.session===session&&s.op==='lab_report');
        row.outside=outside.tick;
        row.early=t.events.find(e=>e.kind==='impact'&&e.owner===b.hello.id&&e.attack==='bullet'&&e.tick<outside.tick+8*64)?.hp;
        row.late=t.events.find(e=>e.kind==='impact'&&e.owner===b.hello.id&&e.attack==='bullet'&&e.tick>=outside.tick+8*64)?.hp;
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
        for(let i=1;i<=27;i++){
          await a.read(s=>s.session===session&&s.tick>=ready.tick+i*4&&peer(s));
          b.send(session,'input',{...shot,seq:++seq});
        }
        b.send(session,'input',{...opts,seq:++seq});
        const end=await a.read(s=>s.session===session&&s.tick>=ready.tick+110&&peer(s));
        row.shots=40-peer(end).ammo;
        const expiry=new Map();
        for(const frame of a.frames){
          if(frame.session!==session||frame.tick>end.tick)continue;
          for(const z of frame.bullets??[]){
            if(z.owner===b.hello.id&&z.kind==='bullet')expiry.set(z.id,z.expires);
          }
        }
        const ticks=[...new Set(expiry.values())].sort((a,b)=>a-b);
        assert.ok(ticks.length>=12,JSON.stringify({name:c.name,ticks}));
        // Same projectile lifetime for every shot: expiration gaps equal creation
        // gaps even if the host misses a snapshot or input lands a tick later.
        row.gaps=ticks.slice(1,12).map((tick,i)=>tick-ticks[i]);
        row.interval=(ticks[11]-ticks[0])/11;
      }
      if(c.kind==='haste'){
        b.send(session,'input',{...opts,shift:true});
        const active=await a.read(s=>s.session===session&&peer(s)?.shift_until>s.tick&&peer(s)?.gauges.shift[1]>0);
        const [from,to]=peer(active).gauges.shift;
        row.delay=to-from;
      }
      if(resist){
        const hit=await a.read(s=>s.session===session&&peer(s)?.stats.suppressed_until>s.tick);
        row.from=hit.tick;
        row.until=peer(hit).stats.suppressed_until;
        const clean=await a.read(s=>s.session===session&&s.tick>=row.until&&peer(s)&&Number(peer(s).stats.suppressed_until??0)<=s.tick);
        row.clean=clean.tick;
      }
      if(projectile){
        await a.read(s=>s.session===session&&peer(s)?.hp<100);
        a.send(session,'report');
        const t=await a.read(s=>s.session===session&&s.op==='lab_report');
        row.received=t.events.find(e=>e.kind==='player_hit'&&e.target===b.hello.id)?.amount;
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
    if(r.rescue){
      assert.equal(r['rescue-no'].first.hp,0);
      near(r.rescue.first.hp,30);
      assert.ok(r.rescue.first.range<180&&r.rescue.first.immune-r.rescue.first.tick>=126);
      assert.ok(r.rescue.beforeExpiry>=30&&r.rescue.down>=r.rescue.first.immune);
      assert.ok(r['rescue-outside'].first.range>180);
      assert.equal(r['rescue-outside'].first.hp,0);
    }
    if(r['legend-support']){
      near(r['combat-no'].bullet,10);
      near(r.combat.bullet,11);
      near(r['legend-support'].bullet,12);
      near(r['legend-support'].aura,19.2);
      assert.deepEqual(r['ally-echo-no'].echo,[]);
      assert.deepEqual(r['ally-echo'].echo,[32,64,96].map(t=>[t,'impact',8]));
    }
    if(r['support-tradeoff']){
      near(r['support-tradeoff'].bullet,12);
      near(r['support-tradeoff'].aura,13.44);
      near(r.combat.bullet,11);
      near(r.combat.aura,17.6);
    }
    if(r.resist){
      const normalDuration=r['resist-no'].until-r['resist-no'].from;
      const reducedDuration=r.resist.until-r.resist.from;
      near(reducedDuration/normalDuration,.8,.02);
      near((r['resist-mid'].until-r['resist-mid'].from)/normalDuration,.6,.02);
      near((r['resist-max'].until-r['resist-max'].from)/normalDuration,.2,.02);
      near(r.projectile.received/r['projectile-no'].received,.75);
    }
    if(r.rate){
      near(r['rate-no'].interval,8,.01);
      near(r['rate-no'].interval/r.rate.interval,1.12,.025);
    }
    if(selected===cases){
      assert.equal(r['combat-no'].bullet,10);
      assert.equal(r.combat.bullet,11);
      near(r['combat-no'].aura,16);
      near(r.combat.aura,17.6);
      near(r.amplified.bullet,11.4);
      near(r.amplified.aura,18.24);
      assert.deepEqual([r['linger-no'].early,r['linger-no'].late],[10,10]);
      assert.deepEqual([r.linger.early,r.linger.late],[11,10]);
      near(r.move.speed/r['move-no'].speed,1.076923);
      // The live beta scenario has two players: hostile output +2%.
      near(r['armor-no'].hostile,8*1.02/1.1);
      near(r.armor.hostile,8*1.02/1.15);
      near(r.regen.healed-r['regen-no'].healed,1);
      assert.equal(r['haste-no'].delay,256);
      assert.equal(r.haste.delay,223);
      assert.equal(r['shield-no'].allyShield,0);
      assert.equal(r['shield-no'].ownShield,0);
      assert.equal(r.shield.allyShield,20);
      assert.equal(r.shield.ownShield,20);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Context support changes actual damage, movement, armor, healing, attack rate, ability timing, and shields');
  } finally {a?.ws.close();b?.ws.close();}
}
async function soloAura(url,output=process.env.SESSION_SOLO_SUPPORT_OUTPUT||'tests/_browser/context/support-solo.json'){
  const c=await wsConnect(url);
  try{
    c.send(1,'configure',{map:'campus',mode:'sandbox'});
    await c.read(s=>s.mode==='sandbox');
    c.send(1,'select',{class:'context'});
    c.send(1,'ready',{value:true});
    await c.read(s=>s.players?.length===1&&s.players[0].ready);
    c.send(1,'start');
    const base=await c.read(s=>s.phase==='practice');
    const rows=[];
    for(const bonus of [false,true]){
      const session=base.session+1+Number(bonus);
      c.send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2085,2160]}});
      c.send(session,'pause',{value:true});
      c.send(session,'level',{player:c.hello.id,talent:'context.wave.047',level:1,prepare:false});
      if(bonus)c.send(session,'level',{player:c.hello.id,talent:'context.wave.057',level:1,prepare:false});
      await c.read(s=>s.session===session&&s.paused&&s.players?.[0]?.levels['context.wave.047']===1
        &&Boolean(s.players[0].levels['context.wave.057'])===bonus);
      c.send(session,'pause',{value:false});
      await c.read(s=>s.session===session&&s.tick>=46);
      c.send(session,'report');
      const report=await c.read(s=>s.session===session&&s.op==='lab_report');
      const hit=report.events.find(e=>e.kind==='impact'&&e.owner===c.hello.id&&e.attack==='aura');
      rows.push({soloBonus:bonus,damage:hit?.hp});
    }
    assert.ok(Math.abs(rows[0].damage-17.6)<.003&&Math.abs(rows[1].damage-17.84)<.003,JSON.stringify(rows));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
    console.log('PASS Context solo support damage '+JSON.stringify(rows));
  } finally {c.ws.close();}
}
module.exports={supportAuras,soloAura};
if(require.main===module){
  async function live(tests){
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await tests(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  }
  (async()=>{
    if(process.env.SESSION_SUPPORT_ONLY!=='solo')await live(supportAuras);
    if(!['pair','defense','tradeoff','rate','legend','rescue'].includes(process.env.SESSION_SUPPORT_ONLY))await live(soloAura);
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
