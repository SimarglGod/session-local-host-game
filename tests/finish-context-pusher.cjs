// A real Pusher front must keep its own attack-rate effect in a room with Context.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
async function connect(url){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[],frames=[];
  const raw=obj=>ws.send(Buffer.from(JSON.stringify(obj)));
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);frames.push(s);};
  await once(ws,'open');raw({v:8});
  const read=async accept=>{
    const timeout=Date.now()+14000;
    while(Date.now()<timeout){
      const err=queue.find(s=>s.code);
      if(err)throw new Error(JSON.stringify(err));
      const i=queue.findIndex(accept);
      if(i>=0)return queue.splice(0,i+1).at(-1);
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-4).map(s=>[s.op,s.tick,s.session,s.enemies?.length])));
  };
  return {ws,frames,read,hello:await read(s=>s.id),send:(session,op,extra={})=>raw({session,command:{op,...extra}})};
}
async function contextPusher(url,output=process.env.SESSION_CONTEXT_PUSHER_OUTPUT||'tests/_browser/context/pusher.json'){
  const a=await connect(url),b=await connect(url);
  const rows=[];
  try {
    a.send(1,'configure',{map:'campus',mode:'sandbox'});
    await b.read(s=>s.mode==='sandbox');
    a.send(1,'select',{class:'context'});b.send(1,'select',{class:'pusher'});
    a.send(1,'ready',{value:true});b.send(1,'ready',{value:true});
    await a.read(s=>s.players?.length===2&&s.players.every(p=>p.ready));
    a.send(1,'start');
    const base=await a.read(s=>s.phase==='practice');
    for(const [i,[push,aura]] of [[false,false],[true,false],[true,true]].entries()){
      const session=base.session+i+1;
      a.send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'ufo',
        trace:true,seed:211,hp:5000,armor:0,point:[2265,2160]}});
      a.send(session,'level',{player:a.hello.id,talent:'context.shop.004',level:4,prepare:false});
      a.send(session,'level',{player:a.hello.id,talent:'context.wave.089',level:1,prepare:false});
      if(push)a.send(session,'level',{player:b.hello.id,talent:'pusher.wave.040',level:1,prepare:false});
      if(aura)a.send(session,'level',{player:a.hello.id,talent:'context.wave.045',level:1,prepare:false});
      const own=s=>s.session===session&&s.players?.length===2&&s.enemies?.length===1;
      const ready=await a.read(s=>own(s)&&s.players.find(p=>p.id===a.hello.id).levels['context.wave.089']===1
        &&Boolean(s.players.find(p=>p.id===b.hello.id).levels['pusher.wave.040'])===push
        &&Boolean(s.players.find(p=>p.id===a.hello.id).levels['context.wave.045'])===aura);
      const peer=ready.players.find(p=>p.id===b.hello.id),e=ready.enemies[0];
      const opts={seq:1,dx:0,dy:0,angle:Math.atan2(e.y-peer.y,e.x-peer.x),fire:true,reload:false};
      b.send(session,'input',opts);
      await a.read(s=>own(s)&&s.tick>=ready.tick+12);
      b.send(session,'input',{...opts,seq:2,fire:false});
      const end=await a.read(s=>own(s)&&s.tick>=535);
      a.send(session,'report');
      const report=await a.read(s=>s.session===session&&s.op==='lab_report');
      const born=new Set();
      for(const frame of a.frames.filter(s=>own(s)&&s.tick<=end.tick)){
        for(const z of frame.bullets??[]){
          if(z.kind==='hostile'&&z.owner===e.id)born.add(z.expires-384);
        }
      }
      const shotTicks=[...born].sort((a,b)=>a-b);
      const impact=report.events.find(e=>e.kind==='impact'&&e.owner===b.hello.id);
      assert.ok(impact&&impact.tick<shotTicks[0],JSON.stringify({push,aura,shotTicks,impact}));
      rows.push({push,aura,shotTicks,frontHit:[impact.tick,impact.hp]});
      console.log(JSON.stringify(rows.at(-1)));
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(rows,null,2)+'\n');
    const intervals=row=>row.shotTicks.slice(1,3).map((tick,i)=>tick-row.shotTicks[i]);
    assert.deepEqual(intervals(rows[0]),[154,154]);
    assert.deepEqual(intervals(rows[1]),[172,172]);
    assert.deepEqual(intervals(rows[2]),[220,220]);
    assert.equal(new Set(rows.map(r=>r.shotTicks[0])).size,1);
    console.log('PASS Context does not erase the Pusher front and preserves the strongest attack-rate effect');
  } finally {a.ws.close();b.ws.close();}
}
module.exports={contextPusher};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await contextPusher(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
