// Observe every Context shop card in an isolated live scenario.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const groups=[
  {mode:'area',first:1,values:[0,15,30,50,85]},
  {mode:'expansion',first:5,values:[0,20,35,55,90]},
  {mode:'haste',first:9,values:[0,15,30,50,80]},
  {mode:'overload-power',first:13,values:[0,10,20,35,60]},
  {mode:'overload-duration',first:17,values:[0,.3,.6,1,1.5]},
];
const cases=groups.flatMap(({mode,first,values})=>values.map((p,i)=>({mode,card:i?first+i-1:0,p})));
async function contextShop(url,output=process.env.SESSION_CONTEXT_SHOP_OUTPUT||'tests/_browser/context/shop.json'){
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
    send(1,'select',{class:'context'});send(1,'ready',{value:true});
    await read(s=>s.players?.find(p=>p.id===hello.id&&p.ready));
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const report=[];
    for(const [i,c] of cases.entries()){
      const session=base.session+i+1;
      const extent=c.mode==='area'?200:c.mode==='expansion'?350:65;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'reptiloid',
        trace:true,stationary:true,seed:211,hp:5000,armor:0,point:[2020+extent,2160]}});
      send(session,'pause',{value:true});
      const key='context.shop.'+String(c.card).padStart(3,'0');
      if(c.card)send(session,'level',{player:hello.id,talent:key,level:1,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&Number(s.players[0].levels[key]??0)===Number(!!c.card));
      send(session,'pause',{value:false});
      const opts={dx:0,dy:0,angle:0,reload:false,fire:false};
      const row={...c};
      if(c.mode==='area'){
        const s=await read(s=>s.session===session&&s.players&&s.tick>=34);
        row.radius=s.players[0].aura;
        row.damage=5000-s.enemies[0].hp;
        assert.ok(Math.abs(row.radius-180*Math.sqrt(1+c.p/100))<0.002,JSON.stringify(row));
        assert.equal(row.damage,c.card?16:0,JSON.stringify(row));
      }else if(c.mode==='expansion'||c.mode==='haste'){
        send(session,'input',{...opts,seq:1,fire:true});
        const start=await read(s=>s.session===session&&s.players?.[0].primary_until>s.tick);
        send(session,'input',{...opts,seq:2});
        const [begin,due]=start.players[0].gauges.primary;
        row.cooldown=due-begin;
        if(c.mode==='expansion'){
          await read(s=>s.session===session&&s.players&&s.tick>=begin+80);
          const frames=all.filter(s=>s.session===session&&s.players&&s.tick>=begin&&s.tick<=begin+80);
          row.peak=Math.max(...frames.map(s=>s.players[0].aura));
          row.damage=5000-Math.min(...frames.map(s=>s.enemies[0].hp));
          assert.ok(Math.abs(row.peak-180*Math.sqrt(1+3*(1+c.p/100)))<4.2,JSON.stringify(row));
          assert.equal(row.damage,c.card?16:0,JSON.stringify(row));
        }else{
          assert.equal(row.cooldown,Math.ceil(3.2*64/(1+c.p/100)),JSON.stringify(row));
          await read(s=>s.session===session&&s.players&&s.tick>=due);
          send(session,'input',{...opts,seq:3,fire:true});
          const second=await read(s=>s.session===session&&s.players?.[0].primary_until>due);
          row.recast=second.players[0].gauges.primary[0]-due;
          assert.ok(row.recast>=0&&row.recast<=4,JSON.stringify(row));
        }
      }else{
        send(session,'input',{...opts,seq:1,secondary:true});
        const start=await read(s=>s.session===session&&s.players?.[0].gauges.aux>s.tick);
        if(c.mode==='overload-power'){
          const hit=await read(s=>s.session===session&&s.enemies?.[0]?.hp<5000);
          row.damage=5000-hit.enemies[0].hp;
          assert.ok(Math.abs(row.damage-16*(1+c.p/100))<0.002,JSON.stringify(row));
        }else{
          const until=start.players[0].gauges.aux;
          row.duration=until-start.players[0].gauges.alt[0];
          assert.equal(row.duration,Math.round((2.6+c.p)*64),JSON.stringify(row));
          const end=await read(s=>s.session===session&&s.players&&s.tick>=until);
          assert.equal(end.players[0].aura,180,JSON.stringify(row));
          row.reverted=end.tick;
        }
      }
      report.push(row);console.log(JSON.stringify(row));
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS the twenty Context shop cards on actual range, aura damage and timing');
  } finally {ws.close();}
}
module.exports={contextShop};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await contextShop(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
