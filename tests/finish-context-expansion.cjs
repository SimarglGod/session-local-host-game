// Live measurements of Context's primary expansion and secondary overload.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'primary',x:2080,card:0,recast:true},
  {name:'shell',x:2080,card:58,level:2},
  {name:'haste',x:2080,card:59,recast:true},
  {name:'double',x:2080,card:62},
  {name:'ring',x:2080,card:61},
  {name:'echo-control',x:2080,card:0,fixed:true,moving:true},
  {name:'echo',x:2080,card:63,fixed:true,moving:true},
  {name:'aperture',x:2290,card:0,fixed:true},
  {name:'compression',x:2290,card:60,fixed:true},
  {name:'floor-control',x:2188,card:82,fixed:true},
  {name:'floor',x:2188,card:64,fixed:true},
  {name:'secondary',x:2080,card:0,secondary:true,fixed:true},
  {name:'area-control',x:2595,card:0,secondary:true,fixed:true},
  {name:'area',x:2595,card:65,secondary:true,fixed:true},
  {name:'power',x:2080,card:66,secondary:true,fixed:true},
  {name:'shield-control',x:2080,card:0,secondary:true},
  {name:'shield',x:2080,card:67,secondary:true},
];
const talent=id=>'context.wave.'+String(id).padStart(3,'0');
async function contextExpansion(url,output=process.env.SESSION_EXPANSION_OUTPUT||'tests/_browser/context/expansion.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[],all=[];
  const packet=o=>ws.send(Buffer.from(JSON.stringify(o)));
  const send=(session,op,extra={})=>packet({session,command:{op,...extra}});
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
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
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:!!c.fixed,seed:211,hp:5000,armor:0,point:[c.x,2160]}});
      send(session,'pause',{value:true});
      const levels=c.card?[c.card]:[];
      if(c.card===64)levels.push(82);
      for(const id of levels)send(session,'level',{player:hello.id,talent:talent(id),level:c.level??1,prepare:false});
      await read(s=>s.session===session&&s.paused&&s.players?.[0]&&levels.every(id=>s.players[0].levels[talent(id)]===(c.level??1)));
      const opts={seq:1,dx:0,dy:0,angle:0,fire:!c.secondary,reload:false,secondary:!!c.secondary};
      const gauge=c.secondary?'alt':'primary';
      send(session,'pause',{value:false});send(session,'input',opts);
      const cast=await read(s=>s.session===session&&s.players?.[0]?.gauges[gauge][1]>0);
      send(session,'input',{...opts,seq:2,fire:false,secondary:false});
      const [from,to]=cast.players[0].gauges[gauge];
      if(c.moving){
        let seq=3;
        for(let i=1;i<=12;i++){
          const frame=await read(s=>s.session===session&&s.tick>=from+i*4&&s.players?.length);
          if(frame.players[0].x<=1850)break;
          send(session,'input',{...opts,seq:seq++,dx:-1,fire:false});
        }
        send(session,'input',{...opts,seq,fire:false});
      }
      let recast=null;
      if(c.recast){
        await read(s=>s.session===session&&s.tick>=from+175&&s.players?.length);
        send(session,'input',{...opts,seq:3});
        const state=await read(s=>s.session===session&&s.tick>=from+184&&s.players?.length);
        send(session,'input',{...opts,seq:4,fire:false});
        recast=state.players[0].gauges.primary[1]!==to;
      }
      const horizon=c.moving||c.name==='shell'?224:c.recast?190:172;
      await read(s=>s.session===session&&s.tick>=from+horizon);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const report=await read(s=>s.session===session&&s.op==='lab_report');
      const frames=all.filter(s=>s.session===session&&s.tick>=from&&s.tick<=from+horizon&&!s.paused&&s.players?.length);
      const frame=offset=>frames.find(s=>s.tick>=from+offset)?.players?.[0];
      const radius=(a,b)=>Math.max(...frames.filter(s=>s.tick>=from+a&&s.tick<from+b).map(s=>s.players[0].aura));
      const damage=report.events.filter(e=>e.kind==='impact').map(e=>[e.tick,e.attack,e.hp]);
      const incoming=report.events.filter(e=>e.kind==='player_hit').map(e=>[e.tick,e.amount]);
      const row={...c,from,ticks:to-from,recast,peaks:[radius(1,70),radius(80,145)],tail:frame(160)?.aura,
        armor:[frame(10)?.stats.sheet?.armor,frame(133)?.stats.sheet?.armor],
        shield:frame(4)?.protection.shield,shieldLate:frame(50)?.protection.shield,hpLate:frame(50)?.hp,xLate:frame(100)?.x,damage,incoming};
      rows.push(row);console.log(JSON.stringify(row));
    }
    const r=Object.fromEntries(rows.map(row=>[row.name,row]));
    const hits=(row,attack)=>row.damage.filter(e=>e[1]===attack);
    const near=(got,want,tol=.005)=>assert.ok(Math.abs(got-want)<=tol,JSON.stringify({got,want}));
    assert.equal(r.shell.armor[0]-r.primary.armor[0],30);
    near(r.shell.incoming[0][1],8/1.44);
    near(r.shell.incoming.at(-1)[1],8/1.14);
    assert.ok(r.shell.incoming.at(-1)[0]-r.shell.from>=128);
    assert.equal(r.primary.ticks,205);
    assert.equal(r.haste.ticks,164);
    assert.equal(r.primary.recast,false);
    assert.equal(r.haste.recast,true);
    assert.equal(hits(r.aperture,'impact').length,0);
    assert.deepEqual(hits(r.compression,'impact').map(x=>x[2]),[16]);
    assert.equal(hits(r.primary,'impact').length,0);
    assert.deepEqual(hits(r.ring,'impact').map(x=>x[2]),[25]);
    assert.ok(r.double.peaks.every(q=>q>350)&&r.primary.peaks[0]>350&&r.primary.peaks[1]===180);
    assert.ok(r.echo.xLate<1880&&r['echo-control'].xLate<1880);
    assert.deepEqual(hits(r['echo-control'],'impact'),[]);
    assert.deepEqual(hits(r.echo,'impact').map(x=>[x[0],x[2]]),[32,64,96,128,160,192].map(t=>[t,16]));
    assert.ok(!hits(r.echo,'aura').some(e=>e[0]>=100));
    assert.ok(r['floor-control'].tail<146&&r.floor.tail===180);
    assert.ok(!hits(r['floor-control'],'aura').some(e=>e[0]>=96));
    assert.ok(hits(r.floor,'aura').some(e=>e[0]>=96&&e[2]===32));
    near(r.area.peaks[0]**2/r['area-control'].peaks[0]**2,11.4/9);
    assert.deepEqual(hits(r['area-control'],'aura'),[]);
    assert.ok(hits(r.area,'aura').some(e=>e[2]===16));
    near(hits(r.power,'aura')[0][2],20.8);
    near(hits(r.secondary,'aura')[0][2],16);
    assert.equal(r.shield.shield,30);
    assert.equal(r['shield-control'].shield,0);
    near(r.shield.shieldLate,30-r['shield-control'].incoming[0][1]);
    near(r.shield.hpLate,140);
    assert.ok(r['shield-control'].hpLate<r.shield.hpLate);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
    console.log('PASS Context expansion, ring, afterimage, floor and overload actual combat effects');
  } finally {ws.close();}
}
if(require.main===module){
  (async()=>{
    assert.ok(process.argv[2],'provide a session-server binary');
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await contextExpansion(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
