// Paired live measurements of Context legendary effects.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'growth',card:1,x:2080,hp:15,horizon:304},
  {name:'spin',card:2,x:1900,prereq:['context.wave.015'],input:'primary',horizon:120},
  {name:'collapse',card:3,x:2290,input:'primary',horizon:130},
  {name:'resonance',card:4,x:2145,prereq:['context.wave.004'],horizon:255},
  {name:'afterimage',card:5,x:2222,hp:15,count:2,horizon:206},
  {name:'team-echo',card:6,x:1770,y:2200,prereq:['context.shop.001'],horizon:124},
  {name:'absorption',card:7,x:2265,enemy:'capacitor',dynamic:true,prereq:['context.shop.004','context.wave.081','context.wave.004','context.wave.005'],horizon:680},
  {name:'build-up',card:8,x:2290,prereq:['context.wave.069'],input:'overload-repeat',horizon:264},
  {name:'adaptive',card:9,x:2080,dynamic:true,horizon:204},
  {name:'excess',card:11,x:2080,dynamic:true,prereq:['context.wave.075'],input:'heal',horizon:92},
  {name:'synchronize',card:12,x:2080,count:0,input:'sync',horizon:60},
  {name:'synchronize-reverse',card:12,x:2080,count:0,input:'sync-reverse',horizon:60},
  {name:'victory',card:14,x:2222,hp:22,count:2,input:'victory',horizon:130},
  {name:'absolute',card:15,x:2100,prereq:['context.wave.070'],input:'overload',horizon:162},
  {name:'absolute-orb',card:15,x:1599,prereq:['context.wave.004','context.wave.068'],input:'overload',horizon:38},
  {name:'absolute-strip',card:15,x:2090,prereq:['context.wave.015'],input:'overload',horizon:38},
  {name:'absolute-arc',card:15,x:2105,y:2245,prereq:['context.wave.004','context.wave.030'],input:'overload',horizon:48},
  {name:'absolute-echo',card:15,x:2080,prereq:['context.wave.063'],input:'overload-primary',horizon:205},
];
const talent=id=>'context.boss.'+String(id).padStart(3,'0');
async function contextLegends(url,output=process.env.SESSION_CONTEXT_LEGENDS_OUTPUT||'tests/_browser/context/legends.json',only){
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
    send(1,'select',{class:'context'});send(1,'ready',{value:true});
    await read(s=>s.players?.[0]?.ready);
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const rows=[];
    let i=0;
    const target=only??process.env.SESSION_CONTEXT_LEGENDS?.split(',').map(Number);
    for(const c of cases.filter(c=>!target||target.includes(c.card))){
      for(const enabled of [false,true]){
        const session=base.session+(++i);
        send(session-1,'scenario',{case:{map:'campus',count:c.count??1,wave:1,difficulty:1,enemy:c.enemy??'reptiloid',
          trace:true,stationary:!c.dynamic,seed:211,hp:c.hp??5000,armor:0,point:[c.x,c.y??2160]}});
        send(session,'pause',{value:true});
        const levels=[...(c.prereq??[]),...(enabled?[talent(c.card)]:[])];
        for(const id of levels)send(session,'level',{player:hello.id,talent:id,level:1,prepare:false});
        await read(s=>s.session===session&&s.paused&&s.players?.[0]&&levels.every(id=>s.players[0].levels[id]===1));
        send(session,'pause',{value:false});
        const own=s=>s.session===session&&!s.paused&&s.players?.length;
        let seq=0;
        const control=extra=>send(session,'input',{seq:++seq,dx:0,dy:0,angle:0,fire:false,reload:false,...extra});
        const row={...c,enabled};
        if(c.input==='primary'){
          control({fire:true});
          await read(s=>own(s)&&s.players[0].gauges.primary[1]>0);
          control({});
        }
        if(c.input==='overload'||c.input==='overload-repeat'||c.input==='overload-primary'){
          control({secondary:true,fire:c.input==='overload-primary'});
          await read(s=>own(s)&&s.players[0].gauges.aux>0);
          if(c.input==='overload-primary')control({});
          if(c.input==='overload-repeat'){
            await read(s=>own(s)&&s.tick>=210);
            control({secondary:true});
            const again=await read(s=>own(s)&&s.tick>=220);
            row.recast=again.players[0].gauges.aux>again.tick;
          }
        }
        if(c.input==='heal'){
          const injured=await read(s=>own(s)&&s.players[0].hp<140);
          row.injured=injured.players[0].hp;
          control({shift:true});
          const healed=await read(s=>own(s)&&s.players[0].boost_until>s.tick);
          row.immediateShield=healed.players[0].protection.shield;
          row.immediateHp=healed.players[0].hp;
        }
        if(c.input==='sync'){
          control({secondary:true});
          const a=await read(s=>own(s)&&s.players[0].gauges.alt[1]>0);
          row.firstAlt=a.players[0].gauges.alt[1];
          await read(s=>own(s)&&s.tick>=10);
          control({shift:true});
          const b=await read(s=>own(s)&&s.players[0].gauges.shift[1]>0);
          row.afterShift=b.players[0].gauges.alt[1];
          row.shift=b.players[0].gauges.shift[1];
        }
        if(c.input==='sync-reverse'){
          control({shift:true});
          const a=await read(s=>own(s)&&s.players[0].gauges.shift[1]>0);
          row.firstShift=a.players[0].gauges.shift[1];
          await read(s=>own(s)&&s.tick>=10);
          control({secondary:true});
          const b=await read(s=>own(s)&&s.players[0].gauges.alt[1]>0);
          row.afterAlt=b.players[0].gauges.shift[1];
        }
        if(c.input==='victory'){
          await read(s=>own(s)&&s.enemies?.length===1);
          await read(s=>own(s)&&s.tick>=42);
          control({secondary:true});
        }
        const state=await read(s=>own(s)&&s.tick>=c.horizon);
        send(session,'pause',{value:true});
        await read(s=>s.session===session&&s.paused);
        send(session,'report');
        const report=await read(s=>s.session===session&&s.op==='lab_report');
        const observed=all.filter(s=>own(s)&&s.tick<=state.tick);
        const projectiles=new Set(observed.flatMap(s=>(s.bullets??[]).filter(z=>z.kind==='hostile').map(z=>z.id)));
        if(c.card===7)row.hostileObserved=projectiles.size;
        row.maxRadius=Math.max(...observed.map(s=>s.players[0].aura));
        row.lastRadius=state.players[0].aura;
        row.peakShield=Math.max(...observed.map(s=>s.players[0].protection.shield));
        row.playerHp=state.players[0].hp;
        row.hits=report.events.filter(e=>e.kind==='impact').map(e=>[e.tick,e.attack,e.hp,e.modified,e.target]);
        row.incoming=report.events.filter(e=>e.kind==='player_hit').map(e=>[e.tick,e.amount]);
        row.deaths=report.events.filter(e=>e.kind==='enemy_defeated').map(e=>[e.tick,e.target]);
        row.ringStarts=[...new Set(observed.flatMap(s=>(s.field.rings??[]).map(r=>r.start)))].sort((a,b)=>a-b);
        row.peakEchoes=Math.max(...observed.map(s=>s.field.echoes?.length??0));
        console.log(JSON.stringify(row));rows.push(row);
      }
    }
    const r=Object.fromEntries(rows.map(row=>[row.name+Number(row.enabled),row]));
    const hits=(row,attack)=>row.hits.filter(e=>e[1]===attack);
    const near=(got,want,tol=.005)=>assert.ok(Math.abs(got-want)<=tol,JSON.stringify({got,want}));
    if(r.growth1){
      near(r.growth1.maxRadius**2/r.growth0.maxRadius**2,1.05);
      near(r.growth1.lastRadius,180);
      assert.equal(r.growth1.deaths[0][0],32);
    }
    if(r.spin1){
      assert.deepEqual(hits(r.spin0,'strip'),[]);
      assert.equal(hits(r.spin1,'strip')[0][2],105);
    }
    if(r.collapse1){
      assert.deepEqual(hits(r.collapse0,'impact'),[]);
      assert.equal(hits(r.collapse1,'impact')[0][2],48);
    }
    if(r.resonance1){
      assert.equal(hits(r.resonance0,'orb')[0][2],20);
      assert.equal(hits(r.resonance1,'orb')[0][2],40);
      assert.deepEqual(r.resonance1.ringStarts,[192]);
      assert.equal(hits(r.resonance1,'impact')[0][2],25);
    }
    if(r.afterimage1){
      assert.equal(r.afterimage0.deaths.length,1);
      assert.equal(r.afterimage1.deaths.length,2);
      assert.deepEqual(hits(r.afterimage1,'impact').map(e=>e[3]),[8,8]);
      assert.equal(r.afterimage1.peakEchoes,1);
    }
    if(r['team-echo1']){
      assert.deepEqual(r['team-echo0'].hits,[]);
      assert.deepEqual(r['team-echo1'].hits.map(e=>e[2]),[8,8,8]);
    }
    if(r.absorption1){
      assert.ok(r.absorption0.hostileObserved>=18&&r.absorption1.hostileObserved>=18);
      assert.ok(hits(r.absorption0,'aura').every(e=>Math.abs(e[2]-12.8)<.004));
      const augmented=hits(r.absorption1,'aura').map(e=>e[2]-12.8).filter(v=>v>1);
      assert.ok(augmented.length>0,JSON.stringify(r.absorption1));
      assert.ok(augmented.every(v=>Math.abs(v/1.6-Math.round(v/1.6))<.003));
      assert.ok(hits(r.absorption1,'aura').some(e=>e[0]>=608&&Math.abs(e[2]-12.8)<.004));
    }
    if(r['build-up1']){
      const hp=hits(r['build-up1'],'aura').map(e=>e[2]);
      hp.forEach((v,i)=>near(v,[16,17.6,17.6,19.2,19.2,16,16][i]));
      assert.equal(hp.length,7);
      assert.equal(r['build-up1'].recast,true);
    }
    if(r.adaptive1){
      assert.equal(r.adaptive1.incoming.length,4);
      r.adaptive1.incoming.forEach((e,i)=>near(e[1],8/(1.14+.05*i)));
    }
    if(r.excess1){
      near(r.excess1.immediateHp,140);
      near(r.excess1.immediateShield,14-(140-r.excess1.injured));
      assert.equal(r.excess0.immediateShield,0);
    }
    if(r.synchronize1){
      assert.equal(r.synchronize1.firstAlt-r.synchronize1.afterShift,192);
      assert.equal(r.synchronize0.firstAlt,r.synchronize0.afterShift);
      assert.equal(r['synchronize-reverse1'].firstShift-r['synchronize-reverse1'].afterAlt,192);
      assert.equal(r['synchronize-reverse0'].firstShift,r['synchronize-reverse0'].afterAlt);
    }
    if(r.victory1){
      near(hits(r.victory0,'aura')[2][2],16);
      near(hits(r.victory1,'aura')[2][2],20.8);
      assert.notEqual(hits(r.victory1,'aura')[0][4],hits(r.victory1,'aura')[2][4]);
    }
    if(r.absolute1){
      assert.equal(hits(r.absolute0,'aura')[0][2],16);
      assert.equal(hits(r.absolute1,'aura')[0][2],32);
      assert.deepEqual(hits(r.absolute0,'impact').map(e=>e[2]),[25,25]);
      assert.deepEqual(hits(r.absolute1,'impact').map(e=>e[2]),[50,50]);
      for(const [name,attack,hp] of [['orb','orb',20],['strip','strip',35],['arc','impact',20],['echo','impact',16]]){
        const a=hits(r['absolute-'+name+'0'],attack),b=hits(r['absolute-'+name+'1'],attack);
        assert.equal(a[0]?.[2],hp,JSON.stringify({name,a,b}));
        assert.equal(b[0]?.[2],2*hp,JSON.stringify({name,a,b}));
        if(name==='echo'){
          assert.equal(b.find(e=>e[0]===192)?.[2],16);
        }
      }
    }
    console.log('PASS Context legendary checks '+Object.keys(r).length);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
  } finally {ws.close();}
}

module.exports={contextLegends};
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await contextLegends(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
