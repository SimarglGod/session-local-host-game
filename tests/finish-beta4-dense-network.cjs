// Eight actual WebSockets, exact shipped snapshot decoding/restore, 2500 live
// moving enemies via the host-only F2 stress fixture. Synthetic network test,
// not physical eight-player LAN or normal-wave survival evidence.
const {spawn}=require('node:child_process');const {once}=require('node:events');
const {resolve,join}=require('node:path');const fs=require('node:fs');const assert=require('node:assert/strict');
const restore=require('../public/v2/snapshot.js');const {snapshotBytes,decodeSnapshot}=restore;
const output=resolve(process.env.SESSION_QA_OUTPUT||'tests/_browser/beta4-dense-network');fs.mkdirSync(output,{recursive:true});
const delay=ms=>new Promise(r=>setTimeout(r,ms));
const wait=async(fn,why,limit=20000)=>{const end=Date.now()+limit;while(Date.now()<end){const value=fn();if(value)return value;await delay(25);}throw Error('Timeout: '+why);};
const enc=x=>Buffer.from(JSON.stringify(x));
// Allow 5% for snapshot cadence and scheduling on shared CI runners.
// The measured rate is observed simulation ticks per real second, not FPS.
const hz=64,minTickHz=hz*.95;
const credit=process.env.SESSION_SNAPSHOT_CREDIT==='1';
(async()=>{
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()});const peers=[];
 try{
  const url=String((await once(server.stdout,'data'))[0]).trim().split(' ').pop().replace('http:','ws:').replace('/v2/','/ws');
  for(let i=0;i<8;i++){
   const ws=new WebSocket(url);ws.binaryType='arraybuffer';const p={ws,hello:null,state:null,errors:[],tags:0,frames:0,bytes:0,mismatch:0,seen:new Set()};peers.push(p);
   ws.onmessage=e=>{
    try{
     const raw=snapshotBytes(e.data),msg=decodeSnapshot(raw,new TextDecoder());
     if(msg.op==='welcome'){p.hello=msg;if(credit){assert.equal(msg.snapshot_credit,6);ws.send(enc({snapshot_ack:0}));}return;}
     if(msg.op==='error'){p.errors.push(msg.code);return;}
     if(msg.op!=='full'&&msg.op!=='delta')return;
     const next=restore(p.state,msg,p.hello.hz);
     if(!next){p.mismatch++;return;}
     p.state=next;
     if(credit)ws.send(enc({snapshot_ack:next.snapshot_id}));
     if(p.lastFrameMs===undefined)return; // All eight clients start together.
     if(next.session!==3||next.enemies.length<2500){p.errors.push('fixture_changed');return;}
     const now=performance.now();
     p.maxGapMs=Math.max(p.maxGapMs,now-p.lastFrameMs);
     p.lastFrameMs=now;
     p.minOnline=Math.min(p.minOnline,next.players.filter(q=>q.online).length);
     p.frames++;p.bytes+=e.data.byteLength;
     if(raw[0]===10||raw[0]===13)p.tags++;
     p.seen.add(next.tick);p.max=Math.max(p.max||0,next.enemies.length);
    }catch(err){p.errors.push(err.message);}
   };
   await once(ws,'open');ws.send(enc({v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true,binary_moving:true,binary_lines:true,binary_enemies:true,binary_xor_moving:true}));await wait(()=>p.hello&&p.state,'peer join '+i);
  }
  const send=(p,session,op,extra={})=>p.ws.send(enc({session,command:{op,...extra}}));
  send(peers[0],1,'configure',{map:'campus',mode:'sandbox'});await wait(()=>peers.every(p=>p.state?.mode==='sandbox'),'sandbox');
  const classes=peers[0].hello.classes;
  for(let i=0;i<8;i++){send(peers[i],1,'select',{class:classes[i]});await wait(()=>peers[i].state.players.find(q=>q.id===peers[i].hello.id)?.class===i,'select '+i);send(peers[i],1,'ready',{value:true});}
  await wait(()=>peers.every(p=>p.state.players.every(x=>x.ready)),'all ready');send(peers[0],1,'start');await wait(()=>peers.every(p=>p.state?.session===2&&p.state.phase==='practice'),'started');
  send(peers[0],2,'scenario',{case:{map:'campus',enemy:'reptiloid',count:2500,wave:30,difficulty:1,seed:211,point:[640,480],hp:1000000,stationary:false}});
  await wait(()=>peers.every(p=>p.state?.session===3&&p.state.enemies.length===2500),'2500 real profiles',30000);
  const start=performance.now(),initial=peers.map(p=>p.state.tick);let seq=0;
  for(const p of peers){
   p.lastFrameMs=start;p.maxGapMs=0;p.minOnline=p.state.players.filter(q=>q.online).length;
  }
  while(performance.now()-start<7000){for(const p of peers)send(p,3,'input',{seq:++seq,dx:0,dy:0,angle:0,fire:true,reload:false,secondary:false});await delay(80);}
  const end=performance.now(),elapsedMs=end-start;
  const rows=peers.map((p,i)=>{
   const tickAdvance=p.state.tick-initial[i];
   return {slot:p.hello.id,frames:p.frames,uniqueTicks:p.seen.size,exactMovingFrames:p.tags,maxEnemies:p.max,
    payloadBytes:p.bytes,tickAdvance,tickHz:tickAdvance*1000/elapsedMs,serverHz:p.hello.hz,
    maxGapMs:Math.max(p.maxGapMs,end-p.lastFrameMs),tailGapMs:end-p.lastFrameMs,
    phase:p.state.phase,errors:p.errors,mismatch:p.mismatch,diagnostics:p.state.diagnostics,
    online:p.state.players.filter(q=>q.online).length,minOnline:p.minOnline,connected:p.ws.readyState===WebSocket.OPEN};
  });
  const maxGapMs=Math.max(...rows.map(r=>r.maxGapMs));
  fs.writeFileSync(join(output,'witness.json'),JSON.stringify({credit,elapsedMs,minTickHz,maxGapMs,rows},null,2)+'\n');
  assert.ok(rows.every(r=>r.maxEnemies>=2500&&r.uniqueTicks>10&&r.tickAdvance>=64&&r.serverHz===hz&&
    r.tickHz>=minTickHz&&r.online===8&&r.minOnline===8&&r.connected&&r.exactMovingFrames>0&&!r.errors.length&&!r.mismatch),JSON.stringify(rows));
  console.log('PASS 2500 actual server enemies, all eight peers restore exact moving tables',rows.map(r=>({frames:r.frames,ticks:r.tickAdvance,tags:r.exactMovingFrames})));
 }finally{for(const p of peers) p.ws.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1;});
