// Live missile chain damage and electric fields (Autocomplete W053, W059–066).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
   {name:'charm-control',cards:[['autocomplete.wave.041',1]],mode:'charm'},
   {name:'chain-charm',cards:[['autocomplete.boss.004',1]],mode:'charm'},
   {name:'electric-control',cards:[['autocomplete.wave.053',1]],mode:'electric'},
   {name:'cascade',cards:[['autocomplete.boss.009',1]],mode:'electric'},
];
async function legendChains(url,output=process.env.SESSION_LEGEND_CHAIN_OUTPUT||'tests/_browser/autocomplete/legend-chains.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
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
      send(session-1,'scenario',{case:{map:'campus',count:8,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:2,hp:1000,armor:0,point:[2140,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      const opts={dx:0,dy:0,angle:0,reload:false};
      send(session,'input',{...opts,fire:true,seq:1});
      await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
      send(session,'input',{...opts,fire:false,seq:2});
      const hit=await read(s=>s.session===session&&s.enemies?.some(e=>e.hp<1000)&&s.field);
      const end=await read(s=>s.session===session&&s.tick>=hit.tick+3&&s.field);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      report.push({name:c.name,initialTick:ready.tick,stock:end.players[0].missiles,
        controlled:Object.keys(hit.field.controlled).map(Number),
        impacts:trace.events.filter(r=>r.kind==='impact')
          .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}))});
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const [plainCharm,chained,plainElectric,cascade]=report;
    assert.equal(plainCharm.controlled.length,1);
    assert.equal(chained.controlled.length,3);
    const electrical=r=>r.impacts.filter(h=>h.attack==='impact'&&Math.abs(h.hp-42)<0.002);
    assert.equal(electrical(plainElectric).length,3);
    assert.equal(electrical(cascade).length,12);
    assert.ok(report.every(r=>r.stock===2));
    assert.equal(new Set(electrical(cascade).map(r=>r.tick)).size,1);
    console.log('PASS chained capture is capped at two neighbors and the three cascade branches do not recurse');
  } finally {ws.close();}
}
module.exports={legendChains};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await legendChains(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
