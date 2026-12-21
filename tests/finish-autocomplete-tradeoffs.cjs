// Observe actual tradeoffs in charge timing and rocket damage (W070, W071, W073, W074).
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'normal',card:0,cap:3,hit:120,delay:384,r:7},
  {name:'power',card:70,cap:3,hit:192,delay:512,r:7},
  {name:'autonomous-manual',card:71,cap:3,hit:90,delay:384,r:7},
  {name:'large-reserve',card:73,cap:6,hit:120,delay:512,r:7},
  {name:'mega-rocket',card:74,cap:3,hit:300,delay:768,r:12.25},
  {name:'autonomous-auto',card:71,cap:3,hit:48,r:7},
];
async function manualTradeoffs(url,output=process.env.SESSION_TRADEOFF_OUTPUT||'tests/_browser/autocomplete/manual-tradeoffs.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2085,2160]}});
      send(session,'pause',{value:true});
      const key='autocomplete.wave.'+String(c.card).padStart(3,'0');
      if(c.card)send(session,'level',{player:hello.id,talent:key,level:1,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===Number(!!c.card));
      send(session,'pause',{value:false});
      const isAuto=c.name.endsWith('-auto');
      if(!isAuto)send(session,'input',{dx:0,dy:0,angle:0,reload:false,fire:true,seq:1});
      const fire=await read(s=>s.session===session&&s.bullets?.some(b=>b.kind===(isAuto?'auto_missile':'missile')));
      const rocket=fire.bullets.find(b=>b.kind===(isAuto?'auto_missile':'missile'));
      if(!isAuto)send(session,'input',{dx:0,dy:0,angle:0,reload:false,fire:false,seq:2});
      const impact=await read(s=>s.session===session&&s.enemies?.[0]?.hp<1000&&s.players);
      const delay=fire.players[0].gauges.bars.map(b=>b[1]-b[0]);
      const row={...c,launchTick:rocket.expires-154,loss:1000-impact.enemies[0].hp,
        radius:rocket.r,remaining:fire.players[0].missiles,timers:delay};
      assert.ok(Math.abs(row.loss-c.hit)<0.002,c.name);
      assert.ok(Math.abs(row.radius-c.r)<0.002,c.name);
      assert.equal(row.remaining,c.cap-Number(!isAuto),c.name);
      assert.deepEqual(delay,isAuto?[]:[c.delay],c.name);
      if(isAuto)assert.equal(row.launchTick-ready.tick,59);
      report.push(row);console.log(JSON.stringify(row));
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Autocomplete manual rocket tradeoffs and Autonomous Mode');
  } finally {ws.close();}
}
module.exports={manualTradeoffs};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await manualTradeoffs(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
