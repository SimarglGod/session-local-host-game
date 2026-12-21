// Observe actual tradeoffs in charge timing and rocket damage (W070, W071, W073, W074).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'kill-control',card:0,mode:'kill'}, {name:'reaction',card:1,mode:'kill'},
  {name:'full-control',card:0,mode:'quiet'}, {name:'free-overflow',card:6,mode:'quiet'},
  {name:'near',card:7,mode:'flight',point:[2085,2160]},
  {name:'far',card:7,mode:'flight',point:[2635,2160]},
];
async function legendRockets(url,output=process.env.SESSION_LEGEND_ROCKET_OUTPUT||'tests/_browser/autocomplete/legend-rockets.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
    ws.binaryType='arraybuffer';
    const queue=[],all=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
    await once(ws,'open');ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+15000;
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
      const quiet=c.mode==='quiet',kill=c.mode==='kill';
      send(session-1,'scenario',{case:{map:'campus',count:quiet?0:kill?4:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:kill?10:1000,armor:0,point:c.point??[2160,2160]}});
      send(session,'pause',{value:true});
      const key='autocomplete.boss.'+String(c.card).padStart(3,'0');
      if(c.card)send(session,'level',{player:hello.id,talent:key,level:1,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===Number(!!c.card));
      send(session,'pause',{value:false});
      if(!quiet){
        const opts={dx:0,dy:0,angle:0,reload:false};
        send(session,'input',{...opts,fire:true,seq:1});
        await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{...opts,fire:false,seq:2});
      }
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+(quiet?780:kill?140:115)&&s.players);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const frames=all.filter(s=>s.session===session&&s.bullets&&s.tick<=end.tick&&!s.paused);
      const projectiles=new Map();
      for(const row of frames){
        for(const z of row.bullets)if(['echo_missile','missile'].includes(z.kind)){
          projectiles.set(z.id,{kind:z.kind,id:z.id,launchTick:z.expires-154});
        }
      }
      const row={...c,initialTick:ready.tick,stock:end.players[0].missiles,bars:end.players[0].gauges.bars,
        projectiles:[...projectiles.values()],impacts:trace.events.filter(r=>r.kind==='impact')
          .map(({tick,attack,executor,target,hp,raw})=>({tick,attack,executor,target,hp,raw}))};
      report.push(row);console.log(JSON.stringify(row));
    }
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const reaction=byName.reaction;
    assert.equal(byName['kill-control'].projectiles.length,1);
    assert.equal(reaction.projectiles.filter(b=>b.kind==='echo_missile').length,2);
    assert.equal(reaction.impacts.filter(h=>h.attack==='echo_missile'&&h.hp===10&&h.raw===66).length,2);
    assert.equal(reaction.stock,2);
    assert.deepEqual(byName['full-control'].projectiles,[]);
    const overflow=byName['free-overflow'];
    assert.deepEqual(overflow.projectiles.map(p=>p.launchTick-overflow.initialTick),[385,770]);
    assert.deepEqual(overflow.bars,[]);
    assert.equal(overflow.stock,3);
    for(const name of ['near','far']){
      const row=byName[name],hit=row.impacts[0],shot=row.projectiles[0];
      assert.equal(hit.attack,'missile');
      assert.ok(Math.abs(hit.hp-120*(1+0.25*(hit.tick-shot.launchTick)/64))<0.002,name);
    }
    assert.ok(byName.far.impacts[0].hp>byName.near.impacts[0].hp);
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS three legendary rocket cards: reaction, free overflow and damage in flight');
    
  } finally {ws.close();}
}
module.exports={legendRockets};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await legendRockets(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
