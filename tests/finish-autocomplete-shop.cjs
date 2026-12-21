// Observe every Autocomplete shop card in an isolated live scenario.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const percents=[10,20,35,60];
const cases=[
  ...Array.from({length:5},(_,i)=>({mode:'capacity',card:i,ready:3+i})),
  ...Array.from({length:5},(_,i)=>({mode:'haste',card:i?i+4:0,p:i?percents[i-1]:0})),
  ...Array.from({length:5},(_,i)=>({mode:'barrage',card:i?i+8:0,p:i?percents[i-1]:0})),
  ...Array.from({length:5},(_,i)=>({mode:'skip',card:i?i+12:0,p:i?percents[i-1]:0})),
];
async function shopEffects(url,output=process.env.SESSION_AUTOCOMPLETE_SHOP_OUTPUT||'tests/_browser/autocomplete/shop.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
    ws.binaryType='arraybuffer';
    const queue=[],all=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);all.push(s);};
    await once(ws,'open');ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+9500;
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
      send(session-1,'scenario',{case:{map:'campus',count:c.mode==='skip'?0:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2085,2160]}});
      send(session,'pause',{value:true});
      const key='autocomplete.shop.'+String(c.card).padStart(3,'0');
      if(c.card)send(session,'level',{player:hello.id,talent:key,level:1,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===Number(!!c.card));
      send(session,'pause',{value:false});
      const opts={dx:0,dy:0,angle:c.mode==='skip'?Math.PI:0,reload:false,fire:false};
      const row={...c};
      if(c.mode==='skip'){
        send(session,'input',{...opts,seq:1,shift:true});
        const dash=await read(s=>s.session===session&&s.players?.[0].shift_until>s.tick);
        row.distance=Math.hypot(dash.players[0].x-ready.players[0].x,dash.players[0].y-ready.players[0].y);
        assert.ok(Math.abs(row.distance-280*(1+c.p/100))<1.001,JSON.stringify(row));
      }else if(c.mode==='barrage'){
        send(session,'input',{...opts,seq:1,secondary:true});
        await read(s=>s.session===session&&s.enemies?.[0]?.hp<5000);
        send(session,'pause',{value:true});
        await read(s=>s.session===session&&s.paused);
        send(session,'report');
        const trace=await read(s=>s.session===session&&s.op==='lab_report');
        row.damage=trace.events.find(e=>e.kind==='impact'&&e.attack==='barrage').hp;
        assert.ok(Math.abs(row.damage-120*(1+c.p/100))<0.003,JSON.stringify(row));
      }else{
        send(session,'input',{...opts,seq:1,fire:true});
        const fire=await read(s=>s.session===session&&s.bullets?.some(b=>b.kind==='missile'));
        send(session,'input',{...opts,seq:2});
        row.stockAfter=fire.players[0].missiles;
        if(c.mode==='capacity'){
          assert.equal(row.stockAfter,c.ready-1,JSON.stringify(row));
        }else{
          const [[from,to]]=fire.players[0].gauges.bars;
          row.delay=to-from;
          assert.equal(row.delay,Math.ceil(384/(1+c.p/100)),JSON.stringify(row));
          const recovered=await read(s=>s.session===session&&s.players?.[0].missiles===3);
          row.restoredAt=recovered.tick;
          assert.ok(recovered.tick>=to&&recovered.tick<=to+2,JSON.stringify(row));
        }
      }
      report.push(row);console.log(JSON.stringify(row));
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS the sixteen Autocomplete shop cards on real network inputs');
  } finally {ws.close();}
}
module.exports={shopEffects};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await shopEffects(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
