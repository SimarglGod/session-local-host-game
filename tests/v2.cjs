// Node 22+ and the same Playwright installation as browser.cjs.
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {chromium}=require('playwright');
const out=process.env.SESSION_QA_OUTPUT || 'tests/_browser/v2';
fs.mkdirSync(out,{recursive:true});
const boot=async()=>{
  const server=spawn(resolve(process.argv[2]||'server-v2/target/release/session-server.exe'),['127.0.0.1:0'],
    {windowsHide:true,cwd:process.argv[3]||process.cwd()});
  server.stderr.pipe(process.stderr);
  const [data]=await once(server.stdout,'data');
  return [server,String(data).trim().split(' ').pop()];
};
const encode=x=>Buffer.from(JSON.stringify(x));
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
assert.throws(()=>decodeSnapshot(Uint8Array.of(5,1,0,0,0,123,125),new TextDecoder()),/bad shot count/);
assert.throws(()=>snapshotBytes(Uint8Array.from([4,1,0,0,0,0,0,0])));
assert.throws(()=>snapshotBytes(Uint8Array.from([4,255,255,255,255,0])));
assert.throws(()=>snapshotBytes(Uint8Array.from([4,1,0,0,0,240])));
assert.equal(Buffer.from(snapshotBytes(Uint8Array.from([4,6,0,0,0,17,65,1,0]))).toString(),'AAAAAA');
{
  const restore=require('../public/v2/snapshot.js');
  const field={echoes:[],aftershocks:[]};
  const base={snapshot_id:3,session:2,tick:20,bullets:[],enemies:[],events:[],field};
  const shots=Array.from({length:4096},(_,n)=>[101+n,n,350,120,-80]);
  const burst={owner:1,kind:'bullet',expires:120,r:3,shots};
  const delta={op:'delta',session:2,base_id:3,tick:22,moving:[],gone:[],bullets:[],enemies:[],events:[],field,bursts:[burst]};
  const actual=restore(base,delta,64);
  assert.deepEqual(actual.bullets,shots.map(([id,x,y,vx,vy])=>({id,x,y,vx,vy,owner:1,kind:'bullet',expires:120,r:3})));
  assert.equal(restore(base,{...delta,bursts:[burst,burst]},64),null);
}
// A front-only delta and one sharing the shot columns both retain exact
// path and size indices, maximum start tick, and the original draw order.
{
  const paths=[[19,2,false,[30,40],0.5],[20,3,true,[50,60],0]];
  const sizes=[[1,2],[3,4]],rows=[[1,0,0xffffffff],[0,1,7],[1,0,0xffffffff]];
  const table={paths,sizes},field={fronts:[],front_table:table};
  for(const shots of [0,1]){
    const header=Buffer.alloc(9+20*shots+12*rows.length);header[0]=6;
    header.writeUInt32LE(shots,1);header.writeUInt32LE(rows.length,5);
    if(shots){header.writeUInt32LE(42,9);[1.25,2.5,-3.75,4].forEach((v,i)=>header.writeFloatLE(v,13+4*i));}
    rows.forEach((row,i)=>row.forEach((v,j)=>header.writeUInt32LE(v,9+20*shots+4*(j*rows.length+i))));
    const msg={op:'delta',field,...(shots?{bursts:[{owner:1,kind:'bullet',expires:20,r:3,count:1}]}:{})};
    const packet=Buffer.concat([header,encode(msg)]),actual=decodeSnapshot(packet,new TextDecoder());
    assert.deepEqual(actual.field.front_table,{paths,sizes,rows});
    if(shots)assert.deepEqual(actual.bursts[0].shots,[[42,1.25,2.5,-3.75,4]]);
    const broken=Buffer.from(packet);broken.writeUInt32LE(2,9+20*shots);
    assert.throws(()=>decodeSnapshot(broken,new TextDecoder()),/bad front row/);
    broken.writeUInt32LE(0xffffffff,5);
    assert.throws(()=>decodeSnapshot(broken,new TextDecoder()),/bad shot count/);
  }
}
// Verify exact four-column aftershock wrapper for both full and delta.
{
  const fields=[{pos:[-1.25,2.5],source:0xffffffff,end:71},{pos:[3.75,4.5],source:41,end:72}];
  const prefix=Buffer.alloc(5+16*fields.length);prefix[0]=7;prefix.writeUInt32LE(fields.length,1);
  fields.forEach((f,i)=>{
    const at=5+4*i,stride=4*fields.length;
    prefix.writeFloatLE(f.pos[0],at);prefix.writeFloatLE(f.pos[1],at+stride);
    prefix.writeUInt32LE(f.source,at+2*stride);prefix.writeUInt32LE(f.end,at+3*stride);
  });
  for(const op of ['full','delta']){
    const packet=Buffer.concat([prefix,encode({op,field:{aftershocks:[]}})]);
    assert.deepEqual(decodeSnapshot(packet,new TextDecoder()),{op,field:{aftershocks:fields}});
    const damaged=Buffer.from(packet);damaged.writeUInt32LE(0xffffffff,1);
    assert.throws(()=>decodeSnapshot(damaged,new TextDecoder()),/bad aftershock count/);
  }
  assert.throws(()=>decodeSnapshot(Buffer.concat([prefix,encode({op:'full',field:{aftershocks:fields}})]),new TextDecoder()),/missing aftershock field/);
}
// Tag 8 is a full frame, not a delta or a lossy reconstruction.
{
  const header=Buffer.alloc(5+20*2);header[0]=8;header.writeUInt32LE(2,1);
  const rows=[[11,1.25,-2.5,3.75,4],[12,-5.5,6.25,7,-8.5]];
  rows.forEach((row,i)=>row.forEach((v,j)=>j?
    header.writeFloatLE(v,5+4*(j*2+i)):header.writeUInt32LE(v,5+4*i)));
  const groups=[{owner:1,kind:'bullet',expires:20,r:3,count:1},{owner:2,kind:'missile',expires:40,r:6,count:1}];
  const msg={op:'full',bullets:[],bursts:groups};
  const packet=Buffer.concat([header,encode(msg)]),actual=decodeSnapshot(packet,new TextDecoder());
  assert.deepEqual(actual,{op:'full',bullets:rows.map(([id,x,y,vx,vy],i)=>{
    const {count,...g}=groups[i];return {id,x,y,vx,vy,...g};
  })});
  assert.throws(()=>decodeSnapshot(Buffer.concat([header,encode({...msg,op:'delta'})]),new TextDecoder()),/missing shot groups/);
  assert.throws(()=>decodeSnapshot(Buffer.concat([header,encode({...msg,bursts:[groups[0]]})]),new TextDecoder()),/incomplete shot groups/);
  const bad=Buffer.from(packet);bad.writeUInt32LE(11,9);
  assert.throws(()=>decodeSnapshot(bad,new TextDecoder()),/bad full shot/);
}
// Full front rows can wrap a normal full frame or the independently
// negotiated shot table. Reconstruct the exact order, including repeated paths.
{
  const header=Buffer.alloc(5+3*12);header[0]=9;header.writeUInt32LE(3,1);
  const rows=[[1,0,9],[0,1,7],[1,0,9]];
  rows.forEach((row,i)=>row.forEach((v,j)=>header.writeUInt32LE(v,5+4*(j*3+i))));
  const paths=[[19,2,false,[30,40],0.5],[20,3,true,[50,60],0]],sizes=[[1,2],[3,4]];
  const field={fronts:[],front_table:{paths,sizes}};
  const msg={op:'full',bullets:[],field};
  const expected=rows.map(([a,b,start])=>{
    const [id,owner,circle,origin,angle]=paths[a];return {start,id,owner,circle,origin,angle,d:sizes[b][0],width:sizes[b][1]};
  });
  const packet=Buffer.concat([header,encode(msg)]);
  assert.deepEqual(decodeSnapshot(packet,new TextDecoder()),{op:'full',bullets:[],field:{fronts:expected}});
  const shot=Buffer.alloc(25);shot[0]=8;shot.writeUInt32LE(1,1);shot.writeUInt32LE(101,5);
  [1.25,2.5,3.75,4].forEach((v,i)=>shot.writeFloatLE(v,9+4*i));
  const nested=Buffer.concat([header,shot,encode({...msg,bursts:[{owner:1,kind:'bullet',expires:20,r:3,count:1}]})]);
  assert.deepEqual(decodeSnapshot(nested,new TextDecoder()),{op:'full',bullets:[{id:101,owner:1,kind:'bullet',expires:20,r:3,x:1.25,y:2.5,vx:3.75,vy:4}],field:{fronts:expected}});
  const bad=Buffer.from(packet);bad.writeUInt32LE(9,5);
  assert.throws(()=>decodeSnapshot(bad,new TextDecoder()),/bad full front row/);
}
// Exact dense moving rows, including the unsigned immunity tick and nested aftershocks.
{
  const moving=Array.from({length:2200},(_,i)=>[100+i,Math.fround(i/7),Math.fround(-i/13),Math.fround(26-i/100),0,0xffffffff-i]);
  const prefix=Buffer.alloc(5+24*moving.length);prefix[0]=10;prefix.writeUInt32LE(moving.length,1);
  for(let i=0;i<moving.length;i++)for(let j=0;j<6;j++){
    const p=5+4*(j*moving.length+i);if(j===0||j===5)prefix.writeUInt32LE(moving[i][j],p);else prefix.writeFloatLE(moving[i][j],p);
  }
  const message={op:'delta',moving:[],bosses:[{id:99,kind:'teacher',hp:75,max_hp:100,phase:2,phases:4}]};
  const packet=Buffer.concat([prefix,encode(message)]);
  assert.deepEqual(decodeSnapshot(packet,new TextDecoder()),{...message,moving});
  const broken=Buffer.from(packet);broken.writeUInt32LE(100,9);
  assert.throws(()=>decodeSnapshot(broken,new TextDecoder()),/bad moving row/);
  broken.writeUInt32LE(0xffffffff,1);
  assert.throws(()=>decodeSnapshot(broken,new TextDecoder()),/bad moving count/);
}
async function connect(url,hello={v:8},queueLimit=Infinity){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  ws.packed=0;
  ws.onmessage=e=>{
    if(new Uint8Array(e.data)[0]===4){assert.ok(hello.lz4);ws.packed++;}
    let raw=snapshotBytes(e.data);
    const packet=raw;
    if(raw[0]===10){
      assert.ok(hello.binary_moving);ws.binaryMoving=(ws.binaryMoving||0)+1;
      const count=new DataView(raw.buffer,raw.byteOffset,raw.byteLength).getUint32(1,true);
      raw=raw.subarray(5+24*count);
    }
    if(raw[0]===7){
      assert.ok(hello.binary_aftershocks);ws.binaryAfter=(ws.binaryAfter||0)+1;
      const count=new DataView(raw.buffer,raw.byteOffset,raw.byteLength).getUint32(1,true);
      raw=raw.subarray(5+16*count);
    }
    if(raw[0]===9){
      assert.ok(hello.binary_full_fronts);ws.binaryFullFront=(ws.binaryFullFront||0)+1;
      const count=new DataView(raw.buffer,raw.byteOffset,raw.byteLength).getUint32(1,true);
      raw=raw.subarray(5+12*count);
    }
    if(raw[0]===5||raw[0]===6){assert.ok(hello.binary_shots);ws.binary=(ws.binary||0)+1;}
    if(raw[0]===6){assert.ok(hello.binary_front_rows);ws.binaryFront=(ws.binaryFront||0)+1;}
    if(raw[0]===8){assert.ok(hello.binary_full_shots);ws.binaryFull=(ws.binaryFull||0)+1;}
    queue.push(decodeSnapshot(packet,new TextDecoder()));
    if(queue.length>queueLimit)queue.splice(0,queue.length-queueLimit);
  };
  await once(ws,'open');
  const wait=async match=>{
    const deadline=Date.now()+4000;
    while(Date.now()<deadline){
      // A rejected select can arrive before the first matching snapshot.
      const index=queue.findIndex(match);
      if(index!==-1){
        const messages=queue.splice(0,index+1);
        const found=messages.pop();
        queue.unshift(...messages.filter(m=>m.op==='error'));
        return found;
      }
      await new Promise(r=>setTimeout(r,10));
    }
    console.error('waiting',ws.readyState,queue.slice(-4).map(m=>[m.op,m.code,m.tick,m.session,m.snapshot_id]));
    throw Error('Timed out: '+match);
  };
  ws.send(encode(hello));
  return {ws,wait,first:await wait(()=>true),
    send:(session,op,extra={})=>ws.send(encode({session,command:{op,...extra}}))};
}
async function deltas(url){
  const restore=require('../public/v2/snapshot.js');
  const full=await connect(url,{v:8,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true});
  const peer=await connect(url,{v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true});
  const pusher=await connect(url,{v:8,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true});
  try {
    full.send(1,'configure',{map:'campus',mode:'sandbox'});
    await peer.wait(s=>s.mode==='sandbox');
    full.send(1,'select',{class:'spammer'});
    peer.send(1,'select',{class:'autocomplete'});
    pusher.send(1,'select',{class:'pusher'});
    for(const c of [full,peer,pusher])c.send(1,'ready',{value:true});
    await full.wait(s=>s.players?.length===3 && s.players.every(p=>p.ready));
    full.send(1,'start');
    let base=await peer.wait(s=>s.phase==='practice');
    const hz=peer.first.hz;
    // Force recurring volleys above the binary threshold, mixed with missiles.
    for(const [talent,level] of [['spammer.shop.001',150],['spammer.wave.005',12]]){
      full.send(2,'level',{player:full.first.id,talent,level,prepare:true});
    }
    for(const talent of ['pusher.wave.013','pusher.wave.004','pusher.wave.006','pusher.wave.007',
        'pusher.boss.004',...Array(8).fill('pusher.wave.001')]){
      full.send(2,'grant',{player:pusher.first.id,talent});
    }
    let reference=await full.wait(s=>s.session===2 && s.players[2].levels['pusher.wave.001']===8);
    let retained=false,expired=false,tables=0,compared=0;
    const canonical=s=>({...s,field:{...s.field,aftershocks:s.field.aftershocks.map(a=>({...a,pos:a.pos.map(Math.fround)}))},bullets:s.bullets.map(b=>({...b,x:Math.fround(b.x),y:Math.fround(b.y),vx:Math.fround(b.vx),vy:Math.fround(b.vy)}))});
    let deltas=0,steps=0,refreshes=0,missile=false,linear=false;
    while(base.tick<280){
      if(steps%8===0){
        const cmd={seq:steps+1,dx:0,dy:0,angle:0,fire:true,reload:false,secondary:steps===0};
        full.send(2,'input',cmd);
        peer.send(2,'input',cmd);
        pusher.send(2,'input',{...cmd,angle:-Math.PI/2,secondary:false,fire:steps<16});
      }
      const msg=await peer.wait(s=>s.session===2 && s.snapshot_id>base.snapshot_id);
      // A watch receiver may skip publications. Keep a newer full frame
      // until the delta stream reaches its id instead of discarding it.
      if(reference.snapshot_id<msg.snapshot_id)
        reference=await full.wait(s=>s.snapshot_id>=msg.snapshot_id);
      if(msg.op==='delta'){
        assert.equal(restore(null,msg,hz),null);
        if(msg.field.front_table){
          assert.equal(restore(base,{...msg,field:{...msg.field,
            front_table:{...msg.field.front_table,paths:[]}}},hz),null);
        }
        deltas++;
      }else refreshes++;
      if(msg.op==='delta'){
        retained ||= base.field.aftershocks.some(a=>a.end>msg.tick) && !msg.field.aftershocks.length;
        expired ||= base.field.aftershocks.some(a=>a.end<=msg.tick);
      }
      base=restore(base,msg,hz);
      assert.ok(base);
      steps++;
      if(reference.snapshot_id!==msg.snapshot_id)continue;
      compared++;
      if(msg.field.front_table){
        tables++;
        assert.ok(base.field.fronts.length>=12);
      }
      missile ||= base.bullets.some(b=>b.kind==='missile');
      linear ||= base.bullets.some(b=>b.kind==='bullet');
      assert.deepEqual(canonical(base),canonical(reference));
    }
    assert.ok(base.diagnostics?.tick_p99_us>=base.diagnostics?.tick_p95_us);
    assert.ok(compared>50,'matched full and delta snapshots by id');
    assert.ok(tables>0,'compared a negotiated front table with the full frame');
    assert.ok(full.ws.binaryAfter>0&&peer.ws.binaryAfter>0,"full and delta aftershock columns used");
    assert.ok(full.ws.binaryFull>0&&peer.ws.binaryFull>0,"full shots used by full and delta peers");
    assert.ok(full.ws.binaryFullFront>0&&peer.ws.binaryFullFront>0,"full fronts used by full and delta peers");
    assert.ok(retained && expired,'delta retains stationary fields until their expiry tick');
    assert.ok(deltas>50 && refreshes>0 && missile && linear);assert.ok(peer.ws.packed>30);assert.ok(peer.ws.binary>0);assert.ok(peer.ws.binaryFront>0);assert.equal(full.ws.packed,0);
    // Rejoin a full-only peer with tag7 but without tag8 capability.
    // The first recovery frame must already be downgraded while shots fly.
    pusher.ws.close();
    await full.wait(s=>s.players[2].online===false);
    const old=await connect(url,{v:8,binary_aftershocks:true,token:pusher.first.token});
    try{
      const legacy=await old.wait(s=>s.op==='full'&&s.bullets.length>=32);
      assert.equal(legacy.players[2].online,true);
      assert.equal(old.ws.binaryFull,undefined);
      assert.equal(old.ws.binaryFullFront,undefined);
      let matching=legacy,modern=await full.wait(s=>s.snapshot_id>=legacy.snapshot_id);
      // A watch receiver may skip a publication. Find a matching actual ID.
      for(let attempts=0;attempts<10&&modern.snapshot_id!==matching.snapshot_id;attempts++){
        if(modern.snapshot_id>matching.snapshot_id)matching=await old.wait(s=>s.snapshot_id>=modern.snapshot_id);
        else modern=await full.wait(s=>s.snapshot_id>=matching.snapshot_id);
      }
      assert.equal(modern.snapshot_id,matching.snapshot_id);
      assert.deepEqual(canonical(modern),canonical(matching));
      const stopped=full.ws.binaryFull,stoppedFront=full.ws.binaryFullFront;
      await full.wait(s=>s.snapshot_id>modern.snapshot_id&&s.bullets.length>=32);
      assert.equal(full.ws.binaryFull,stopped,'legacy full-only peer downgrades tag8');
      assert.equal(full.ws.binaryFullFront,stoppedFront,'legacy full-only peer downgrades tag9');
    }finally{old.ws.close();}
    console.log('PASS full vs delta,',peer.ws.binary,'binary frames,',compared,'matching ids,',tables,'front tables,',deltas,'deltas,',refreshes,'keyframes, missiles and linear motion');
  }finally{peer.ws.close();full.ws.close();pusher.ws.close();}
}
async function contextDeltas(url){
  const restore=require('../public/v2/snapshot.js');
  const full=await connect(url);
  const peer=await connect(url,{v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true});
  try{
    full.send(1,'configure',{map:'campus',mode:'sandbox'});
    await peer.wait(s=>s.mode==='sandbox');
    full.send(1,'select',{class:'context'});
    peer.send(1,'select',{class:'spammer'});
    for(const c of [full,peer])c.send(1,'ready',{value:true});
    await full.wait(s=>s.players?.length===2&&s.players.every(p=>p.ready));
    full.send(1,'start');
    const start=await full.wait(s=>s.phase==='practice');
    full.send(start.session,'scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}});
    let ref=await full.wait(s=>s.session>start.session&&s.phase==='practice');
    const session=ref.session;
    let base=await peer.wait(s=>s.session===session&&s.op==='full');
    for(const [id,level] of [[4,1],[5,63],[15,1],[18,10],[27,1],[37,3],[38,1]]){
      full.send(session,'level',{player:full.first.id,talent:'context.wave.'+String(id).padStart(3,'0'),level,prepare:true});
    }
    let compared=0,inherited=0,trains=0,fullBytes=0,deltaBytes=0,refreshes=0;
    while(base.tick<144){
      const msg=await peer.wait(s=>s.session===session&&s.snapshot_id>base.snapshot_id);
      if(ref.snapshot_id<msg.snapshot_id)ref=await full.wait(s=>s.snapshot_id>=msg.snapshot_id);
      if(msg.op==='delta'&&msg.field.shape_runs){
        if(!compared)assert.equal(restore(base,{...msg,field:{...msg.field,shape_runs:[{xy:[1]}]}},64),null);
        if(msg.field.rings.some(r=>r.group&&!r.others)){
          inherited++;
          if(inherited===1)assert.equal(restore({...base,field:{...base.field,rings:[]}},msg,64),null);
        }
        if(msg.field.rings.some(r=>r.count>1))trains++;
        if(ref.snapshot_id===msg.snapshot_id){
          compared++;
          fullBytes+=encode(ref).length;
          deltaBytes+=encode(msg).length;
        }
      }else if(msg.op==='full')refreshes++;
      base=restore(base,msg,64);
      assert.ok(base);
      if(ref.snapshot_id===msg.snapshot_id)assert.deepEqual(base,ref);
    }
    const result={compared,inherited,trains,refreshes,fullBytes,deltaBytes};
    console.log('Context snapshot parity',result);
    assert.ok(compared>30&&inherited>0&&trains>0&&refreshes>0&&deltaBytes<fullBytes);
    fs.writeFileSync(join(out,'context-deltas.json'),JSON.stringify(result,null,2)+'\n');
  }finally{full.ws.close();peer.ws.close();}
}
async function mixedFrontFormats(url){
  const host=await connect(url,{v:8,delta:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_fronts:true});
  const old=await connect(url,{v:8,delta:true});
  const compact=await connect(url,{v:8,delta:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true});
  try {
    host.send(1,'configure',{map:'campus',mode:'sandbox'});
    await old.wait(s=>s.mode==='sandbox');
    host.send(1,'select',{class:'pusher'});
    old.send(1,'select',{class:'context'});
    compact.send(1,'select',{class:'compiler'});
    for(const c of [host,old,compact])c.send(1,'ready',{value:true});
    await host.wait(s=>s.players?.length===3 && s.players.every(p=>p.ready));
    host.send(1,'start');
    await host.wait(s=>s.phase==='practice');
    for(const talent of ['pusher.wave.013','pusher.wave.004','pusher.wave.006','pusher.wave.007','pusher.boss.004',
        ...Array(12).fill('pusher.wave.001')]){
      host.send(2,'grant',{player:host.first.id,talent});
    }
    await host.wait(s=>s.session===2 && s.players[0].levels['pusher.wave.001']===12);
    host.send(2,'input',{seq:1,dx:0,dy:0,angle:-Math.PI/2,fire:true,reload:false});
    const frame=await old.wait(s=>s.op==='delta'&&s.field.fronts.length>=12);
    assert.equal(frame.field.front_table,undefined);
    old.ws.close();
    const table=await host.wait(s=>s.op==='delta'&&s.tick>frame.tick&&s.field.front_table);
    assert.equal(table.players[1].online,false);
    assert.ok(table.field.front_table.rows.length>=12);
    assert.equal(host.ws.binaryFront,undefined);
    compact.ws.close();
    const packed=await host.wait(s=>s.op==='delta'&&s.tick>table.tick&&s.field.front_table&&s.players[2].online===false);
    assert.ok(packed.field.front_table.rows.length>=12);
    assert.ok(host.ws.binaryFront>0);
    await host.wait(s=>s.field?.aftershocks?.length>=12&&host.ws.binaryAfter>0);
    host.send(2,'input',{seq:2,dx:0,dy:0,angle:-Math.PI/2,fire:true,reload:false});
    await host.wait(s=>s.op==='full'&&s.field.fronts.length>=12&&host.ws.binaryFullFront>0);
    // A full-only legacy reconnect must be negotiated before its very
    // first full packet, including existing active aftershocks.
    const rejoined=await connect(url,{v:8,token:old.first.token});
    try{
      const recovery=await rejoined.wait(s=>s.op==='full'&&s.field.aftershocks.length>=12&&s.field.fronts.length>=12);
      assert.equal(recovery.players[1].online,true);
      assert.equal(rejoined.ws.binaryAfter,undefined);
      assert.equal(rejoined.ws.binaryFullFront,undefined);
    }finally{rejoined.ws.close();}
    console.log('PASS raw, compact JSON and binary front/aftershock tables with legacy reconnect');
  }finally{host.ws.close();old.ws.close();compact.ws.close();}
}
async function network(url){
  const wrong=await connect(url,{v:7});
  assert.equal(wrong.first.code,'version');
  const team=await Promise.all(Array.from({length:8},()=>connect(url)));
  team.sort((a,b)=>a.first.id-b.first.id);
  const [host,guest]=team;
  guest.send(1,'configure',{map:'twin',mode:'drill'});
  await guest.wait(m=>m.code==='host_only');
  const full=await connect(url);
  assert.equal(full.first.code,'full');
  for(const client of team)client.send(1,'select',{class:'spammer'});
  const selected=await host.wait(s=>s.players?.length===8 && s.players.some(p=>p.class===0));
  assert.equal(selected.players.filter(p=>p.class===0).length,1);
  const winner=selected.players.find(p=>p.class===0).id;
  let index=1;
  for(const c of team){
    if(c.first.id!==winner){
      await c.wait(m=>m.code==='occupied');
      c.send(1,'select',{class:c.first.classes[index++]});
    }
    c.send(1,'ready',{value:true});
  }
  const assigned=await host.wait(s=>s.players?.every(p=>p.ready));
  const hostClass=assigned.players.find(p=>p.id===host.first.id).class;
  const guestClass=assigned.players.find(p=>p.id===guest.first.id).class;
  host.send(1,'release');
  await host.wait(s=>s.players?.find(p=>p.id===host.first.id).class===null);
  host.send(1,'ready',{value:true});
  await host.wait(s=>s.code==='select_class');
  host.send(1,'start');
  await host.wait(s=>s.code==='not_ready');
  guest.send(1,'select',{class:guest.first.classes[hostClass]});
  await host.wait(s=>s.players?.find(p=>p.id===guest.first.id).class===hostClass);
  host.send(1,'select',{class:host.first.classes[guestClass]});
  host.send(1,'ready',{value:true});guest.send(1,'ready',{value:true});
  const exchanged=await host.wait(s=>s.players?.length===8&&s.players.every(p=>p.ready&&p.online));
  assert.equal(exchanged.players.find(p=>p.id===host.first.id).class,guestClass);
  assert.equal(exchanged.players.find(p=>p.id===guest.first.id).class,hostClass);
  assert.deepEqual(exchanged.players.map(p=>p.id),assigned.players.map(p=>p.id));
  guest.send(1,'start');
  await guest.wait(m=>m.code==='host_only');
  host.send(1,'start');
  await Promise.all(team.map(c=>c.wait(s=>s.phase==='practice' && s.threats.length===8)));
  host.send(2,'pause',{value:true});
  await host.wait(m=>m.code==='solo_only');
  host.send(2,'sandbox',{action:'heal'});
  await host.wait(m=>m.code==='not_sandbox');
  guest.send(2,'input',{seq:1,dx:1,dy:0,angle:0,fire:false,reload:false,damage:10000});
  await guest.wait(s=>s.code==='invalid_command');
  guest.ws.close();
  await host.wait(s=>s.players?.some(p=>!p.online));
  const resumed=await connect(url,{v:8,token:guest.first.token});
  assert.equal(resumed.first.id,guest.first.id);
  const live=await resumed.wait(s=>s.phase==='practice');
  assert.equal(live.players.length,8);
  assert.ok(live.players.every(p=>p.online));
  host.send(2,'restart',{confirm:true});
  await host.wait(s=>s.session===3);
  // A retry fenced to the old room generation must never restart twice.
  host.send(2,'restart',{confirm:true});
  await host.wait(s=>s.code==='stale_session');
  host.send(2,'lobby',{confirm:true});
  await host.wait(s=>s.code==='stale_session');
  host.send(3,'lobby',{confirm:true});
  await resumed.wait(s=>s.session===4 && s.phase==='lobby');
  for(const c of [...team,resumed])c.ws.close();
  console.log('PASS 8 peers, unique classes, host permissions, resume, stale session, restart and lobby');
}
async function onlineMeasurementWindows(url){
  const browser=await chromium.launch({headless:true,executablePath:process.env.SESSION_CHROMIUM||undefined,
    args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
  const page=await browser.newPage({viewport:{width:960,height:620},acceptDownloads:true});
  const peers=[];let resumed,before,gap,after,ids,stage='setup';
  try{
    const bench=new URL(url);bench.searchParams.set('bench','1');
    // This is an actual connection-window test, not a graphics benchmark.
    // Use the supported low profile and an empty authoritative sandbox so
    // an unattended party cannot lose the campaign before the reconnection.
    bench.searchParams.set('canvas','1');
    await page.addInitScript(()=>{localStorage.setItem('v2.quality','low');localStorage.setItem('v2.sceneScale','0.7');localStorage.setItem('v2.fpsLimit','20');});
    await page.goto(bench.href);
    await page.waitForFunction(()=>me?.id===1);
    await page.locator('.slot').nth(0).click();
    await page.waitForFunction(()=>me.class===0);
    await page.selectOption('#modeChoice','sandbox');
    for(let i=1;i<8;i++){
      const peer=await connect(url);peers.push(peer);
      peer.send(1,'select',{class:peer.first.classes[i]});
      peer.send(1,'ready',{value:true});
    }
    await page.click('#ready');
    await page.waitForFunction(()=>state.players.length===8&&state.players.every(p=>p.online&&p.ready));
    ids=await page.evaluate(()=>state.players.map(p=>p.id));
    await page.evaluate(()=>{
      window.onlineWindowStart=null;
      const previous=update;
      update=function(next){
        previous(next);
        if(!window.onlineWindowStart&&next.phase==='practice'&&next.mode==='sandbox'&&me?.id===next.host){
          window.onlineWindowStart={session:next.session,tick:next.tick};
          command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1,stationary:true}});
        }
      };
    });
    await page.click('#start');
    await page.waitForFunction(()=>window.onlineWindowStart&&state.session===window.onlineWindowStart.session+1&&state.phase==='practice'&&state.enemies.length===0,null,{polling:100,timeout:30000});
    const generation=await page.evaluate(()=>state.session);
    const sample=async(online,min,after=0)=>{
      const h=await page.waitForFunction(([online,min,after,generation])=>historySeconds.find(s=>s.at>after&&s.session===generation&&s.phase==='practice'&&
        s.visible&&s.players===8&&s.onlinePlayers===online&&s.onlineMin===min&&s.socketOpen&&s.socketContinuous),
        [online,min,after,generation],{polling:100,timeout:30000});
      try{return await h.jsonValue();}finally{await h.dispose();}
    };
    stage='before';before=await sample(8,8);
    const guest=peers[0];guest.ws.close();
    await page.waitForFunction(id=>state.players.length===8&&state.players.find(p=>p.id===id)?.online===false,guest.first.id);
    // Deliberately keep this exact slot offline until a real observer has
    // measured a window with seven connected peers, not seven slots.
    stage='offline';gap=await sample(7,7,before.at);
    resumed=await connect(url,{v:8,token:guest.first.token});
    assert.equal(resumed.first.id,guest.first.id);
    stage='resumed';after=await sample(8,8,gap.at);
    assert.deepEqual(await page.evaluate(()=>state.players.map(p=>p.id)),ids);
    const downloaded=page.waitForEvent('download');
    await page.evaluate(()=>exportStats());
    const file=await downloaded;
    const report=JSON.parse(fs.readFileSync(await file.path(),'utf8'));
    for(const row of [before,gap,after])assert.ok(report.benchLog.some(s=>s.at===row.at&&s.onlinePlayers===row.onlinePlayers&&s.onlineMin===row.onlineMin));
    fs.writeFileSync(join(out,'online-window-witness.json'),JSON.stringify({ids,before,gap,after},null,2)+'\n');
    console.log('PASS exported online evidence 8 -> 7 -> 8 with eight unchanged slots');
  }catch(error){
    let diagnostic;
    try{diagnostic=await page.evaluate(()=>({tick:state?.tick,session:state?.session,phase:state?.phase,players:state?.players.map(p=>({id:p.id,online:p.online,hp:p.hp})),ready:ws?.readyState,visibility:document.visibilityState,onlineMin:measuredOnlineMin,continuous:measuredSocketContinuous,history:historySeconds.slice(-30)}));}catch(e){diagnostic={error:String(e)};}
    fs.writeFileSync(join(out,'online-window-failure.json'),JSON.stringify({error:String(error),stage,ids,before,gap,after,resumedId:resumed?.first.id,diagnostic},null,2)+'\n');
    throw error;
  }finally{
    for(const peer of [...peers,...(resumed?[resumed]:[])])peer.ws.close();
    await browser.close();
  }
}
// Compare actual packet-driven HUD work against the previous synchronous
// paint policy on the same shipped client and the same eight-player scene.
// Only one client renders here; the other seven are real network peers.
async function hudPerformanceABBA(url){
  const browser=await chromium.launch({headless:true,executablePath:process.env.SESSION_CHROMIUM||undefined,
    args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
  const page=await browser.newPage({viewport:{width:1920,height:1080}});
  const peers=[],errors=[],rows=[];
  try{
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto(url+'?bench');
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state?.mode==='sandbox');
    await page.locator('.slot').nth(0).click();
    await page.waitForFunction(()=>me.class===0);
    for(let i=1;i<8;i++){
      // This observer needs only recent full snapshots, not a growing archive.
      const peer=await connect(url,{v:8},16);peers.push(peer);
      peer.send(1,'select',{class:peer.first.classes[i]});
      peer.send(1,'ready',{value:true});
    }
    await page.click('#ready');
    await page.waitForFunction(()=>state.players.length===8&&state.players.every(p=>p.online&&p.ready));
    await page.selectOption('#quality','high');
    await page.click('#start');
    await page.waitForFunction(()=>state?.phase==='practice'&&me.online&&G.render.mode==='webgl2');
    await page.evaluate(()=>{
      const previousUpdate=update,previousPaint=paintHud;
      window.hudABBA={sync:false,packets:0,paints:0};
      update=function(next){
        hudABBA.packets++;
        previousUpdate(next);
        if(hudABBA.sync)flushHud();
      };
      paintHud=function(){hudABBA.paints++;return previousPaint();};
    });
    for(const [label,synchronous] of [['1-sync',true],['2-coalesced',false],['3-coalesced',false],['4-sync',true]]){
      const session=await page.evaluate(sync=>{
        hudABBA.sync=sync;
        const next=state.session+1;
        command('scenario',{case:{map:'campus',seed:211,count:128,wave:20,difficulty:1,enemy:'reptiloid',hp:10000,stationary:true}});
        return next;
      },synchronous);
      try{
        await page.waitForFunction(session=>state.session===session&&state.players.length===8&&state.players.every(p=>p.online)&&
          state.phase==='practice'&&state.enemies.length===128&&state.tick>=128,session,{timeout:90000,polling:100});
      }catch(error){
        const diagnostic=await page.evaluate(()=>({session:state?.session,tick:state?.tick,phase:state?.phase,
          players:state?.players.map(p=>[p.id,p.online]),enemies:state?.enemies.length,readyState:ws?.readyState,
          status:document.getElementById('status').textContent,resumes,recent:historySeconds.slice(-3)}));
        fs.writeFileSync(join(out,'hud-abba-failure.json'),JSON.stringify({label,expectedSession:session,diagnostic,
          peers:peers.map(p=>p.ws.readyState),errors},null,2)+'\n');
        throw error;
      }
      const start=await page.evaluate(()=>{
        hudABBA.packets=hudABBA.paints=0;
        return {at:Date.now(),tick:state.tick,session:state.session,ids:state.players.map(p=>p.id),renderer:G.render.mode,
          viewport:[innerWidth,innerHeight],quality:$('quality').value,scale:G.render.renderScale,
          enemies:state.enemies.map(e=>[e.id,e.art,e.x,e.y,e.max_hp])};
      });
      // Fixed server-tick span; export actual elapsed time and full sampled
      // windows rather than pretending the software GPU is a target PC.
      await page.waitForFunction(t=>state.tick>=t+768,start.tick,{timeout:60000,polling:100});
      const row=await page.evaluate(({start,label,synchronous})=>{
        const windows=benchLog.filter(s=>s.session===start.session&&s.at>start.at+1000&&s.phase==='practice'&&
          s.visible&&s.onlinePlayers===8&&s.onlineMin===8&&s.socketOpen&&s.socketContinuous);
        return {label,synchronous,start,end:{tick:state.tick,at:Date.now(),session:state.session,connected:state.players.filter(p=>p.online).length,
          enemies:state.enemies.length,resumes},packets:hudABBA.packets,paints:hudABBA.paints,windows};
      },{start,label,synchronous});
      assert.equal(row.end.session,start.session);
      assert.equal(row.end.connected,8);
      assert.equal(row.end.resumes,0);
      assert.equal(row.end.enemies,128);
      assert.ok(row.packets>0&&row.paints>0&&row.windows.length>=5,label);
      if(synchronous)assert.ok(row.paints>=row.packets,label);
      else assert.ok(row.paints<=row.packets,label);
      rows.push(row);
      for(const peer of peers)await peer.wait(s=>s.session===session&&s.phase==='practice'&&s.tick>=row.end.tick-64);
      assert.deepEqual(start.ids,rows[0].start.ids);
      assert.deepEqual(start.enemies,rows[0].start.enemies);
      fs.writeFileSync(join(out,'hud-performance-abba.json'),JSON.stringify({browser:browser.version(),headless:true,rows},null,2)+'\n');
    }
    assert.deepEqual(errors,[]);
    console.log('PASS actual eight-slot HUD ABBA at High 1080p software render');
  }finally{
    for(const peer of peers)peer.ws.close();
    await browser.close();
  }
}
async function eightPages(url,separate=false,shaped=null){
  const density=shaped?Number(process.env.SESSION_SHAPED_TARGETS||0):0;
  const active=!!shaped&&process.env.SESSION_SHAPED_ACTIVE==='1';
  assert.ok(Number.isInteger(density)&&density>=0&&density<=1000);
  assert.ok(!active||density>0,'active shaped test needs targets');
  const groups=separate?8:Number(process.env.SESSION_CONTEXT_GROUPS||1);
  assert.ok([1,2,4,8].includes(groups));
  const browsers=[];
  let closing=false;
  const launch=async()=>{
    const b=await chromium.launch({headless:true,executablePath:process.env.SESSION_CHROMIUM||undefined,
      args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
    browsers.push(b);
    return b;
  };
  const errors=[];
  try {
    for(let i=0;i<groups;i++)await launch();
    const viewport=process.env.SESSION_ECO_CLIENTS==='1'?{width:960,height:620}:{width:1100,height:720};
    // Limit raster work on shared software-only runners. Retain all eight
    // real WebGL contexts, render passes, sockets and input streams.
    const deviceScaleFactor=process.env.SESSION_ECO_CLIENTS==='1'?0.75:1;
    const pages=await Promise.all(Array.from({length:8},(_,i)=>browsers[i%browsers.length].newPage({viewport,deviceScaleFactor})));
    const dropped=Array(8).fill(0);
    const ready={polling:200,timeout:90000};
    // Load the eight atlases before starting the timed training. Avoid
    // saturating a shared software GPU with eight simultaneous uploads.
    for(const [i,page] of pages.entries()){
      page.on('pageerror',e=>{errors.push(e.message);console.error(i,e.stack);});
      page.on('console',msg=>{if(msg.type()==='warning'&&/WebGL2|Snapshot/.test(msg.text()))console.warn(i,msg.text());});
      page.on('websocket',socket=>socket.on('close',()=>{if(!closing)console.log('WebSocket closed',i,++dropped[i]);}));
      await page.goto(url);
      if(density && i===0){
        await page.selectOption('#modeChoice','sandbox');
        await page.waitForFunction(()=>state?.mode==='sandbox');
      }
      await page.locator('.slot').nth(i).click();
      await page.waitForFunction(id=>me.class===id,i);
      await page.selectOption('#quality',['high','medium','low'][i%3]);
      if(process.env.SESSION_ECO_CLIENTS==='1'){
        await page.click('#display summary');
        await page.selectOption('#fpsLimit','10');
        await page.selectOption('#sceneScale','0.5');
        await page.keyboard.press('Escape');
        assert.equal(await page.evaluate(()=>G.render.renderScale),0.5);
      }
      await page.click('#ready');
      await page.waitForFunction(()=>me.ready);
      assert.equal(await page.evaluate(()=>G.render.mode),'webgl2','WebGL2 client '+i);
    }
    await Promise.all(pages.map(page=>page.waitForFunction(()=>state.players.length===8&&state.players.every(p=>p.ready&&p.online))));
    const host=pages[(await Promise.all(pages.map(p=>p.isVisible('#start')))).indexOf(true)];
    console.log('Ready:',browsers.length,'processes, eight clients with WebGL2');
    // Arm the eight independent observers before the real Start click.
    // On a software renderer the click can return much later than the
    // authoritative phase change; do not make every client wait on that.
    const entered=Promise.all(pages.map(async(page,i)=>{
      try{
        await page.waitForFunction(role=>state?.phase==='practice' && state.players.length===8 &&
          me?.class===role && me.online && G.render.inst>0,i,ready);
        await page.keyboard.down('KeyA');
        await page.waitForFunction(role=>me?.class===role&&me.ack>0,i,ready);
        await page.keyboard.up('KeyA');
      }catch(err){
        console.error('Client',i,await page.evaluate(()=>({phase:state?.phase,tick:state?.tick,players:state?.players.length,
          status:document.getElementById('status').textContent,mode:G.render.mode,instances:G.render.inst})));
        throw err;
      }
    }));
    const startRoom=async()=>{
      try{
        await host.locator('#start').click({noWaitAfter:true,timeout:15000});
      }catch(err){
        if(err.name!=='TimeoutError')throw err;
        const started=await host.evaluate(()=>state?.phase==='practice'&&state.players.length===8);
        if(!started)throw err;
        console.warn('Start click dispatched; room already in practice despite navigation timeout');
      }
    };
    try{
      await Promise.all([entered,startRoom()]);
    }catch(error){
      const reports=await Promise.allSettled(pages.map(page=>page.evaluate(()=>({
        session:state?.session,phase:state?.phase,tick:state?.tick,role:me?.class,id:me?.id,
        ack:me?.ack,online:state?.players.map(p=>[p.id,p.online]),readyState:ws?.readyState,
        resumes,status:document.querySelector('#status').textContent,mode:G.render.mode,
        instances:G.render.inst,recent:historySeconds.slice(-2)
      }))));
      fs.writeFileSync(join(out,'eight-start-failure.json'),JSON.stringify({dropped,reports},null,2)+'\n');
      throw error;
    }
    let liveSession=await host.evaluate(()=>state.session);
    if(density){
      await host.evaluate(([count,active])=>command('scenario',{case:{
        map:'campus',seed:211,count,wave:active?34:20,difficulty:active?0:1,enemy:active?'acsource':'reptiloid',
        ...(active&&{point:[1840,1510]}),hp:10000,stationary:!active,
      }}),[density,active]);
      const old=liveSession;
      await Promise.all(pages.map(page=>page.waitForFunction(([session,expected])=>
        state?.session!==session&&state?.phase==='practice'&&state.enemies.length===expected,
      [old,density],ready)));
      liveSession=await host.evaluate(()=>state.session);
    }
    let battle=null;
    if(active){
      // Keep the fight alive for measurements. These are existing sandbox
      // tools, not changes to game balance or production network behavior.
      await host.evaluate(()=>{
        const sustain=()=>{
          command('sandbox',{action:'heal'});
          command('sandbox',{action:'barrier'});
        };
        sustain();
        window.sustainBattle=setInterval(sustain,650);
      });
      // Use normal input streams, not a series of lab damage commands.
      const presses=await Promise.all(pages.map(page=>page.evaluate(()=>{
        // Snap aim at the actual test formation so the normal fire path has a target.
        const target=state.enemies[0];
        angle=Math.atan2(target.y-me.y,target.x-me.x);
        fire=true;
        input();
        return seq;
      })));
      battle=await Promise.all(pages.map(async(page,i)=>{
        const inspect=([session,press])=>{
          if(state.session!==session||state.paused||state.phase!=='practice')return false;
          const hostile=state.bullets.filter(b=>b.kind==='hostile').length;
          const friendly=state.bullets.length-hostile;
          if(hostile<8||me.ack<press)return false;
          return {tick:state.tick,hostile,friendly,ack:me.ack,alive:state.players.filter(p=>p.hp>0).length,
            enemy:state.enemies.slice(0,8).map(e=>[e.id,e.x,e.y])};
        };
        let witness;
        try{
          witness=await page.waitForFunction(inspect,[liveSession,presses[i]],ready);
        }catch(error){
          console.error('active witness missing',i,await page.evaluate(()=>({
            tick:state?.tick,phase:state?.phase,hp:me?.hp,ack:me?.ack,seq,paused:state?.paused,
            bullets:state?.bullets.slice(0,8).map(b=>b.kind),
            enemies:state?.enemies.length,diagnostics:state?.diagnostics
          })));
          throw error;
        }
        const first=await witness.jsonValue();
        await witness.dispose();
        const moved=await page.waitForFunction(({first,liveSession})=>state.session===liveSession&&
          state.enemies.some(e=>first.enemy.some(([id,x,y])=>e.id===id&&Math.hypot(e.x-x,e.y-y)>4)),
        {first,liveSession},ready);
        await moved.dispose();
        return first;
      }));
    }
    if(separate || process.env.SESSION_ECO_CLIENTS==='1'){
      await Promise.all(pages.map(async page=>{
        await page.keyboard.press('F3');
        await page.waitForFunction(()=>state?.diagnostics&&historySeconds.some(s=>s.server&&s.packed),null,ready);
      }));
      await host.waitForTimeout(5000);
      // Capture the active slot and its session history atomically.
      const clients=await Promise.all(pages.map(async(p,i)=>{
        let sample;
        try{
          sample=await p.waitForFunction(([role,session,expected,start])=>{
          if(me?.class!==role||!me.online||state?.session!==session||ws.readyState!==WebSocket.OPEN)return false;
          if(start>0&&state.phase!=='practice')throw new Error('active sandbox ended before reconnect');
          const samples=historySeconds.filter(row=>row.server&&row.enemies>=expected&&row.tick>=start&&
            (!start||row.phase==='practice'&&row.bullets>=8));
          return samples.length>=(start?3:1)&&samples.some(s=>s.packed&&s.fps>0&&s.players===8&&s.onlinePlayers===8&&s.onlineMin===8&&s.socketOpen&&s.socketContinuous)
            ? {role:me.class,mode:G.render.mode,resumes,samples}:false;
          },[i,liveSession,active?Math.floor(density*0.8):density,battle?.[i].tick??0],ready);
        }catch(error){
          console.error('Client sample missing',i,await p.evaluate(()=>({
            role:me?.class,online:me?.online,session:state?.session,phase:state?.phase,tick:state?.tick,
            socket:ws?.readyState,hidden:document.hidden,mode:G.render.mode,
            players:state?.players.length,enemies:state?.enemies.length,drop:resumes,
            recent:historySeconds.slice(-6).map(({tick,phase,players,enemies,bullets,visible,fps,packed,received,server})=>
              ({tick,phase,players,enemies,bullets,visible,fps,packed,received,server:!!server}))
          })));
          throw error;
        }
        try{return await sample.jsonValue();}finally{await sample.dispose();}
      }));
      for(const client of clients){
        assert.ok(client.samples.length&&client.samples.some(s=>s.packed&&s.fps>0&&s.players===8&&s.onlinePlayers===8&&s.onlineMin===8&&s.socketOpen&&s.socketContinuous));
      }
      fs.writeFileSync(join(out,separate?'eight-processes.json':'eight-contexts.json'),JSON.stringify({
        chromium:browsers[0].version(),processes:browsers.length,software:true,
        eco:process.env.SESSION_ECO_CLIENTS==='1',viewport,deviceScaleFactor,disconnectsBeforeRestart:dropped,clients,
        ...(battle&&{battle:{enemy:'acsource',wave:34,difficulty:0,density,healAndBarrierEveryMs:650,witnesses:battle}})},null,2)+'\n');
    }
    if(shaped){
      const ids=await Promise.all(pages.map(page=>page.evaluate(()=>({
        id:me.id,role:me.class,tick:state.tick,session:state.session,resumes
      }))));
      assert.equal(new Set(ids.map(p=>p.id)).size,8);
      const baseline=dropped.slice();
      const cut=shaped.disconnect();
      assert.ok(cut>=8);
      const started=performance.now();
      const recovered=await Promise.all(pages.map(async(page,i)=>{
        const handle=await page.waitForFunction(before=>me?.id===before.id &&
          me.class===before.role&&resumes>before.resumes&&ws.readyState===WebSocket.OPEN&&
          state?.session===before.session&&state.phase==='practice'&&
          state.tick>before.tick&&state.players.length===8&&state.players.every(p=>p.online),
        ids[i],ready);
        await handle.dispose();
        assert.equal(dropped[i],baseline[i]+1);
        return {id:ids[i].id,role:i,elapsedMs:Math.round(performance.now()-started)};
      }));
      fs.writeFileSync(join(out,'shaped-resume.json'),JSON.stringify({
        closedConnections:cut,recovered,disconnectsBeforeCut:baseline,disconnectsAfterCut:dropped
      },null,2)+'\n');
    }
    try{
      await host.waitForFunction(session=>me && state?.session===session && me.id===state.host &&
        ws.readyState===WebSocket.OPEN && state.players.length===8 &&
        state.players.every(p=>p.online),liveSession,ready);
    }catch(error){
      const reports=await Promise.allSettled(pages.map(page=>page.evaluate(()=>({
        session:state?.session,phase:state?.phase,tick:state?.tick,role:me?.class,id:me?.id,
        host:state?.host,online:state?.players.map(p=>[p.id,p.online]),
        readyState:ws?.readyState,resumes,status:document.querySelector('#status').textContent,
        recent:historySeconds.slice(-6).map(s=>({tick:s.tick,fps:s.fps,queue:s.queue,gap:s.activeGapMs,server:s.server}))
      }))));
      const details={stage:'pre-restart',expected:liveSession,dropped,reports};
      fs.writeFileSync(join(out,'eight-restart-failure.json'),JSON.stringify(details,null,2)+'\n');
      console.error('Eight-client pre-restart state:',JSON.stringify(details));
      throw error;
    }
    if(active)await host.evaluate(()=>clearInterval(window.sustainBattle));
    // Capture the actual applied practice snapshot in each client before
    // dispatching restart. The UI click may block on a shared software GPU
    // long enough for an unattended training round to end. Polling only
    // afterwards can miss an otherwise valid practice transition.
    await Promise.all(pages.map((page,role)=>page.evaluate(([session,role])=>{
      const original=update;
      window.restartWitness=null;
      update=function(next){
        original(next);
        if(state?.session===session&&state.phase==='practice'&&me?.class===role&&
          state.players.length===8&&state.players.every(p=>p.online)){
          window.restartWitness={session:state.session,tick:state.tick,phase:state.phase,
            role:me.class,id:me.id,online:state.players.map(p=>[p.id,p.online])};
          update=original;
        }
      };
    },[liveSession+1,role])));
    if(process.env.SESSION_DROP_RESTART_ONCE==='1'){
      await host.evaluate(()=>{
        const original=WebSocket.prototype.send;
        const decode=new TextDecoder();
        window.droppedRestartOnce=false;
        WebSocket.prototype.send=function(data){
          const packet=data instanceof Uint8Array?JSON.parse(decode.decode(data)):null;
          if(packet?.command?.op==='restart'){
            WebSocket.prototype.send=original;
            window.droppedRestartOnce=true;
            this.close();
            return;
          }
          return original.call(this,data);
        };
      });
    }
    host.on('dialog',d=>d.accept());
    await host.click('#restart');
    try{
      const changed=session=>!!me && state?.session===session+1;
      const observe=options=>host.waitForFunction(changed,liveSession,options);
      let acknowledged;
      try{
        acknowledged=await observe({...ready,timeout:process.env.SESSION_DROP_RESTART_ONCE==='1'?3000:10000});
      }catch(error){
        if(error.name!=='TimeoutError')throw error;
        // A software-runner stall can close the socket between the UI's
        // confirmation and send. Wait for the original host to reconnect.
        // Never rebuild the command with a newer room generation.
        const eligible=await host.waitForFunction(session=>me && state &&
          (state.session!==session || (me.id===state.host && me.online &&
            ws.readyState===WebSocket.OPEN && state.players.every(p=>p.online))),liveSession,ready);
        await eligible.dispose();
        const retried=await host.evaluate(session=>{
          if(!state||state.session!==session||me?.id!==state.host||ws.readyState!==WebSocket.OPEN)return false;
          send({session,command:{op:'restart',confirm:true}});
          return true;
        },liveSession);
        console.log('Eight-client restart acknowledgement missing; old-generation retry:',retried);
        acknowledged=await observe(ready);
      }
      await acknowledged.dispose();
      if(process.env.SESSION_DROP_RESTART_ONCE==='1'){
        assert.equal(await host.evaluate(()=>window.droppedRestartOnce),true);
      }
      const witnesses=await Promise.all(pages.map(async(page,i)=>{
        const handle=await page.waitForFunction(([role,session])=>
          window.restartWitness?.session===session&&window.restartWitness.role===role&&
          state?.session===session&&me?.class===role&&me.online&&
          ws.readyState===WebSocket.OPEN&&state.players.length===8&&
          state.players.every(p=>p.online)?window.restartWitness:false,[i,liveSession+1],ready);
        try{return await handle.jsonValue();}finally{await handle.dispose();}
      }));
      assert.equal(new Set(witnesses.map(w=>w.id)).size,8);
      fs.writeFileSync(join(out,'eight-restart-witness.json'),JSON.stringify(witnesses,null,2)+'\n');
    }catch(error){
      // A software renderer stall, a rejected restart and a reconnect
      // failure look alike without a snapshot from each independent client.
      const reports=await Promise.allSettled(pages.map(page=>page.evaluate(()=>({
        session:state?.session,phase:state?.phase,tick:state?.tick,role:me?.class,id:me?.id,
        host:state?.host,online:state?.players.map(p=>[p.id,p.online]),
        readyState:ws?.readyState,resumes,status:document.querySelector('#status').textContent,
        restartWitness:window.restartWitness,
        recent:historySeconds.slice(-2).map(s=>({tick:s.tick,fps:s.fps,queue:s.queue,gap:s.activeGapMs})),
      }))));
      const details={expected:liveSession+1,dropped,reports};
      fs.writeFileSync(join(out,'eight-restart-failure.json'),JSON.stringify(details,null,2)+'\n');
      console.error('Eight-client restart state:',JSON.stringify(details));
      throw error;
    }
    assert.deepEqual(errors,[]);
    console.log('PASS 8 pages in',browsers.length,'headless Chromium processes, all classes, mixed presets, restart');
  }finally{closing=true;await Promise.all(browsers.map(b=>b.close()));}
}
async function mixedSession(url){
  const team=await Promise.all(Array.from({length:8},()=>connect(url)));
  team.sort((a,b)=>a.first.id-b.first.id);
  const [host,guest]=team;
  assert.equal(new Set(host.first.playable.map(c=>c.id)).size,1044);
  const ids=['spammer.wave.040','autocomplete.wave.001','context.wave.001','orchestrator.wave.001',
    'compiler.wave.001','deployer.wave.035','pusher.wave.015','patcher.boss.003'];
  try{
    host.send(1,'configure',{map:'campus',mode:'sandbox'});
    await host.wait(s=>s.mode==='sandbox');
    team.forEach((c,i)=>{
      c.send(1,'select',{class:c.first.classes[i]});
      c.send(1,'ready',{value:true});
    });
    await host.wait(s=>s.players?.length===8 && s.players.every(p=>p.ready));
    host.send(1,'start');
    await host.wait(s=>s.phase==='practice');
    guest.send(2,'grant',{player:guest.first.id,talent:ids[1]});
    await guest.wait(s=>s.code==='host_only');
    host.send(2,'grant',{player:host.first.id,talent:ids[1]});
    await host.wait(s=>s.code==='ineligible');
    host.send(2,'grant',{player:guest.first.id,talent:'autocomplete.wave.020'});
    await host.wait(s=>s.code==='ineligible');
    host.send(2,'grant',{player:guest.first.id,talent:'autocomplete.wave.019'});
    team.forEach((c,i)=>host.send(2,'grant',{player:c.first.id,talent:ids[i]}));
    await host.wait(s=>s.players?.every((p,i)=>p.levels[ids[i]]===1));
    for(let seq=1;seq<=14;seq++){
      team.forEach((c,i)=>c.send(2,'input',{seq,dx:0,dy:0,angle:-Math.PI/2,fire:true,
        secondary:seq===1,reload:false,cursor:120,action:i===3 && seq===1?'profile':null}));
      await new Promise(r=>setTimeout(r,60));
    }
    const result=await host.wait(s=>s.players?.every(p=>p.ack===14));
    assert.equal(result.field.units.filter(u=>u.until>0).length,8);
    assert.ok(result.field.units.some(u=>u.turret && u.barrels===5));
    assert.ok(result.field.units.some(u=>u.profile===1));
    assert.equal(result.field.drones.length,2);
    assert.ok(result.field.pull && result.players[7].ammo<30);
    guest.ws.close();
    await host.wait(s=>s.players?.some(p=>!p.online));
    const resumed=await connect(url,{v:8,delta:true,token:guest.first.token});
    team[1]=resumed;
    const session=await resumed.wait(s=>s.phase==='practice');
    assert.equal(session.players[1].levels[ids[1]],1);
    host.send(2,'sandbox',{action:'reset'});
    const fresh=await resumed.wait(s=>s.session===3);
    assert.ok(fresh.players.every(p=>Object.keys(p.levels).length===0));
    assert.equal(fresh.field.units.length,0);
    console.log('PASS 8 active classes, grant checks, simultaneous abilities, resume and clean reset');
  }finally{for(const peer of team)peer.ws.close();}
}
async function specialists(url){
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,headless:true,args:['--enable-unsafe-swiftshader']});
  const errors=[];
  try {
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)});
    page.on('response',r=>{if(r.status()>=400)errors.push(r.url())});
    page.on('dialog',d=>d.accept());
    page.setDefaultTimeout(7500);
    await page.goto(url);
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state.mode==='sandbox');
    for(let i=0;i<8;i++){
      await page.locator('.slot').nth(i).click();
      await page.waitForFunction(i=>me.class===i,i);
      await page.click('#ready');
      await page.click('#start');
      await page.waitForFunction(()=>state.phase==='practice' && state.tick>1 && G.render.inst>0);
      await page.keyboard.press('F2');
      await page.waitForSelector('#talent');
      const wanted=['spammer.wave.028','autocomplete.wave.019','context.wave.001','orchestrator.wave.001','compiler.wave.001','deployer.wave.035','pusher.wave.015','patcher.boss.003'][i];
      await page.selectOption('#talent',wanted);
      await page.click('#give');
      await page.waitForFunction(id=>me.levels[id]===1,wanted);
      if(i===4){
        await page.selectOption('#talent','compiler.wave.051');
        assert.match(await page.textContent('#talentInfo'),/При бесконечной компиляции добавляет одну базовую единицу/);
      }
      if(i===3){
        await page.keyboard.press('KeyV');
        await page.waitForFunction(()=>me.kit.profile===1);
      }
      if(i===7){
        await page.screenshot({path:join(out,'grant.png')});
        for(const id of ['patcher.wave.009','patcher.wave.010','patcher.wave.011','patcher.wave.094']){
          await page.selectOption('#talent',id);
          await page.click('#give');
          await page.waitForFunction(key=>me.levels[key]===1,id);
        }
      }
      await page.keyboard.press('F2');
      await page.mouse.move(820,345);
      if(i===0)await page.mouse.down();
      if(i===1)await page.waitForFunction(()=>state.field.drones.length===2);
      if(i===2)await page.waitForFunction(()=>me.aura===180);
      if(i===3 || i===5){
        await page.waitForFunction(()=>me.kit.preview?.[2]);
        await page.mouse.click(820,345);
        await page.waitForFunction(()=>state.field.units.length===1 && me.kit.stock===2);
        if(i===3){
          await page.keyboard.press('KeyQ');
          await page.waitForFunction(()=>me.kit.order===1);
        }else{
          await page.waitForFunction(()=>state.field.units[0].barrels===5);
          await page.mouse.click(820,345);
          await page.waitForFunction(()=>!me.kit.preview[2]);
          assert.equal(await page.evaluate(()=>me.kit.stock),2);
          await page.keyboard.press('F2');
          await page.selectOption('#talent','deployer.boss.014');
          await page.click('#give');
          await page.waitForFunction(()=>me.levels['deployer.boss.014']===1);
          await page.keyboard.press('F2');
          await page.keyboard.press('KeyQ');
          await page.waitForFunction(()=>me.kit.profile===8);
          let placement;
          for(const [x,y] of [[820,512],[680,220],[550,280],[680,560],[920,385]]){
            await page.mouse.move(x,y);
            await page.waitForTimeout(300);
            if(await page.evaluate(()=>me.kit.preview?.[2])){placement=[x,y];break;}
          }
          assert.ok(placement,'No valid free building site');
          await page.mouse.click(...placement);
          await page.waitForFunction(()=>state.field.units.some(u=>u.profile===8));
          await page.keyboard.press('KeyX');
          await page.waitForFunction(()=>me.kit.confirm>state.tick);
          await page.screenshot({path:join(out,'network-server.png')});
          await page.keyboard.press('KeyX');
          await page.waitForFunction(()=>me.kit.offline>state.tick&&state.field.units.every(u=>u.disabled));

        }
      }
      if(i===4){
        await page.mouse.move(475,195);
        await page.mouse.down();
        await page.waitForFunction(()=>me.kit.power>0 && state.field.lines.some(l=>l.kind==='beam'));
      }
      await page.mouse.down({button:'right'});
      await page.mouse.up({button:'right'});
      await page.waitForFunction(()=>me.secondary_until>0);
      if(i===0)await page.waitForFunction(()=>me.ammo<40);
      if(i===3){
        await page.waitForFunction(()=>state.field.units.length===2);
        await page.waitForFunction(()=>state.field.agent_shots?.some(s=>
          s.owner===me.id && s.profile===0 && s.r>0 && s.pos.every(Number.isFinite)));
      }
      if(i===4)await page.waitForFunction(()=>state.field.lines.some(l=>l.kind==='overdrive'));
      if(i===6 || i===7){
        await page.mouse.down();
        if(i===6)await page.waitForFunction(()=>state.field.fronts.length && state.field.pull);
        else await page.waitForFunction(()=>state.field.needles.length && me.ammo<30);
      }
      await page.waitForTimeout(170);
      await page.screenshot({path:join(out,'class-'+i+'.png')});
      await page.mouse.up();
      await page.keyboard.down('Tab');
      await page.waitForSelector('#controls');
      await page.waitForSelector('#controls .sheetMetrics');
      assert.ok(await page.locator('#controls .sheetRow').count());
      if(i===7){
        await page.screenshot({path:join(out,'player-sheet.png')});
        assert.match(await page.textContent('#controls'),/Урон шприца/);
      }
      await page.keyboard.up('Tab');
      if(i===7){
        await page.waitForSelector('#controls',{state:'hidden'});
        // A live strike can spend the 15 HP between reading the snapshot and
        // opening Tab. The combat path was exercised above; now reproduce
        // the self-dose and its exact display in a threat-free sandbox.
        const old=await page.evaluate(()=>{
          command('scenario',{case:{map:'campus',count:0,enemy:'reptiloid',wave:1,seed:211,difficulty:1}});
          return state.session;
        });
        await page.waitForFunction(session=>state.session>session&&me.class===7,old);
        const therapy=['patcher.boss.003','patcher.wave.009','patcher.wave.010','patcher.wave.011','patcher.wave.094'];
        await page.evaluate(therapy=>therapy.forEach(talent=>command('grant',{player:me.id,talent})),therapy);
        await page.waitForFunction(therapy=>therapy.every(id=>me.levels[id]===1)&&me.kit.anchor,therapy);
        await page.keyboard.press('Shift');
        await page.waitForFunction(()=>me.stats.tonic.armor===6 && me.barriers?.injection===15);
        await page.keyboard.down('KeyQ');
        await page.waitForSelector('#controls .sheetTonics');
        assert.match(await page.textContent('#controls .sheetTonics'),/Регенерация \+2 HP\/с/);
        assert.match(await page.textContent('#controls .sheetTonics'),/Броня \+6/);
        assert.match(await page.textContent('#controls .sheetBarriers'),/Защитный препарат · 15 HP/);
        assert.match(await page.textContent('#controls .sheetNotice'),/Доза ×3 · Лечение 12 HP/);
        await page.screenshot({path:join(out,'therapy.png')});
        await page.waitForSelector('#controls .sheetNotice');
        assert.match(await page.textContent('#controls'),/Урон шприца/);
        await page.keyboard.up('KeyQ');
        await page.waitForSelector('#controls',{state:'hidden'});
      }
      await page.click('#back');
      await page.waitForSelector('#lobby');
    }
    assert.deepEqual(errors,[]);
    console.log('PASS eight classes, live grant menu, squad, beam, construction, pull, injections and shortcuts');
  }finally{await browser.close();}
}
// A valid endpoint may be on the other side of a wall. Check the entire
// axis-aligned centre path against the same 16-unit radius as Player::travel.
function trayDirection({map,x,y}){
  const directions=[['KeyA',-1,0],['KeyD',1,0],['KeyW',0,-1],['KeyS',0,1]];
  for(const distance of [90,30,12])for(const [key,dx,dy] of directions){
    const u=x+dx*distance,v=y+dy*distance;
    if(u<16||v<16||u>map.w-16||v>map.h-16)continue;
    const free=map.rects.every(([a,b,w,h])=>{
      const sx=Math.max(0,a*map.cell-Math.max(x,u),Math.min(x,u)-(a+w)*map.cell);
      const sy=Math.max(0,b*map.cell-Math.max(y,v),Math.min(y,v)-(b+h)*map.cell);
      return sx*sx+sy*sy>=16*16;
    });
    if(free)return key;
  }
}
// Recorded Campus wave 5 corner. The old endpoint-only test chose KeyW.
{
  const map={cell:40,w:3840,h:3840,rects:[[21,40,20,1],[30,41,1,23]]};
  assert.equal(trayDirection({map,x:1296.3287,y:1657.207}),'KeyD');
  assert.equal(trayDirection({map:{...map,rects:[]},x:16,y:16}),'KeyD');
}
// A separate room lets CI distinguish a sandbox regression from a problem
// carrying the same player and socket from Drill into Sandbox and Campaign.
async function sandboxBarrier(url){await mapsAndModes(url,true);}
async function mapsAndModes(url,standalone=false){
  const {captureReplay}=require('./capture-replay.cjs');
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,headless:true,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
  const errors=[];
  let page,stage='connect';
  const trace=[],name=standalone?'sandbox-barrier':'maps-and-modes';
  function record(event,fields={}){
    trace.push({stage,event,...fields});
    if(trace.length>48)trace.shift();
  }
  // Keep only counters and protocol metadata. No raw frames, tokens, chat,
  // addresses or arbitrary exception messages in the diagnostic artifact.
  const counters=()=>({
    socket:ws?.readyState,online:me?.online,host:!!me&&me.id===state?.host,
    session:state?.session,tick:state?.tick,phase:state?.phase,wave:state?.wave,
    map:state?.map_id,mode:state?.mode,paused:state?.paused,resumes,
    enemies:state?.enemies.length,threats:state?.threats.length,
    shield:me?.protection.shield,sandbox:me?.barriers?.sandbox
  });
  async function checkpoint(step){
    stage=step;
    record('before',await page.evaluate(counters));
  }
  function saveTrace(result){
    fs.writeFileSync(join(out,name+'.json'),JSON.stringify({result,stage,pageErrors:errors.length,trace},null,2)+'\n');
  }
  try {
    page=await browser.newPage({viewport:{width:1366,height:768}});
    page.on('websocket',socket=>{
      record('socket');
      socket.on('close',()=>record('close'));
      socket.on('socketerror',()=>record('socket-error'));
      socket.on('framereceived',({payload})=>{
        // The server sends command errors as small, uncompressed JSON.
        if(payload.length>256||payload[0]!==123)return;
        try{
          const {op,code}=JSON.parse(payload.toString());
          if(op==='error'&&/^[a-z_]{1,48}$/.test(code))record('rejected',{code});
        }catch{record('bad-json');}
      });
      socket.on('framesent',({payload})=>{
        if(!stage.startsWith('F2')||payload[0]!==123)return;
        try{
          const {command:c,session}=JSON.parse(payload.toString());
          if(c&&['sandbox','scenario','pause'].includes(c.op))record('sent',{session,op:c.op,action:c.action});
        }catch{record('bad-command');}
      });
    });
    page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)});
    page.on('dialog',d=>d.accept());
    const canvasFunctional=process.env.SESSION_MAPS_CANVAS==='1';
    page.setDefaultTimeout(canvasFunctional?30000:15000);
    if(canvasFunctional)await page.addInitScript(()=>{
      localStorage.setItem('v2.quality','low');localStorage.setItem('v2.fpsLimit','20');
    });
    await page.goto(url+(canvasFunctional?'?canvas':''));
    const captureReplay=async(p,file)=>{
      if(!canvasFunctional)return capturePage(p,file);
      // The Windows functional software lane previously reached the real
      // legendary offer but hung after "fonts loaded" taking a compositor
      // screenshot. Preserve actual canvas pixels and actual visible DOM/
      // authoritative state separately; don't block gameplay verification
      // on that screenshot mechanism. Local full-page captures remain.
      const evidence=await p.evaluate(()=>({
        png:G.render.canvas.toDataURL('image/png'),phase:state.phase,tick:state.tick,
        session:state.session,wave:state.wave,offer:me.offer,ballot:state.run.ballot,
        visible:[...document.querySelectorAll('#break,#controls,#result,#boss-bars,#battle-announcement')]
          .filter(el=>!el.hidden).map(el=>({id:el.id,text:el.innerText,page:el.dataset.page}))
      }));
      fs.writeFileSync(file.replace(/\.png$/,'-arena.png'),Buffer.from(evidence.png.split(',')[1],'base64'));
      delete evidence.png;
      fs.writeFileSync(file.replace(/\.png$/,'-ui.json'),JSON.stringify(evidence,null,2)+'\n');
    };
    async function launch(map,mode,index,difficulty=null){
      stage='launch '+map;
      await page.waitForFunction(()=>state?.phase==='lobby'&&me?.online&&me.id===state.host&&ws.readyState===WebSocket.OPEN);
      const before=await page.evaluate(()=>state.session);
      await page.selectOption('#mapChoice',map);
      await page.waitForFunction(m=>state.map_id===m,map);
      await page.selectOption('#modeChoice',mode);
      await page.waitForFunction(m=>state.mode===m,mode);
      if(difficulty!=null){await page.selectOption('#difficulty',String(difficulty));await page.waitForFunction(d=>state.run.difficulty===d,difficulty);}
      await page.locator('.slot').nth(index).click();
      await page.waitForFunction(i=>me?.class===i,index);
      await page.click('#ready');
      await page.waitForFunction(()=>me?.ready);
      await page.click('#start');
      await page.waitForFunction(b=>state?.session===b.before+1&&state.map_id===b.map&&state.mode===b.mode&&
        me?.class===b.index&&state.phase==='practice'&&state.tick>0&&lastFrame>0&&(G.render.mode==='canvas2d'||G.render.inst>0),{before,map,mode,index});
      await checkpoint(map);
    }
    const stageResumes=[],liveTrays=[];
    async function fightWithOpenTray(label,phase='practice'){
      // Use physical browser pointer/keyboard events, not direct command
      // injection. The menu must leave the aim center usable and cannot
      // suppress the movement, LMB action or authoritative tick.
      stage='input '+label;
      const {map,...before}=await page.evaluate(()=>({
        map:config.maps[state.map_id],x:me.x,y:me.y,tick:state.tick,ack:me.ack,primary:me.primary_until,
        aimHit:document.elementFromPoint(innerWidth/2,innerHeight/2)===document.getElementById('arena')
      }));
      before.key=trayDirection({map,...before});
      record('tray-input',before);
      assert.ok(before.aimHit,label+' obscures aiming center');
      assert.ok(before.key,label+' no walkable direction for the fixture');
      if(label==='ballot')await page.evaluate(b=>{
        window.ballotInputWitness={after:null,selected:null};
        const original=update;
        update=function(next){
          original(next);
          const w=ballotInputWitness;
          if(w.after||state.phase!==b.phase||$('break').hidden||$('break').dataset.page!=='vote'||
             state.run.ballot.length!==3||state.tick<=b.tick+6||me.ack<=b.ack||
             Math.hypot(me.x-b.x,me.y-b.y)<=5||me.primary_until<=b.primary)return;
          const button=document.querySelector('#decisions button.project');
          if(!button||button.disabled)return;
          w.after={phase:state.phase,tick:state.tick,x:me.x,y:me.y,ack:me.ack,primary:me.primary_until,page:$('break').dataset.page,ballot:state.run.ballot.slice(),voteLeft:state.run.vote_left};
          w.selected=state.run.ballot[0];w.packet=structuredClone(state);
          // Same actual UI control and server command as a normal mouse
          // click. Keep real held input above, avoid compositor/IPC delay
          // between the proof and submitting the 20-second ballot.
          button.click();
        };
        window.finishBallotInput=()=>{update=original;return ballotInputWitness;};
      },{...before,phase});
      await page.mouse.move(683,384);
      await page.keyboard.down(before.key);
      await page.mouse.down();
      try{
        if(label==='ballot'){
          await page.waitForFunction(()=>ballotInputWitness.after&&state.run.projects.includes(ballotInputWitness.selected),null,{polling:25,timeout:canvasFunctional?25000:12000});
          const witness=await page.evaluate(()=>finishBallotInput());
          assert.equal(witness.after.ballot.length,3);
          assert.ok(witness.after.voteLeft>0);
          liveTrays.push({label,before:{...before,phase},after:witness.after,selected:witness.selected});
          fs.writeFileSync(join(out,'live-tray-input.json'),JSON.stringify(liveTrays,null,2)+'\n');
          fs.writeFileSync(join(out,'ballot-live-packet.json'),JSON.stringify(witness.packet,null,2)+'\n');
          return witness.selected;
        }
        await page.waitForFunction(b=>state.phase===b.phase&&!$('break').hidden&&
          state.tick>b.tick+6&&me.ack>b.ack&&Math.hypot(me.x-b.x,me.y-b.y)>5&&me.primary_until>b.primary,{...before,phase,label},{polling:25,timeout:10000});
        const after=await page.evaluate(()=>({phase:state.phase,tick:state.tick,x:me.x,y:me.y,ack:me.ack,primary:me.primary_until,page:$('break').dataset.page,ballot:state.run.ballot,voteLeft:state.run.vote_left}));
        liveTrays.push({label,before:{...before,phase},after});
        fs.writeFileSync(join(out,'live-tray-input.json'),JSON.stringify(liveTrays,null,2)+'\n');
        await captureReplay(page,join(out,label+'-live.png'));
      }catch(error){
        record('tray-state',await page.evaluate(()=>({tick:state?.tick,phase:state?.phase,x:me?.x,y:me?.y,
          primary:me?.primary_until,ack:me?.ack,visible:!$('break').hidden})));
        throw error;
      }finally{
        await page.mouse.up();
        await page.keyboard.up(before.key);
      }
    }
    // Navigate the real marked-gate campaign with ordinary client input.
    // The test no longer assumes mobs spawn next to the developer. It does
    // not modify HP, grant cards, teleport, or invoke sandbox commands.
    async function driveCampaign(wave,seconds){
      // Drive with the same normal browser input, on the browser event
      // loop instead of a round trip through the slow test runner per turn.
      await page.evaluate(()=>{
        clearInterval(window.betaCampaignDriver);
        function drive(){
          if(state?.phase!=='practice'){clearInput();input();return;}
          const map=config.maps[state.map_id],step=40,cols=Math.floor(map.w/step),rows=Math.floor(map.h/step),size=cols*rows;
          if(!window.betaCampaignGrid||window.betaCampaignGrid.key!==state.map_id){
            const cells=new Uint8Array(size);
            for(let i=0;i<size;i++){
              const x=i%cols*step,y=Math.floor(i/cols)*step;
              cells[i]=Number(map.rects.every(([a,b,w,h])=>{
                const dx=x-Math.max(a*map.cell,Math.min(x,(a+w)*map.cell));
                const dy=y-Math.max(b*map.cell,Math.min(y,(b+h)*map.cell));
                return dx*dx+dy*dy>=25*25;
              }));
            }
            window.betaCampaignGrid={key:state.map_id,cells};
          }
          const cells=window.betaCampaignGrid.cells;
          const dist=(x,y)=>Math.hypot(me.x-x,me.y-y);
          const foes=state.enemies.filter(e=>e.hp>0);
          const target=foes.sort((a,b)=>dist(a.x,a.y)-dist(b.x,b.y))[0];
          let dx=0,dy=0;
          const danger=state.threats.filter(t=>state.tick<t.fade&&t.active-state.tick<64&&dist(t.x,t.y)<t.r+75).sort((a,b)=>dist(a.x,a.y)-dist(b.x,b.y))[0];
          // Real hostile trajectories, not hidden game state. Retain orbit
          // distance from a teacher rather than standing inside its body.
          const incoming=state.bullets.filter(b=>b.kind==='hostile'&&dist(b.x,b.y)<260).map(b=>{
            const speed2=b.vx*b.vx+b.vy*b.vy;
            const dt=Math.max(0,Math.min(.45,((me.x-b.x)*b.vx+(me.y-b.y)*b.vy)/Math.max(1,speed2)));
            const px=b.x+b.vx*dt,py=b.y+b.vy*dt;
            return {px,py,r:b.r,d:dist(px,py)};
          }).filter(b=>b.d<(b.r||5)+42).sort((a,b)=>a.d-b.d).slice(0,3);
          const bossRange=Math.max(130,me.aura*.82);
          const bossNear=target?.boss&&dist(target.x,target.y)<bossRange+30;
          function free(x,y){
            const r=16;
            return map.rects.every(([a,b,w,h])=>Math.hypot(x-Math.max(a*map.cell,Math.min(x,(a+w)*map.cell)),y-Math.max(b*map.cell,Math.min(y,(b+h)*map.cell)))>=r);
          }
          if(danger||incoming.length||bossNear){
            let best=-Infinity;
            for(let n=0;n<8;n++){
              const a=n*Math.PI/4,x=me.x+Math.cos(a)*85,y=me.y+Math.sin(a)*85;
              if(!free(x,y)||!free((x+me.x)/2,(y+me.y)/2))continue;
              let value=danger?Math.hypot(x-danger.x,y-danger.y):0;
              if(incoming.length)value+=Math.min(...incoming.map(b=>Math.hypot(x-b.px,y-b.py)))*1.8;
              if(target?.boss)value-=Math.abs(Math.hypot(x-target.x,y-target.y)-bossRange)*((danger||incoming.length>0) ? .35 : 1);
              if(value>best){best=value;dx=x-me.x;dy=y-me.y}
            }
          }else if(target&&dist(target.x,target.y)>(target.boss?bossRange:Math.min(170,Math.max(120,me.aura-30)))){
            const nearest=(x,y)=>{
              let best=-1,d=Infinity;
              const c=Math.round(x/step),r=Math.round(y/step);
              for(let j=r-2;j<=r+2;j++)for(let i=c-2;i<=c+2;i++){
                if(i<0||j<0||i>=cols||j>=rows)continue;
                const index=j*cols+i,n=(x-i*step)**2+(y-j*step)**2;
                if(cells[index]&&n<d){best=index;d=n}
              }
              return best;
            };
            const start=nearest(me.x,me.y),goal=nearest(target.x,target.y);
            if(start>=0&&goal>=0){
              const parent=new Int32Array(size);parent.fill(-1);parent[start]=start;
              const q=new Int32Array(size);q[0]=start;let head=0,tail=1;
              while(head<tail&&parent[goal]===-1){
                const at=q[head++];
                for(const next of [at-1,at+1,at-cols,at+cols]){
                  if(next<0||next>=size||!cells[next]||parent[next]!==-1)continue;
                  if(Math.abs(next%cols-at%cols)>1)continue;
                  parent[next]=at;q[tail++]=next;
                }
              }
              if(parent[goal]!==-1){
                let next=goal;
                while(parent[next]!==start&&next!==start)next=parent[next];
                if(next===start){dx=target.x-me.x;dy=target.y-me.y}
                else{dx=next%cols*step-me.x;dy=Math.floor(next/cols)*step-me.y}
              }
            }
          }
          keys.delete('KeyA');keys.delete('KeyD');keys.delete('KeyW');keys.delete('KeyS');
          if(Math.abs(dx)>9)keys.add(dx>0?'KeyD':'KeyA');
          if(Math.abs(dy)>9)keys.add(dy>0?'KeyS':'KeyW');
          if(target){angle=Math.atan2(target.y-me.y,target.x-me.x);cursorPixels=dist(target.x,target.y)*Scene.scale}
          fire=true;input(me.shift_until<=state.tick&&(!!danger||incoming.length>0),me.secondary_until<=state.tick&&!!target&&dist(target.x,target.y)<550);
        }
        drive();
        window.betaCampaignDriver=setInterval(drive,180);
      });
      try{
        await page.waitForFunction(()=>state.phase!=='practice',null,{polling:25,timeout:seconds*1000});
      }catch(error){if(error.name!=='TimeoutError')throw error;}
      finally{await page.evaluate(()=>{clearInterval(window.betaCampaignDriver);clearInput();input()});}
      const status=await page.evaluate(()=>({phase:state.phase,wave:state.wave,tick:state.tick,remaining:state.run.remaining,
        playerHP:me.hp,position:[me.x,me.y],enemies:state.enemies.slice(0,4).map(e=>[e.art,e.hp,e.x,e.y]),
        bosses:state.bosses,developers:state.objectives.filter(o=>o.critical).map(o=>[o.hp,o.max_hp])}));
      if(wave===4&&status.phase==='lost')return status;
      assert.equal(status.phase,'shop',JSON.stringify({wave,status}));
      return status;
    }
    async function resumeStage(phase,label=phase){
      const identity=()=>({session:state.session,tick:state.tick,wave:state.wave,phase:state.phase,
        id:me.id,role:me.class,wallet:me.wallet,choice:me.offer??null,vote:me.vote??null,
        ballot:state.run.ballot??[],voteLeft:state.run.vote_left,projects:state.run.projects,levels:me.levels,
        secondary:me.secondary_until,boss:state.bosses?.[0]?.id??state.enemies.find(e=>e.boss)?.id??null,resumes});
      const before=await page.evaluate(identity);
      assert.equal(before.phase,phase);
      if(label==='vote')assert.ok(before.ballot.length===3&&before.voteLeft>0,JSON.stringify(before));
      await page.evaluate(()=>ws.close());
      await page.waitForFunction(b=>state?.session===b.session && me?.id===b.id
        && me.online && resumes>b.resumes && state.phase===b.phase,before,{polling:25,timeout:15000});
      const after=await page.evaluate(identity);
      for(const field of ['session','wave','phase','id','role','wallet','choice','vote','ballot','projects','levels','secondary','boss']){
        assert.deepEqual(after[field],before[field],phase+' changed '+field+' across reconnect');
      }
      assert.equal(after.resumes,before.resumes+1);
      assert.ok(after.tick>=before.tick);
      if(phase==='practice'&&label!=='vote')assert.ok(after.boss!==null);
      if(label==='vote'){assert.equal(after.ballot.length,3);assert.ok(after.voteLeft>0&&after.voteLeft<=before.voteLeft);}
      if(label==='shop')assert.ok(after.choice?.choices.length===3&&after.choice.source==='shop');
      stageResumes.push({before,after});
      console.log('PASS reconnect during campaign '+label+' wave '+after.wave);
    }
    async function twinDrill(){
      await launch('twin','drill',1);
      await page.mouse.click(600,280,{button:'right'});
      await page.waitForFunction(()=>me.secondary_until>0 && state.objectives.length===2);
      await captureReplay(page,join(out,'twin.png'));
      await page.mouse.wheel(0,300);
      await page.waitForFunction(()=>Scene.zoom<1);
      await page.keyboard.press('F3');
      await page.waitForFunction(()=>document.getElementById('stats').textContent.includes('low'));
      const [download]=await Promise.all([page.waitForEvent('download'),page.keyboard.press('Shift+F3')]);
      const report=JSON.parse(fs.readFileSync(await download.path(),'utf8'));
      assert.ok(report.historySeconds.length>0 && report.map==='twin' && report.historySeconds[0].players===1);
      await page.keyboard.press('F3');
      await page.keyboard.press('Escape');
      await page.waitForFunction(()=>state.paused);
      const tick=await page.evaluate(()=>state.tick);
      await page.waitForTimeout(300);
      assert.equal(await page.evaluate(()=>state.tick),tick);
      await page.keyboard.press('Escape');
      await page.waitForFunction(t=>state.tick>t,tick);
      await page.click('#back');
      await page.waitForSelector('#lobby');
    }
    if(!standalone)await twinDrill();
    await launch('complex','sandbox',2);
    const sandboxSession=await page.evaluate(()=>state.session);
    const poll={polling:50};
    async function pressAction(action,session){
      await checkpoint('F2 '+action);
      const button=page.locator('#sandbox [data-action='+action+']');
      await button.waitFor({state:'visible'});
      await page.waitForFunction(id=>state?.session===id&&me?.online&&me.id===state.host&&
        ws.readyState===WebSocket.OPEN&&state.phase==='practice'&&state.mode==='sandbox',session,poll);
      if(action==='wave'){
        assert.equal(await page.evaluate(()=>document.activeElement?.dataset.action),'wave');
        await page.keyboard.press('Tab');
        assert.equal(await page.evaluate(()=>document.activeElement?.dataset.action),'strike');
        await page.keyboard.press('Shift+Tab');
        assert.equal(await page.evaluate(()=>document.activeElement?.dataset.action),'wave');
        await page.keyboard.press('Enter');
      }else await button.press('Space',{timeout:30000});
    }
    await page.waitForFunction(()=>state.objectives.length===5 && me.aura===180);
    await page.keyboard.press('F2');
    await pressAction('wave',sandboxSession);
    await page.waitForFunction(id=>state?.session===id&&state.wave===2,sandboxSession,poll);
    // Automatic attacks can create the same kind of circle. Hold the solo
    // clock still so only an actual button press can add a new threat.
    await checkpoint('F2 freeze');
    await page.keyboard.press('Escape');
    await page.waitForFunction(id=>state?.session===id&&state.paused,sandboxSession,poll);
    const beforeStrike=await page.evaluate(()=>({tick:state.tick,session:state.session,
      ids:state.threats.map(t=>t.id),source:state.enemies.find(e=>e.art==='shizik')?.id}));
    assert.ok(Number.isInteger(beforeStrike.source),'sandbox boss missing');
    await pressAction('strike',sandboxSession);
    await page.waitForFunction(b=>state?.session===b.session&&state.paused&&state.tick===b.tick&&
      state.threats.length===b.ids.length+1&&state.threats.some(t=>!b.ids.includes(t.id)&&
        t.source===b.source&&t.x===me.x&&t.y===me.y),beforeStrike,poll);
    // The scenario resets the clock and clears the previous strike. Observe
    // the new generation first, then assert the contents of that exact room.
    await checkpoint('F2 send clean scenario');
    await page.evaluate(id=>{
      if(!me?.online||me.id!==state?.host||ws.readyState!==WebSocket.OPEN||state.session!==id||!state.paused)
        throw Error('Sandbox host disconnected or generation changed before scenario');
      command('scenario',{case:{map:'complex',enemy:'reptiloid',wave:2,difficulty:state.run.difficulty,seed:211,count:0,stationary:true}});
    },sandboxSession);
    const cleanSession=sandboxSession+1;
    stage='F2 wait for new session';
    await page.waitForFunction(id=>state?.session===id&&me?.online&&ws.readyState===WebSocket.OPEN,cleanSession,poll);
    await checkpoint('F2 verify clean scene');
    assert.deepEqual(await page.evaluate(()=>[state.session,state.map_id,state.mode,state.wave,state.paused,
      state.enemies.length,state.threats.length,me.protection.shield]),[cleanSession,'complex','sandbox',2,false,0,0,0]);
    await page.keyboard.press('F2');
    await pressAction('barrier',cleanSession);
    await page.waitForFunction(id=>state?.session===id&&me?.protection.shield===100&&me.barriers?.sandbox===100,cleanSession,poll);
    await checkpoint('F2 barrier HUD');
    await page.keyboard.press('F2');
    await page.waitForSelector('#sandbox',{state:'hidden'});
    await page.keyboard.down('Tab');
    await page.waitForSelector('#controls .sheetBarriers');
    assert.match(await page.locator('#controls .sheetBarriers').textContent(),/Песочница · 100 HP/);
    await page.keyboard.up('Tab');
    await captureReplay(page,join(out,standalone?'complex-barrier.png':'complex.png'));
    await page.keyboard.press('F2');
    await pressAction('reset',cleanSession);
    await page.waitForFunction(id=>state?.session===id+1&&me?.online&&me.protection.shield===0&&!me.barriers,cleanSession,poll);
    await checkpoint('F2 reset confirmed');
    assert.deepEqual(errors,[]);
    if(standalone){
      saveTrace('passed');
      console.log('PASS Complex test strike, isolated 100 HP HUD balance and reset');
      return;
    }
    stage='back to lobby';
    await page.click('#back');
    await page.waitForSelector('#lobby');
    await launch('campus','campaign',2,0);
    await page.keyboard.down('KeyA');
    await page.waitForFunction(()=>me.x<1900);
    await page.keyboard.up('KeyA');
    await captureReplay(page,join(out,'campaign.png'));
    await driveCampaign(1,180);
    await page.waitForSelector('#break[data-page=shop]');
    const compact=await page.locator('#break').boundingBox();
    assert.ok(compact.width>=340&&compact.width<=430&&compact.height<=768*.65);
    // Real keyboard and pointer inputs in a genuine intermission. The
    // market is nonmodal and the world clock and abilities continue.
    await fightWithOpenTray('intermission','shop');
    await page.keyboard.down('Tab');
    await page.waitForSelector('#controls .sheetMetrics');
    await page.keyboard.up('Tab');
    await page.waitForSelector('#controls',{state:'hidden'});
    await page.keyboard.press('KeyC');
    await page.waitForSelector('#break[data-page=reward]');
    assert.equal(await page.locator('#decisions .pick').count(),3);
    await page.keyboard.press('KeyC');
    await page.waitForSelector('#break[data-page=shop]');
    await page.keyboard.press('Escape');
    await page.waitForSelector('#break',{state:'hidden'});
    let purchased=false,legendaryLive=false;
    async function chooseWaveAndMaybeBuy(){
      if(await page.locator('#break').getAttribute('data-page')!=='reward'||!(await page.locator('#break').isVisible()))await page.keyboard.press('KeyC');
      await page.waitForSelector('#break[data-page=reward]');
      // All of this UI is live: a screenshot or Windows IPC may consume
      // the remainder of an intermission. Assert the real selected talent
      // independently of whether the shop later auto-advances.
      const reward=await page.evaluate(()=>{
        const choice=$('decisions').querySelector('button.pick')?.dataset.talent;
        if(!choice||!me.offer)throw Error('Missing displayed wave reward');
        return {wave:state.wave,talent:choice,level:me.levels[choice]||0,offer:me.offer.id,tick:state.tick};
      });
      await captureReplay(page,join(out,'reward.png'));
      await page.locator('#decisions button').first().click();
      await page.waitForFunction(r=>(me?.levels?.[r.talent]||0)>r.level,reward,{polling:25});
      const shop=await page.evaluate(()=>{
        if(state.phase==='shop'&&deskPage!=='shop')$('shop-button').click();
        return {phase:state.phase,wave:state.wave,tick:state.tick,left:state.run.left,wallet:me.wallet,offer:me.offer?.id,proceed:!!$('proceed')};
      });
      record('actual-wave-reward',{reward,shop});
      const wallet=shop.wallet;
      assert.ok(wallet>0,'actual kills must yield income before shopping');
      if(shop.phase!=='shop'){
        // Real automatic countdown is a supported path, not a bypass of
        // the purchase/ballot checks. Before boss I we still require a
        // bought package; the natural reward was actually chosen above.
        assert.ok(['countdown','practice'].includes(shop.phase)&&shop.wave>=reward.wave,JSON.stringify(shop));
        await page.waitForFunction(w=>state?.phase==='practice'&&state.wave>w,reward.wave,{polling:25});
        if(await page.locator('#break').isVisible())await page.keyboard.press('Escape');
        return;
      }
      await page.waitForSelector('#break[data-page=shop]');
      await page.waitForSelector('#proceed');
      if(!purchased&&wallet>=150){
        await captureReplay(page,join(out,'market.png'));
        await page.selectOption('#focus','attack');
        await page.click('[data-price="150"]');
        await page.waitForFunction(w=>me.offer?.source==='shop'&&me.wallet===w-150,wallet);
        const offer=await page.evaluate(()=>me.offer);
        purchased=true;
        await page.waitForSelector('#break[data-page=reward]');
        for(const id of offer.choices){
          const button=page.locator('#decisions [data-talent="'+id+'"]');
          const title=await button.getAttribute('title');
          assert.ok(title.includes(id));
          const row=page.locator('#decisions .choice-row').filter({has:page.locator('[data-talent="'+id+'"]')});
          assert.equal(await row.locator('.preview div').count(),offer.preview[id].length);
          for(const [name,from,to] of offer.preview[id])assert.ok(title.includes(name+' '+from+' → '+to));
        }
        await page.locator('#decisions .choice-row').first().locator('summary').click();
        await page.waitForSelector('#decisions .choice-row:first-child .choice-body');
        await captureReplay(page,join(out,'preview.png'));
        await resumeStage('shop');
        await page.reload();
        await page.waitForSelector('#decisions .pick');
        assert.deepEqual(await page.evaluate(()=>me.offer),offer);
        // Leave a purchased choice pending when the next battle starts.
        await page.click('#shop-button');
        const wave=await page.evaluate(()=>state.wave);
        await page.click('#proceed');
        await page.waitForFunction(w=>state.wave>w&&state.phase==='practice',wave);
        await page.click('#reward-button');
        await page.waitForSelector('#break[data-page=reward]');
        assert.equal(await page.evaluate(()=>me.offer.id),offer.id);
        assert.ok(await page.locator('[data-price="150"]').count()===0);
        assert.match(await page.locator('#seconds').textContent(),/Без срока/);
        await fightWithOpenTray('paid-choice');
        await page.locator('#decisions button').nth(1).click();
        await page.waitForFunction(k=>me.levels[k]>0,offer.choices[1]);
        await page.keyboard.press('Escape');
      }else{
        const wave=await page.evaluate(()=>state.wave);
        // A successful opening can fund a second basic package before the
        // exam. Use earned coins for survival rather than leaving them idle.
        if(purchased&&wave===3&&wallet>=150){
          await page.selectOption('#focus','defense');
          await page.click('[data-price="150"]');
          await page.waitForFunction(()=>me.offer?.source==='shop');
          await page.waitForSelector('#break[data-page=reward]');
          const best=await page.evaluate(()=>{
            const choices=me.offer.choices;
            const score=id=>{
              const t=config.playable.find(c=>c.id===id),str=(t.name+' '+t.effect).toLowerCase();
              return (/максимальн.+здоров|максимальн.+hp/.test(str)?12:0)+
                (/регенерац|hp\/с|восстановлен.+здоров/.test(str)?10:0)+
                (/брон|поглощ|входящ.+урон/.test(str)?7:0)+
                (/щит|барьер|лечение/.test(str)?5:0);
            };
            return choices.map((id,i)=>({i,score:score(id)})).sort((a,b)=>b.score-a.score)[0].i;
          });
          await page.locator('#decisions button').nth(best).click();
          await page.waitForSelector('#proceed');
        }
        await page.click('#proceed');
        await page.waitForFunction(w=>state.wave>w&&state.phase==='practice',wave);
        await page.keyboard.press('Escape');
      }
    }
    await chooseWaveAndMaybeBuy();
    assert.deepEqual(errors,[]);
    for(const wave of [2,3,4]){
      await page.waitForFunction(w=>state.phase==='practice'&&state.wave===w,wave);
      if(wave===4){
        assert.ok(purchased,'the opening kill economy must fund a basic package before boss I');
        assert.ok(await page.evaluate(()=>state.run.projects.length===1),'project elected while the intermission was live');
        // The new vote clock also runs during the shop. The preceding
        // vote was therefore deliberately cast during that live window.
        await page.waitForFunction(()=>state.bullets.some(b=>b.kind==='hostile')&&state.bosses?.length,null,{timeout:20000});
        await page.waitForSelector('#boss-bars .boss-health');
        await page.evaluate(()=>{
          window.teacherHudWitness=[];window.teacherServerWitness=[];
          const saveServer=s=>{
            const bosses=(s.bosses||[]).filter(b=>b.hp>0),key=bosses.map(b=>b.id+':'+b.phase).join('/');
            if(teacherServerWitness.at(-1)?.key!==key)teacherServerWitness.push({key,tick:s.tick,bosses:structuredClone(bosses)});
          };
          const originalUpdate=update;
          update=function(next){originalUpdate(next);saveServer(next);};
          const previous=BattleHUD.paint;
          BattleHUD.paint=function(s,c,p){
            previous(s,c,p);
            const bosses=(s.bosses||[]).filter(b=>b.hp>0);
            const bars=[...document.querySelectorAll('#boss-bars .boss-health')].map(row=>({
              phase:row.querySelector('.phase-label').textContent,
              hp:Number(row.querySelector('.boss-track').getAttribute('aria-valuenow'))
            }));
            const key=bosses.map(b=>b.id+':'+b.phase).join('/');
            if(teacherHudWitness.at(-1)?.key!==key)teacherHudWitness.push({key,tick:s.tick,bosses:structuredClone(bosses),bars,
              notice:$('battle-announcement').hidden?null:$('battle-announcement').dataset.kind});
          };
          saveServer(state);BattleHUD.paint(state,config,me);
        });
        await resumeStage('practice');
        await captureReplay(page,join(out,'teacher.png'));
        if(await page.locator('#break').isVisible())await page.keyboard.press('Escape');
      }
      const outcome=await driveCampaign(wave,wave===4?300:180);
      if(wave===3){
        await page.waitForFunction(()=>state.phase==='shop'&&state.run.ballot.length===3,null,{polling:25});
        // Prove reconnect with the ballot still open before expensive
        // UI capture. The player then retains actual input and chooses.
        await resumeStage('shop','vote');
        await page.click('#vote-button');
        await page.waitForSelector('#break[data-page=vote]');
        assert.equal(await page.locator('#decisions .project').count(),3);
        const first=await fightWithOpenTray('ballot','shop');
        assert.ok(Number.isInteger(first),'actual UI project was selected while ballot remained open');
        await page.waitForFunction(first=>state.run.projects.includes(first)&&state.phase==='shop',first,{polling:25});
        await page.waitForSelector('#battle-announcement[data-kind=project]');
        await captureReplay(page,join(out,'project-ready.png'));
      }
      if(wave===4){
        const {teacherHud,teacherServer}=await page.evaluate(()=>({teacherHud:teacherHudWitness,teacherServer:teacherServerWitness}));
        fs.writeFileSync(join(out,'teacher-hud-live.json'),JSON.stringify(teacherHud,null,2)+'\n');
        fs.writeFileSync(join(out,'teacher-server-live.json'),JSON.stringify(teacherServer,null,2)+'\n');
        assert.ok(teacherServer.some(row=>row.bosses.length),'actual teacher packet received');
        for(const row of teacherServer.filter(row=>row.bosses.length))
          assert.ok(teacherHud.some(h=>h.key===row.key),'received teacher phase must paint: '+row.key);
        const phaseReached=teacherServer.some(row=>row.bosses.some(b=>b.phase>1));
        if(!phaseReached)console.log('Natural controller did not reach phase II; this is balance evidence, not a fabricated phase. Separate 9-teacher scheduler/renderer audit required.');
        const roman=['','I','II','III','IV'];
        for(const row of teacherHud)for(const [i,b] of row.bosses.entries()){
          assert.equal(row.bars[i].phase,'ФАЗА '+roman[b.phase]+' / '+roman[b.phases]);
          assert.equal(row.bars[i].hp,Math.ceil(b.hp));
        }
        fs.writeFileSync(join(out,'campaign-boss-outcome.json'),JSON.stringify({...outcome,phaseReached,legendaryLive:false},null,2)+'\n');
        if(outcome.phase==='lost'){
          // A real loss under the stronger teacher is balance evidence,
          // not proof of a UI failure or a successful legendary selection.
          // We still require all actually received boss phases and HP
          // to paint. Never invent a phase that the party did not reach.
          await page.waitForSelector('#result');
          await captureReplay(page,join(out,'teacher-loss.png'));
          console.log('Observed genuine solo boss loss; legendary live selection not reached:',JSON.stringify(outcome));
          break;
        }
        stage='legendary offer';
        await page.keyboard.press('KeyC');
        await page.waitForSelector('#break[data-page=reward]');
        assert.equal(await page.locator('#decisions button').count(),5);
        // Keep the offer identity and exact deadline before the screenshot
        // or a reconnect, not a phase assumption. A free legendary offer
        // can legally auto-select at its 45-second live deadline.
        const initial=await page.evaluate(()=>({tick:state.tick,wave:state.wave,offer:structuredClone(me.offer),levels:{...me.levels}}));
        assert.equal(initial.offer?.source,'boss');
        assert.equal(initial.offer.choices.length,5);
        assert.ok(initial.offer.expires_at>initial.tick,JSON.stringify(initial));
        record('legendary-initial',{tick:initial.tick,wave:initial.wave,offer:initial.offer.id,expires:initial.offer.expires_at});
        await captureReplay(page,join(out,'legendary.png'));
        stage='legendary resume';
        const saved=await page.evaluate(()=>{
          const sample=historySeconds.findLast(s=>s.phase==='practice'&&s.server&&s.packed&&s.fps>0);
          const before={sample,resumes,session:state.session,offer:me.offer,id:me.id,role:me.class,tick:state.tick,phase:state.phase,wave:state.wave};
          ws.close();
          return before;
        });
        record('legendary-close',{session:saved.session,tick:saved.tick,phase:saved.phase,wave:saved.wave,offer:saved.offer?.id});
        assert.ok(saved.sample);
        // The entire point of Beta 5 is that the campaign keeps running.
        // Do not demand the shop still be open after a slow client returns.
        await page.waitForFunction(s=>state?.session===s.session && me?.id===s.id &&
          me.class===s.role&&me.online&&resumes>s.resumes,saved,{polling:100,timeout:30000});
        await page.waitForFunction(()=>historySeconds.some(s=>s.resumes===resumes),null,{polling:100,timeout:30000});
        const [file]=await Promise.all([page.waitForEvent('download'),page.keyboard.press('Shift+F3')]);
        const stats=JSON.parse(fs.readFileSync(await file.path(),'utf8'));
        assert.ok(stats.resumes>saved.resumes);
        assert.ok(stats.historySeconds.some(s=>s.resumes===stats.resumes));
        assert.deepEqual(stats.historySeconds.find(s=>s.at===saved.sample.at&&s.tick===saved.sample.tick&&s.resumes===saved.sample.resumes),saved.sample);
        const inspectLegendary=()=>page.evaluate(()=>({tick:state.tick,phase:state.phase,wave:state.wave,offer:me.offer,levels:{...me.levels},tray:!$('break').hidden&&$('break').dataset.page==='reward'}));
        const verifyAuto=now=>{
          assert.ok(now.tick>=initial.offer.expires_at,'offer changed before its real deadline: '+JSON.stringify({initial,now}));
          assert.notEqual(now.offer?.id,initial.offer.id);
          const chosen=initial.offer.choices.filter(k=>(now.levels[k]||0)===(initial.levels[k]||0)+1);
          assert.equal(chosen.length,1,'exactly one of the original legendary choices must auto-award: '+JSON.stringify({initial,now}));
          record('legendary-auto',{tick:now.tick,wave:now.wave,phase:now.phase,selected:chosen[0]});
          fs.writeFileSync(join(out,'campaign-boss-outcome.json'),JSON.stringify({...outcome,phaseReached,legendaryLive:false,legendaryAuto:true,legendaryResume:{initial,after:now,selected:chosen[0]}},null,2)+'\n');
          console.log('PASS actual legendary timeout granted one original card; manual selection not witnessed in this run');
        };
        let now=await inspectLegendary();
        record('legendary-restored',{tick:now.tick,wave:now.wave,phase:now.phase,offer:now.offer?.id,expires:now.offer?.expires_at});
        if(now.offer?.id!==initial.offer.id){
          verifyAuto(now);
          break;
        }
        for(const key of ['id','source','wave','choices','expires_at'])assert.deepEqual(now.offer[key],initial.offer[key],'legendary changed '+key+' across reconnect');
        if(now.phase==='shop'){
          await page.evaluate(()=>{
            if(state.phase!=='shop')return;
            if($('break').hidden||$('break').dataset.page!=='shop')$('shop-button').click();
            const proceed=$('proceed');
            if(state.phase==='shop'&&proceed&&!proceed.disabled)proceed.click();
          });
        }
        await page.waitForFunction(()=>state.wave>=5&&state.phase==='practice'||state.phase==='lost',null,{polling:100,timeout:30000});
        now=await inspectLegendary();
        if(now.offer?.id!==initial.offer.id){
          verifyAuto(now);
          break;
        }
        assert.equal(now.phase,'practice','live manual selection requires ongoing battle');
        if(!now.tray)await page.keyboard.press('KeyC');
        await page.waitForSelector('#break[data-page=reward]');
        assert.equal(await page.locator('#decisions button').count(),5);
        assert.equal(await page.evaluate(()=>me.offer.id),initial.offer.id);
        await fightWithOpenTray('legendary');
        now=await inspectLegendary();
        if(now.offer?.id!==initial.offer.id){
          verifyAuto(now);
          break;
        }
        await page.keyboard.press('Escape');
        await page.waitForSelector('#break',{state:'hidden'});
        await page.keyboard.press('KeyC');
        await page.waitForSelector('#break[data-page=reward]');
        now=await inspectLegendary();
        if(now.offer?.id!==initial.offer.id){
          verifyAuto(now);
          break;
        }
        await page.keyboard.press('Digit1');
        await page.waitForFunction(({k,level})=>me.levels[k]===level+1&&state.phase==='practice',{k:initial.offer.choices[0],level:initial.levels[initial.offer.choices[0]]||0});
        legendaryLive=true;
        fs.writeFileSync(join(out,'campaign-boss-outcome.json'),JSON.stringify({...outcome,phaseReached,legendaryLive,legendaryResume:{initial,after:await inspectLegendary()}},null,2)+'\n');
      }else await chooseWaveAndMaybeBuy();
    }
    await page.click('#back');
    await page.waitForSelector('#lobby');
    assert.deepEqual(await page.evaluate(()=>[resumes,historySeconds.length]),[0,0]);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'campaign-stage-resume.json'),JSON.stringify(stageResumes,null,2)+'\n');
    console.log(legendaryLive?'PASS project vote and teacher, 5 legendary choices':'PASS live project vote and teacher HUD through the actual fight; manual legendary selection not witnessed here');
    console.log('PASS campaign wave, choice, shop, paid offer after reload, second wave');
    console.log('PASS Twin, Drill, barrage, solo pause, Complex, aura, sandbox barrier and reset');
    saveTrace('passed');
  }catch(error){
    record('failure',{timeout:error.name==='TimeoutError'});
    saveTrace('failed');
    if(page&&!page.isClosed()){
      try{
        record('last',await page.evaluate(counters));
        saveTrace('failed');
        await page.screenshot({path:join(out,name+'-failure.png'),timeout:5000});
      }catch{console.warn('Final browser capture unavailable, retained '+name+'.json');}
    }
    throw error;
  }finally{await browser.close();}
}
async function seriesDivisionCue(url){
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,headless:true,args:['--enable-unsafe-swiftshader']});
  const errors=[];
  try {
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    page.on('pageerror',e=>errors.push(e.message));
    page.setDefaultTimeout(7500);
    await page.goto(url);
    await page.selectOption('#modeChoice','sandbox');
    await page.waitForFunction(()=>state.mode==='sandbox');
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForFunction(()=>state.phase==='practice'&&state.tick>1&&G.render.inst>0);
    const from=await page.evaluate(()=>{
      const stamp=state.session, render=G.render, spr=render.spr, color=render.col('#bf9afa');
      window.seriesCueSeen=[];
      render.spr=function(tile,x,y,w,h,angle,tint,alpha,...rest){
        if(tile===G.atlas.sprites.ring&&tint===color&&alpha>0&&window.seriesCueSeen.length<32){
          window.seriesCueSeen.push({x,y,w,alpha});
        }
        return spr.call(this,tile,x,y,w,h,angle,tint,alpha,...rest);
      };
      command('scenario',{case:{map:'campus',count:1,enemy:'series',wave:1,seed:211,difficulty:1}});
      return stamp;
    });
    const data=await page.waitForFunction(from=>{
      const cue=state?.field?.lines.find(l=>l.kind==='series_division');
      const sprite=window.seriesCueSeen.find(d=>cue&&d.x===cue.start[0]&&d.y===cue.start[1]);
      return state.session>from&&state.enemies.some(e=>e.art==='series2')&&sprite&&{cue,sprite,session:state.session,tick:state.tick};
    },from).then(handle=>handle.jsonValue());
    assert.ok(data.cue.until>data.tick);
    assert.ok(data.sprite.w>0 && data.sprite.alpha>0);
    await page.waitForFunction(({cue,session})=>state.session===session&&state.tick>=cue.until&&
      !state.field.lines.some(l=>l.kind==='series_division'&&l.until===cue.until),data);
    assert.deepEqual(errors,[]);
    fs.writeFileSync(join(out,'series-division-cue.json'),JSON.stringify(data,null,2)+'\n');
    console.log('PASS Series division ring rendered in WebGL and expired on schedule');
    if(process.env.SESSION_MATRIX_CUE==='1'){
      const from=await page.evaluate(()=>{
        const render=G.render, spr=render.spr, marker=render.col('#94dccc');
        window.matrixCueSeen=[];
        render.spr=function(tile,x,y,w,h,angle,tint,alpha,...rest){
          if(tile===G.atlas.sprites.ring&&tint===marker&&window.matrixCueSeen.length<20){
            window.matrixCueSeen.push({x,y,w,alpha});
          }
          return spr.call(this,tile,x,y,w,h,angle,tint,alpha,...rest);
        };
        command('scenario',{case:{map:'campus',count:1,enemy:'matrix',wave:1,seed:211,difficulty:1}});
        return state.session;
      });
      const witness=await page.waitForFunction(from=>{
        if(state.session<=from)return false;
        const cue=state.field.lines.find(l=>l.kind==='matrix_shell');
        const sprite=window.matrixCueSeen.find(d=>cue&&d.x===cue.start[0]&&d.y===cue.start[1]);
        const children=state.enemies.filter(e=>e.art==='matrixelem').length;
        return sprite&&children===4&&{cue,sprite,children,tick:state.tick};
      },from);
      const observed=await witness.jsonValue();
      await witness.dispose();
      assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
      assert.deepEqual(errors,[]);
      fs.writeFileSync(join(out,'matrix-shell.json'),JSON.stringify(observed,null,2)+'\n');
      console.log('PASS Matrix resistance ring and four elements rendered in WebGL');
    }
    if(process.env.SESSION_INTEGRAL_CUE==='1'){
      const from=await page.evaluate(()=>{
        const render=G.render, spr=render.spr, marker=render.col('#ffd18d');
        window.integralCueSeen=[];
        render.spr=function(tile,x,y,w,h,angle,tint,alpha,...rest){
          if(tile===G.atlas.sprites.ring&&tint===marker&&window.integralCueSeen.length<20){
            window.integralCueSeen.push({x,y,w,alpha});
          }
          return spr.call(this,tile,x,y,w,h,angle,tint,alpha,...rest);
        };
        command('scenario',{case:{map:'campus',count:1,enemy:'integral',wave:1,seed:211,difficulty:1}});
        return state.session;
      });
      const witness=await page.waitForFunction(from=>{
        if(state.session<=from)return false;
        const cue=state.field.lines.find(l=>l.kind==='integral_charge');
        const sprite=window.integralCueSeen.find(d=>cue&&d.x===cue.start[0]&&d.y===cue.start[1]);
        return sprite&&state.bullets.length===0&&state.threats.length===0&&{cue,sprite,tick:state.tick};
      },from);
      const observed=await witness.jsonValue();
      await witness.dispose();
      assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
      assert.deepEqual(errors,[]);
      fs.writeFileSync(join(out,'integral-charge-cue.json'),JSON.stringify(observed,null,2)+'\n');
      console.log('PASS Integral charge ring rendered in WebGL before the attack');
    }
    for(const profile of [
      {flag:'SESSION_GRAPH_CUE',enemy:'graph',count:1,required:'graphnode',link:'graph_link',warningKind:'graph_warning',warningColor:'#ffb275',activeColor:'#ff536e',file:'graph-danger-visual.json'},
      {flag:'SESSION_ELECTRIC_LINK_CUE',enemy:'elecnode',count:2,required:'elecnode',link:'electric_link',warningKind:'electric_link_warning',warningColor:'#c3a6ff',activeColor:'#ff8bdf',file:'electrical-node-visual.json'},
      {flag:'SESSION_FOREIGN_KEY_CUE',enemy:'dbfkey',count:3,required:'dbfkey',link:'foreign_key_link',warningKind:'foreign_key_warning',warningColor:'#ecca87',activeColor:'#ff785f',file:'foreign-key-visual.json'},
      {flag:'SESSION_RAMUS_CUE',enemy:'ramus',count:1,required:'ramus_pair',link:'ramus_link',warningKind:'ramus_warning',warningColor:'#ecca87',activeColor:'#ff785f',file:'ramus-visual.json'}
    ].filter(x=>process.env[x.flag]==='1')){
      const from=await page.evaluate(({warningColor,activeColor,enemy,count,warningKind,link})=>{
        const before=state.session;
        const render=G.render, spr=render.spr;
        const colors=new Map([[render.col(warningColor),'warning'],[render.col(activeColor),'active']]);
        window.graphCueSeen={warning:[],active:[]};
        render.spr=function(tile,x,y,w,h,angle,tint,alpha,...rest){
          const kind=colors.get(tint);
          if(state.session>before&&tile===G.atlas.sprites.white&&kind&&w>20&&alpha>0.1&&window.graphCueSeen[kind].length<200
             &&state.field.lines.some(l=>l.kind===(kind==='warning'?warningKind:link)
                  && x===(l.start[0]+l.end[0])/2 && y===(l.start[1]+l.end[1])/2
                  && h===2*l.width)){
            window.graphCueSeen[kind].push({x,y,w,h,angle,alpha,tick:state.tick});
          }
          return spr.call(this,tile,x,y,w,h,angle,tint,alpha,...rest);
        };
        command('scenario',{case:{map:'campus',count,enemy,wave:1,seed:211,difficulty:1}});
        return before;
      },profile);
      const witness=await page.waitForFunction(({from,link,required})=>{
        if(state.session<=from)return false;
        const cue=state.field.lines.find(l=>l.kind===link);
        const seen=window.graphCueSeen;
        if(!cue||!state.enemies.some(e=>e.art===required))return false;
        for(const active of seen.active){
          const warning=seen.warning.find(w=>w.tick<active.tick&&active.tick-w.tick<60
              &&Math.hypot(w.x-active.x,w.y-active.y)<Math.max(14,active.w*.4));
          if(warning)return {cue,warning,active};
        }
        return false;
      },{from,...profile});
      const observed=await witness.jsonValue();
      await witness.dispose();
      assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
      assert.ok(observed.warning.tick<observed.active.tick);
      assert.deepEqual(errors,[]);
      fs.writeFileSync(join(out,profile.file),JSON.stringify(observed,null,2)+'\n');
      if(process.env.SESSION_CAPTURE_LINKS==='1'){
        await page.screenshot({path:join(out,profile.enemy+'-link.png')});
      }
      console.log('PASS '+profile.enemy+' warning precedes hostile link drawing in WebGL');
    }
    if(process.env.SESSION_MUCH_CUE==='1'){
      const from=await page.evaluate(()=>{
        const before=state.session,render=G.render, spr=render.spr, ring=G.atlas.sprites.ring;
        const tint=render.col('#edc28b');
        window.doughCueSeen=[];
        render.spr=function(tile,x,y,w,h,angle,color,alpha,...rest){
          if(state.session>before&&tile===ring&&tint===color&&alpha>0.4&&window.doughCueSeen.length<60){
            window.doughCueSeen.push({x,y,w,alpha,tick:state.tick});
          }
          return spr.call(this,tile,x,y,w,h,angle,color,alpha,...rest);
        };
        command('scenario',{case:{map:'campus',count:1,enemy:'much',wave:1,seed:211,difficulty:1}});
        return before;
      });
      const witness=await page.waitForFunction(from=>{
        if(state.session<=from)return false;
        const patch=state.field.dough?.find(d=>d.r===78);
        const painted=window.doughCueSeen.find(s=>patch&&s.x===patch.pos[0]&&s.y===patch.pos[1]);
        return painted&&{patch,painted,tick:state.tick};
      },from);
      const proof=await witness.jsonValue();
      await witness.dispose();
      assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
      assert.ok(proof.patch.until>proof.tick);
      assert.deepEqual(errors,[]);
      fs.writeFileSync(join(out,'much-dough-visual.json'),JSON.stringify(proof,null,2)+'\n');
      if(process.env.SESSION_CAPTURE_LINKS==='1')await page.screenshot({path:join(out,'much-dough.png')});
      console.log('PASS Much dough radius and visual cue in WebGL');
    }
    if(process.env.SESSION_RANDOM_CUE==='1'){
      const from=await page.evaluate(()=>{
        const render=G.render, draw=render.number, marker=render.col('#ff8b79');
        window.randomCueMode=[];
        render.number=function(value,x,y,size,color,alpha,...rest){
          if(value==='2'&&color===marker&&window.randomCueMode.length<20){
            window.randomCueMode.push({x,y,alpha});
          }
          return draw.call(this,value,x,y,size,color,alpha,...rest);
        };
        command('scenario',{case:{map:'campus',count:1,enemy:'randomvar',wave:1,seed:211,difficulty:1}});
        return state.session;
      });
      const witness=await page.waitForFunction(from=>{
        if(state.session<=from)return false;
        const cue=state.field.lines.find(l=>l.kind==='random_aimed');
        const rendered=window.randomCueMode.find(s=>cue&&s.x===cue.start[0]&&s.alpha>0);
        return rendered&&{cue,rendered,tick:state.tick};
      },from);
      const observed=await witness.jsonValue();
      await witness.dispose();
      assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
      assert.deepEqual(errors,[]);
      fs.writeFileSync(join(out,'random-variable-cue.json'),JSON.stringify(observed,null,2)+'\n');
      console.log('PASS Random Variable mode marker rendered in WebGL');
    }
  } finally {await browser.close();}
}
async function visual(url){
  const browser=await chromium.launch({headless:true,args:['--enable-unsafe-swiftshader']});
  const errors=[];
  try {
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)});
    page.on('response',r=>{if(r.status()>=400)errors.push(r.url()+' '+r.status())});
    page.setDefaultTimeout(7500);
    await page.goto(url);
    await page.waitForSelector('.slot');
    await page.screenshot({path:join(out,'lobby.png')});
    await page.locator('.slot').first().click();
    await page.click('#ready');
    await page.click('#start');
    await page.waitForSelector('#player');
    await page.keyboard.down('KeyD');
    await page.mouse.move(640,150);
    await page.mouse.down();
    await page.waitForFunction(()=>me.ammo<40 && me.x>2020);
    await page.mouse.up();
    await page.keyboard.up('KeyD');
    const before=await page.evaluate(()=>{
      const stamp={session:state.session,tick:state.tick,id:me.id,last:lastFrame};
      ws.close();
      return stamp;
    });
    await page.waitForFunction(old=>ws.readyState===WebSocket.OPEN&&state?.session===old.session&&
      me?.id===old.id&&state.tick>old.tick&&lastFrame>old.last&&config.map?.w>0,before);
    await page.reload();
    await page.waitForSelector('#player');
    page.on('dialog',d=>d.accept());
    await page.click('#back');
    await page.waitForSelector('#lobby');
    await page.goto(url+'?replay');
    await page.waitForSelector('#replay');
    assert.equal(await page.evaluate(()=>G.render.mode),'webgl2');
    assert.match(await page.textContent('#change'),/100 → 200/);
    const report={browser:browser.version(),headless:true,viewport:page.viewportSize(),presets:{}};
    for(const preset of ['high','medium','low']){
      await page.selectOption('#quality',preset);
      await page.waitForFunction(()=>G.render.inst>0);
      await page.waitForTimeout(300);
      await page.screenshot({path:join(out,preset+'.png')});
      report.presets[preset]=await page.evaluate(async()=>{
        const samples=[];
        let last=lastFrame;
        const start=last;
        while(last-start<3000){
          await new Promise(requestAnimationFrame);
          if(lastFrame>last){samples.push(lastFrame-last);last=lastFrame;}
        }
        const tail=[...samples].sort((a,b)=>b-a).slice(0,Math.ceil(samples.length/100));
        return {fps:samples.length*1000/(last-start),low1:tail.length*1000/tail.reduce((a,b)=>a+b,0),
          width:G.render.canvas.width,height:G.render.canvas.height,frameMs:samples};
      });
    }
    fs.writeFileSync(join(out,'profile.json'),JSON.stringify(report,null,2)+'\n');
    for(const label of ['Удар','Затухание','Завершение'])await page.selectOption('#frame',{label});
    await page.click('#preview');
    for (const [source,count] of Object.entries({wave:3,boss:5,shop:3,project:3})){
      await page.click('#sources [data-key='+source+']');
      assert.equal(await page.locator('#options button').count(),count);
      await page.locator('#options button').first().click();
      assert.ok(await page.textContent('#detail'));
      await page.screenshot({path:join(out,source+'.png')});
    }
    await page.keyboard.press('Escape');
    await page.click('#display summary');
    await page.selectOption('#fpsLimit','30');
    await page.selectOption('#sceneScale','0.5');
    await page.keyboard.press('Escape');
    await page.goto(url+'?replay&canvas');
    await page.waitForSelector('#replay');
    assert.equal(await page.evaluate(()=>G.render.mode),'canvas2d');
    assert.equal(await page.inputValue('#fpsLimit'),'30');
    assert.equal(await page.evaluate(()=>G.render.renderScale),0.5);
    await page.click('#display summary');
    await page.selectOption('#fpsLimit','0');
    await page.selectOption('#sceneScale','0');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(300);
    await page.screenshot({path:join(out,'canvas.png')});
    assert.deepEqual(errors,[]);
    console.log('PASS Chromium',browser.version(),'lobby, movement, firing, reload/resume, WebGL2 presets, replay, Canvas2D');
  } finally {await browser.close();}
}
(async()=>{
  const cursorDash=url=>require('./finish-cursor.cjs').cursorDash(url,join(out,'cursor-dash.json'));
  const observerHud=url=>require('./finish-hud-observer.cjs').observerHud(url,join(out,'observer-hud.json'));
  const controlMissiles=url=>require('./finish-autocomplete-control.cjs').controlMissiles(url,join(out,'control-missiles.json'));
  const controlSources=url=>require('./finish-autocomplete-controlled.cjs').controlSources(url,join(out,'control-sources.json'));
  const controlledConductor=url=>require('./finish-autocomplete-conductor.cjs').controlledConductor(url,join(out,'controlled-conductor.json'));
  const inheritedCritical=url=>require('./finish-autocomplete-inherited-crit.cjs').inheritedCritical(url,join(out,'inherited-critical.json'));
  const returnElectric=url=>require('./finish-autocomplete-return-electric.cjs').returnElectric(url,join(out,'return-electric.json'));
  const fullAutomation=url=>require('./finish-autocomplete-full-automation.cjs').fullAutomation(url,join(out,'full-automation.json'));
  const lastSignal=url=>require('./finish-autocomplete-last-signal.cjs').lastSignal(url,join(out,'last-signal.json'));
  const rewrittenElectric=url=>require('./finish-autocomplete-rewritten-electric.cjs').controlSources(url,join(out,'rewritten-electric.json'));
  const autoRepeat=url=>require('./finish-autocomplete-auto-repeat.cjs').autoRepeat(url,join(out,'auto-repeat.json'));
  const contextAura=url=>require('./finish-context-aura.cjs').contextAura(url,join(out,'context-aura.json'));
  const contextSupport=url=>require('./finish-context-support.cjs').supportAuras(url,join(out,'context-support.json'));
  const contextSoloSupport=url=>require('./finish-context-support.cjs').soloAura(url,join(out,'context-support-solo.json'));
  const contextAbsolute=url=>require('./finish-context-legends.cjs').contextLegends(url,join(out,'context-absolute.json'),[15]);
  const contextPusher=url=>require('./finish-context-pusher.cjs').contextPusher(url,join(out,'context-pusher.json'));
  const agentCombat=url=>require('./finish-orchestrator-combat.cjs').orchestratorCombat(url,join(out,'orchestrator-combat.json'));
  const scenarios=process.env.SESSION_ONLINE_WINDOWS_ONLY==='1'?[onlineMeasurementWindows]:process.env.SESSION_SHIELD_SMOKE==='1'?[sandboxBarrier]:
    process.env.SESSION_HUD_ABBA==='1'?[hudPerformanceABBA]:process.env.SESSION_SHAPED_LINK==='1'?[async url=>{
    const link=await require('./finish-shaped-link.cjs').shapedLink(url);
    try {
      await eightPages(link.url,true,link);
      fs.writeFileSync(join(out,'shaped-link.json'),JSON.stringify({
        conditions:link.conditions,traffic:link.stats,
        sandboxTargets:Number(process.env.SESSION_SHAPED_TARGETS||0),active:process.env.SESSION_SHAPED_ACTIVE==='1'
      },null,2)+'\n');
    } finally {await link.close();}
  }]:process.env.SESSION_CONTEXT_DELTAS==='1'?[contextDeltas,deltas,mixedFrontFormats]:process.env.SESSION_EIGHT_PROCESSES==='1'?[cursorDash,observerHud,controlMissiles,controlSources,controlledConductor,inheritedCritical,returnElectric,fullAutomation,lastSignal,rewrittenElectric,autoRepeat,contextAura,contextSupport,contextSoloSupport,contextAbsolute,contextPusher,agentCombat,onlineMeasurementWindows,url=>eightPages(url,true)]:process.env.SESSION_EIGHT_CONTEXTS==='1'?[url=>eightPages(url)]:process.env.SESSION_SPECIALISTS==='1'?[specialists]:process.env.SESSION_MAPS_MODES==='1'?[mapsAndModes]:process.env.SESSION_WINDOWS_TAIL==='1'?[mapsAndModes,visual,seriesDivisionCue,url=>eightPages(url,process.env.SESSION_ISOLATE_CLIENTS==='1')]:process.env.SESSION_SERIES_CUE==='1'?[seriesDivisionCue]:[cursorDash,observerHud,controlMissiles,controlSources,controlledConductor,inheritedCritical,returnElectric,fullAutomation,lastSignal,rewrittenElectric,autoRepeat,contextAura,contextSupport,contextSoloSupport,contextAbsolute,contextPusher,agentCombat,network,onlineMeasurementWindows,deltas,contextDeltas,mixedFrontFormats,mixedSession,specialists,mapsAndModes,visual,seriesDivisionCue,url=>eightPages(url,process.env.SESSION_ISOLATE_CLIENTS==='1')];
  const mapsIndex=scenarios.indexOf(mapsAndModes);
  if(mapsIndex!==-1)scenarios.splice(mapsIndex,0,sandboxBarrier);
  const tailErrors=[];
  for(const test of scenarios){
    const [server,url]=await boot();
    try {await test(url);} catch(err){
      // Every scenario starts a fresh server. Keep gathering independent
      // evidence after a failed assertion, but fail the overall job.
      console.error('Independent v2 scenario failed:',test.name||'eightPages',err);
      tailErrors.push(err);
    } finally {server.kill();}
  }
  if(tailErrors.length)throw new AggregateError(tailErrors,'Independent v2 regressions failed');
})().catch(err=>{console.error(err);process.exitCode=1;});
