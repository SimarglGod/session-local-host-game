// Exact event transport: actual eight WebSocket slot joins, live battle,
// full/delta decoding and room downgrade/re-upgrade, not physical LAN FPS.
const {spawn}=require('node:child_process'),{once}=require('node:events');
const {resolve,join}=require('node:path'),fs=require('node:fs'),assert=require('node:assert/strict');
const restore=require('../public/v2/snapshot.js'),{snapshotBytes,decodeSnapshot}=restore;
const enc=x=>Buffer.from(JSON.stringify(x)),delay=ms=>new Promise(r=>setTimeout(r,ms));
const wait=async(fn,why,limit=20000)=>{const end=Date.now()+limit;while(Date.now()<end){const v=fn();if(v)return v;await delay(25);}throw Error('Timeout '+why);};
const flags={v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true,binary_moving:true,binary_lines:true,binary_enemies:true,binary_xor_moving:true};
const norm=e=>({...e,x:Math.fround(e.x),y:Math.fround(e.y),amount:Math.fround(e.amount)});
const hash=rows=>require('node:crypto').createHash('sha256').update(JSON.stringify(rows.map(norm))).digest('hex');
const decode=b=>decodeSnapshot(b,new TextDecoder());
// Structural boundaries, safe u53 ID, negative/fractional f32 geometry, dictionary.
{
 const n=32,b=Buffer.alloc(5+33*n);b[0]=14;b.writeUInt32LE(n,1);
 function word(i,j,v){const t=Buffer.alloc(4);t.writeUInt32LE(v>>>0);for(let k=0;k<4;k++)b[5+(4*j+k)*n+i]=t[k];}
 const f=v=>{const t=Buffer.alloc(4);t.writeFloatLE(v);return t.readUInt32LE();};
 for(let i=0;i<n;i++){for(const [j,v] of [i+1,1,7,9,10,f(-1.25),f(3.125),f(.125)].entries())word(i,j,v);b[5+32*n+i]=i%2;}
 const msg={op:'full',events:[],event_kinds:['hit','heal']};
 const rows=decode(Buffer.concat([b,enc(msg)])).events;
 assert.equal(rows[31].id,4294967328);assert.equal(rows[1].kind,'heal');assert.equal(rows[0].x,-1.25);
 const bad=Buffer.from(b);bad[5+32*n]=2;
 assert.throws(()=>decode(Buffer.concat([bad,enc(msg)])),/bad event row/);
 assert.throws(()=>decode(Buffer.concat([b,b,enc(msg)])),/bad event count/);
 assert.throws(()=>decode(Buffer.concat([b,enc({...msg,event_kinds:['same','same']})])),/missing event table/);
 assert.throws(()=>decode(Buffer.concat([b,enc({...msg,events:[{}]})])),/missing event table/);
 const unsafe=Buffer.from(b);unsafe[5+6*n]=32; // high word 0x00200001 => > JS safe integer
 assert.throws(()=>decode(Buffer.concat([unsafe,enc(msg)])),/bad event row/);
}
// Optional Rust mixed-wave capture: both formats encoded from the exact
// same real states. Verify all rows through the shipped JS decoder and restore.
if(process.env.SESSION_EVENT_WITNESS_DIR){
 const dir=process.env.SESSION_EVENT_WITNESS_DIR,wave=process.env.SESSION_MIX_WAVE||35;let old,newer;
 for(const kind of ['full','delta']){
  const prefix=join(dir,'actual-event-'+wave+'-'+kind+'-');
  const a=decode(fs.readFileSync(prefix+'plain.bin')),b=decode(fs.readFileSync(prefix+'packed.bin'));
  assert.equal(a.op,kind);assert.equal(b.op,kind);assert.deepEqual(a.events.map(norm),b.events.map(norm));
  old=restore(old,a,64);newer=restore(newer,b,64);
  assert.ok(old&&newer);assert.deepEqual(old.events.map(norm),newer.events.map(norm));
  console.log('actual equal event rows',kind,a.tick,a.events.length,old.events.length);
 }
}
(async()=>{
 const out=resolve(process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-event-codec');fs.mkdirSync(out,{recursive:true});
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()}),all=[];
 try{
  const url=String((await once(server.stdout,'data'))[0]).trim().split(' ').pop().replace('http:','ws:').replace('/v2/','/ws');
  const send=(p,session,op,extra={})=>p.ws.send(enc({session,command:{op,...extra}}));
  async function connect(flag,token){
   const ws=new WebSocket(url);ws.binaryType='arraybuffer';const p={ws,flag,frames:[],errors:[],mismatches:0};all.push(p);
   ws.onmessage=e=>{try{
    const raw=snapshotBytes(e.data),msg=decode(raw);
    if(msg.op==='welcome'){p.hello=msg;return;}if(msg.op==='error'){p.errors.push(msg.code);return;}
    if(!['full','delta'].includes(msg.op))return;
    if(!flag&&raw[0]===14)throw Error('event table sent to legacy peer');
    const next=restore(p.state,msg,p.hello.hz);if(!next){p.mismatches++;return;}p.state=next;
    const rows=next.events||[];if(rows.some((v,i)=>i>0&&v.id<=rows[i-1].id))throw Error('event order');
    p.frames.push({session:next.session,tick:next.tick,op:msg.op,snapshot:next.snapshot_id,tag:raw[0],count:rows.length,hash:hash(rows)});
    if(p.frames.length>1200)p.frames.shift();
   }catch(err){p.errors.push(err.message);}};
   await once(ws,'open');ws.send(enc({...flags,binary_events:flag,...token?{token}:{}}));await wait(()=>p.hello&&p.state,'join');return p;
  }
  const peers=[];for(let i=0;i<8;i++)peers.push(await connect(true));const host=peers[0];
  send(host,1,'configure',{map:'campus',mode:'sandbox'});await wait(()=>peers.every(p=>p.state?.mode==='sandbox'),'sandbox');
  for(let i=0;i<8;i++){
   send(peers[i],1,'select',{class:host.hello.classes[i]});
   await wait(()=>peers[i].state.players.find(x=>x.id===peers[i].hello.id)?.class===i,'class '+i);
   send(peers[i],1,'ready',{value:true});
  }
  await wait(()=>host.state.players.every(p=>p.ready),'ready');send(host,1,'start');await wait(()=>host.state.session===2,'start');
  const context=host.state.players.find(p=>p.class===2);
  send(host,2,'scenario',{case:{map:'campus',enemy:'reptiloid',count:192,wave:30,difficulty:1,seed:77,point:[context.x,context.y-90],hp:1000000,stationary:true}});
  await wait(()=>peers.every(p=>p.state?.session===3),'live scenario');
  let seq=0,live=true;const fight=async()=>{while(live){for(const p of peers)if(p.ws.readyState===WebSocket.OPEN&&p.state?.session===3)send(p,3,'input',{seq:++seq,dx:0,dy:0,angle:-Math.PI/2,fire:true,reload:false,secondary:false});await delay(80);}};
  const fighting=fight();
  async function match(a,b,accept,why){
   const witness=await wait(()=>{for(const r of b.frames.slice().reverse()){if(r.session!==3||!accept(r))continue;const q=a.frames.find(f=>f.session===3&&f.snapshot===r.snapshot&&accept(f));if(q&&q.op===r.op)return [q,r];}return null;},why);
   assert.equal(witness[0].count,witness[1].count);assert.equal(witness[0].hash,witness[1].hash);return witness[0];
  }
  let modernFull,modernDelta,legacyFull,upgradeFull;
  try{
   modernFull=await match(host,peers[7],r=>r.tag===14&&r.op==='full','tag14 full');
   modernDelta=await match(host,peers[7],r=>r.tag===14&&r.op==='delta','tag14 delta');
   const token=peers[7].hello.token;
   peers[7].ws.close();await wait(()=>!host.state.players.find(x=>x.id===peers[7].hello.id).online,'offline');
   peers[7]=await connect(false,token);
   legacyFull=await match(host,peers[7],r=>r.tag!==14&&r.count>=32&&r.op==='full','legacy full');
   peers[7].ws.close();await wait(()=>!host.state.players.find(x=>x.id===peers[7].hello.id).online,'legacy offline');
   peers[7]=await connect(true,token);
   upgradeFull=await match(host,peers[7],r=>r.tag===14&&r.op==='full','upgrade full');
   assert.ok(all.every(p=>!p.errors.length&&!p.mismatches),JSON.stringify(all.map(p=>({errors:p.errors,mismatches:p.mismatches}))));
   const result={modernFull,modernDelta,legacyFull,upgradeFull,slots:8,peers:all.map(p=>({modern:p.flag,frames:p.frames.length,eventTables:p.frames.filter(f=>f.tag===14).length,maxEvents:Math.max(...p.frames.map(f=>f.count)),errors:p.errors,mismatches:p.mismatches}))};
   fs.writeFileSync(join(out,'witness.json'),JSON.stringify(result,null,2)+'\n');console.log('PASS actual event tables, full and delta, eight clients, legacy downgrade/re-upgrade',result);
  }catch(err){console.error(all.map(p=>({tick:p.state?.tick,phase:p.state?.phase,events:Math.max(0,...p.frames.map(f=>f.count)),tables:p.frames.filter(f=>f.tag===14).length,errors:p.errors,mismatch:p.mismatches})));throw err;}
  finally{live=false;await fighting;}
 }finally{for(const p of all)p.ws.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
