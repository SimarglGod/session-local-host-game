// Paired live measurements of Context's late tradeoffs.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'idle',x:2080,card:0},
  {name:'pulse-control',x:2100,card:32},
  {name:'pulse-ring',x:2100,card:39,requires:32},
  {name:'shift-control',x:2080,card:0,shift:true},
  {name:'active',x:2080,card:80,shift:true},
  {name:'broad',x:2080,card:81},
  {name:'dense',x:2080,card:82},
  {name:'frequent',x:2080,card:83},
  {name:'orb-control',x:1900,card:4},
  {name:'orb-battery',x:1900,card:84,requires:4},
  {name:'strip-control',x:2090,card:15},
  {name:'strip-battery',x:2090,card:85,requires:15},
  {name:'narrow',x:2090,card:86,requires:15},
  {name:'network',x:2090,card:87,requires:15},
  {name:'focused',x:2080,card:88},
  {name:'spatial',x:2080,card:89},
  {name:'overload',x:2080,card:0,secondary:true},
  {name:'critical',x:2080,card:91,secondary:true},
];
const talent=id=>'context.wave.'+String(id).padStart(3,'0');
async function contextTradeoffs(url,output=process.env.SESSION_CONTEXT_TRADEOFF_OUTPUT||'tests/_browser/context/tradeoffs.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  const packet=o=>ws.send(Buffer.from(JSON.stringify(o)));
  const send=(session,op,extra={})=>packet({session,command:{op,...extra}});
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);};
  const read=async match=>{
    const timeout=Date.now()+10000;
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
    const selected=process.env.SESSION_CONTEXT_PULSE_ONLY==='1'?cases.filter(c=>c.name.startsWith('pulse-')):cases;
    for(const [i,c] of selected.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[c.x,2160]}});
      send(session,'pause',{value:true});
      const levels=[c.requires,c.card].filter(Boolean);
      for(const id of levels)send(session,'level',{player:hello.id,talent:talent(id),level:1,prepare:false});
      await read(s=>s.session===session&&s.paused&&s.players?.[0]&&levels.every(id=>s.players[0].levels[talent(id)]===1));
      send(session,'pause',{value:false});
      if(c.secondary||c.shift)send(session,'input',{seq:1,dx:0,dy:0,angle:0,fire:false,reload:false,shift:!!c.shift,secondary:!!c.secondary});
      const gauge=c.shift?'shift':c.secondary?'alt':null;
      const own=s=>s.session===session&&!s.paused&&s.players?.length;
      const cast=await read(s=>own(s)&&(gauge?s.players[0].gauges[gauge][1]>0:s.tick>=4));
      const [from,to]=gauge?cast.players[0].gauges[gauge]:[0,0];
      const scene=await read(s=>own(s)&&s.tick>=24);
      await read(s=>own(s)&&s.tick>=(c.name.startsWith('pulse-')?244:194));
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const report=await read(s=>s.session===session&&s.op==='lab_report');
      const shapes=scene.field.shapes??[];
      const row={...c,r:scene.players[0].aura,cooldown:to-from,
        orbs:shapes.filter(o=>o.orb).length,strips:shapes.filter(o=>!o.orb).length,stripWidth:shapes.find(o=>!o.orb)?.r,
        hits:report.events.filter(e=>e.kind==='impact').map(e=>[e.tick,e.attack,e.hp])};
      console.log(JSON.stringify(row));rows.push(row);
    }
    const r=Object.fromEntries(rows.map(row=>[row.name,row]));
    const hits=(row,attack)=>row.hits.filter(e=>e[1]===attack);
    const damage=(row,attack)=>hits(row,attack).map(e=>e[2]);
    const near=(got,want,tol=.005)=>assert.ok(Math.abs(got-want)<=tol,JSON.stringify({got,want}));
    if(r['pulse-ring']){
      const baseline=hits(r['pulse-control'],'impact'), expanded=hits(r['pulse-ring'],'impact');
      assert.deepEqual(baseline,[[192,'impact',25]]);
      assert.equal(expanded.length,2);
      assert.deepEqual(expanded[0],baseline[0]);
      assert.ok(expanded[1][0]>192&&expanded[1][2]===25);
      console.log('PASS Context pulse casts a real extra ring on hit');
    }
    if(r.idle){
      const ratio=(row,factor)=>near(row.r**2/r.idle.r**2,factor);
      assert.deepEqual(damage(r['shift-control'],'aura'),[16,16,16,16,16,16]);
      assert.deepEqual(damage(r.active,'aura'),[32,32,32,32,16,16]);
      ratio(r.broad,2);
      ratio(r.dense,.65);
      ratio(r['orb-battery'],.75);
      ratio(r.focused,.5);
      ratio(r.spatial,3);
      near(damage(r.broad,'aura')[0],12.8);
      near(damage(r.dense,'aura')[0],32);
      near(damage(r.focused,'aura')[0],40);
      near(damage(r.spatial,'aura')[0],9.6);
      assert.equal(hits(r.frequent,'aura').length,10);
      assert.equal(hits(r.idle,'aura').length,6);
      assert.ok(damage(r.frequent,'aura').every(n=>n===12));
      const pace=(row,n)=>{
        const h=hits(row,'aura');
        return (h[n-1][0]-h[0][0])/(n-1);
    };
    near(pace(r.idle,6)/pace(r.frequent,10),1.75,.03);
    assert.deepEqual([r['orb-control'].orbs,r['orb-battery'].orbs],[1,5]);
    assert.equal(hits(r['orb-control'],'orb').length,1);
    assert.equal(hits(r['orb-battery'],'orb').length,4);
    assert.deepEqual([r['strip-control'].strips,r['strip-battery'].strips,r.narrow.strips,r.network.strips],[1,4,1,7]);
    assert.deepEqual([r['strip-control'].stripWidth,r.narrow.stripWidth],[12,9]);
    assert.deepEqual(damage(r['strip-control'],'strip'),[35]);
    assert.deepEqual(damage(r.narrow,'strip'),[70]);
    assert.deepEqual(damage(r['strip-battery'],'strip'),[28,28,28,28]);
    assert.equal(hits(r.network,'strip').length,6);
    near(damage(r.network,'aura')[0],11.2);
    assert.equal(r.overload.cooldown,768);
    assert.equal(r.critical.cooldown,1152);
    assert.deepEqual(damage(r.critical,'aura'),[48,48,48,48,48,16]);
    console.log('PASS Context late tradeoffs, hit timing, geometry and overload recovery');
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
      await contextTradeoffs(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
