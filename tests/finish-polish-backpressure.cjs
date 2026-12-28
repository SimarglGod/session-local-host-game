// Actual eight socket peers, bounded application receipts. Holding ACKs
// reproduces a blocked browser consumer without changing simulation ticks.
// A legacy peer never opts in. A non-acknowledging peer can still issue
// genuine input and coordination commands, then recover the exact latest full.
const {spawn}=require('node:child_process'),{once}=require('node:events');
const {resolve,join}=require('node:path'),fs=require('node:fs'),assert=require('node:assert/strict');
const restore=require('../public/v2/snapshot.js'),{snapshotBytes,decodeSnapshot}=restore;
const enc=x=>Buffer.from(JSON.stringify(x)),delay=ms=>new Promise(r=>setTimeout(r,ms));
const wait=async(fn,why,limit=20000)=>{const end=Date.now()+limit;while(Date.now()<end){const v=fn();if(v)return v;await delay(15);}throw Error('Timeout '+why);};
const flags={v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true,binary_moving:true,binary_lines:true,binary_enemies:true,binary_xor_moving:true,binary_events:true};
const dense=process.env.SESSION_BACKPRESSURE_DENSE==='1';
const output=resolve(process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-backpressure');fs.mkdirSync(output,{recursive:true});
(async()=>{
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()}),peers=[];
 try{
  const url=String((await once(server.stdout,'data'))[0]).trim().split(' ').pop().replace('http:','ws:').replace('/v2/','/ws');
  const send=(p,op,extra={})=>p.ws.send(enc({session:p.state.session,command:{op,...extra}}));
  const ack=(p,n)=>p.ws.send(enc({snapshot_ack:n}));
  for(let i=0;i<8;i++){
   const ws=new WebSocket(url);ws.binaryType='arraybuffer';const p={ws,modern:i!==7,hold:false,frames:[],errors:[],mismatch:0};peers.push(p);
   ws.onmessage=e=>{try{
    const msg=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());
    if(msg.op==='welcome'){p.hello=msg;if(p.modern){assert.equal(msg.snapshot_credit,6);ack(p,0);}return;}
    if(msg.op==='error'){p.errors.push(msg.code);return;}
    if(!['full','delta'].includes(msg.op))return;
    const next=restore(p.state,msg,p.hello.hz);if(!next){p.mismatch++;return;}p.state=next;
    p.frames.push({id:next.snapshot_id,tick:next.tick,session:next.session,op:msg.op,pings:structuredClone(next.pings||{}),ack:next.players.find(x=>x.id===p.hello.id)?.ack});
    if(p.modern&&!p.hold)ack(p,next.snapshot_id);
   }catch(err){p.errors.push(err.message);}};
   await once(ws,'open');ws.send(enc(flags));await wait(()=>p.hello&&p.state,'join '+i);
  }
  const [host,guest]=peers,legacy=peers[7];
  send(host,'configure',{map:'campus',mode:'sandbox'});await wait(()=>peers.every(p=>p.state.mode==='sandbox'),'sandbox');
  for(let i=0;i<8;i++){const p=peers[i];send(p,'select',{class:host.hello.classes[i]});await wait(()=>p.state.players.find(x=>x.id===p.hello.id)?.class===i,'select');send(p,'ready',{value:true});}
  await wait(()=>host.state.players.every(p=>p.ready),'ready');send(host,'start');await wait(()=>host.state.session===2,'start');
  send(host,'scenario',{case:{map:'campus',enemy:'reptiloid',count:dense?2500:0,wave:dense?30:1,difficulty:1,seed:211,stationary:!dense,...dense?{point:[640,480],hp:1000000}:{}}});
  await wait(()=>peers.every(p=>p.state.session===3&&p.state.enemies.length===(dense?2500:0)),'exact scenario');
  await wait(()=>peers.every(p=>p.state.tick>=16),'settle');
  guest.hold=true;const first=guest.frames.length,lastAck=guest.state.snapshot_id,hostTick=host.state.tick,legacyCount=legacy.frames.length;
  await wait(()=>guest.frames.length-first>=6,'credit window');
  await delay(400);
  const capped=guest.frames.length-first;
  assert.equal(capped,6,'only six real snapshots after last receipt');
  const stale=guest.state.snapshot_id,staleTick=guest.state.tick;
  ack(guest,Number.MAX_SAFE_INTEGER);ack(guest,lastAck);ack(guest,0);
  await wait(()=>host.state.tick>=hostTick+128,'healthy host advances despite slow peer');
  assert.equal(guest.frames.length-first,capped,'future/stale/zero ACK cannot release credit');
  assert.ok(legacy.frames.length-legacyCount>=30,'legacy stream remains flowing');
  const observedBefore=host.state.tick,point=[640,480],actor=guest.hello.id;
  // The actual incoming command must not queue behind its blocked output.
  send(guest,'ping',{point});
  const mark=await wait(()=>host.state.pings?.[actor],'slow peer ping on healthy host',3000);
  assert.deepEqual(mark.point,point);assert.equal(mark.until-mark.tick,384);
  assert.ok(mark.tick-observedBefore<=64,JSON.stringify({mark,observedBefore}));
  // Resume by acknowledging only a real applied frame. First new frame
  // must be a full because the publisher moved ahead during the hold.
  guest.hold=false;ack(guest,stale);
  await wait(()=>guest.state.snapshot_id>stale,'resume');const recovered=guest.frames.find(f=>f.id>stale);
  assert.equal(recovered.op,'full');assert.ok(recovered.tick>staleTick+64);
  assert.deepEqual(recovered.pings?.[actor],mark);
  await wait(()=>guest.frames.slice(-8).some(f=>f.op==='delta'),'delta recovery');
  assert.ok(peers.every(p=>!p.errors.length&&!p.mismatch&&p.state.players.filter(x=>x.online).length===8),JSON.stringify(peers.map(p=>({errors:p.errors,mismatch:p.mismatch}))));
  const result={dense,enemyCount:host.state.enemies.length,diagnostics:host.state.diagnostics,window:guest.hello.snapshot_credit,receivedWhileHeld:capped,lastAck,stale,staleTick,healthyTickAdvance:host.state.tick-hostTick,legacyFrames:legacy.frames.length-legacyCount,mark,recovered,peers:peers.map(p=>({id:p.hello.id,modern:p.modern,frames:p.frames.length,tick:p.state.tick,errors:p.errors,mismatch:p.mismatch,online:p.state.players.filter(x=>x.online).length}))};
  fs.writeFileSync(join(output,'witness.json'),JSON.stringify(result,null,2)+'\n');console.log('PASS actual eight peers, six in-flight snapshots, invalid ACKs, prompt command, fresh full/delta recovery and legacy',result);
 }finally{for(const p of peers)p.ws.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
