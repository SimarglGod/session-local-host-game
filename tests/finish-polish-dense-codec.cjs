// Real host, 8 sockets and legacy reconnect during the same ongoing wave.
// Compare actual server line/EnemyView values bit-for-bit at server f32
// precision, then verify spectral state on actual delta ticks.
const {spawn}=require('node:child_process'),{once}=require('node:events');
const {resolve,join}=require('node:path'),fs=require('node:fs'),assert=require('node:assert/strict');
const restore=require('../public/v2/snapshot.js'),{snapshotBytes,decodeSnapshot}=restore;
const enc=x=>Buffer.from(JSON.stringify(x)),delay=ms=>new Promise(r=>setTimeout(r,ms));
const wait=async(fn,why,limit=20000)=>{const end=Date.now()+limit;while(Date.now()<end){const v=fn();if(v)return v;await delay(25);}throw Error('Timeout '+why);};
const flags={v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true,binary_moving:true,binary_lines:true,binary_enemies:true,binary_xor_moving:true};
const normLine=l=>({start:l.start.map(Math.fround),end:l.end.map(Math.fround),width:Math.fround(l.width),kind:l.kind,until:l.until});
const normEnemy=e=>({id:e.id,x:Math.fround(e.x),y:Math.fround(e.y),r:Math.fround(e.r),hp:Math.fround(e.hp),max_hp:Math.fround(e.max_hp),protection:{shield:Math.fround(e.protection.shield),immune_until:e.protection.immune_until},art:e.art,boss:e.boss,elite:e.elite,spectral:!!e.spectral,spawn_tick:e.spawn_tick,spawn_pos:e.spawn_pos.map(Math.fround)});
const tags=raw=>{const ts=[];while([11,12,13,10,7,9].includes(raw[0])){const tag=raw[0],n=new DataView(raw.buffer,raw.byteOffset,raw.byteLength).getUint32(1,true);ts.push(tag);raw=raw.subarray(5+n*({11:25,12:46,13:24,10:24,7:16,9:12}[tag]));}return ts;};
// Corrupt counts, dictionaries, flags and mismatched bases must not
// turn into trusted rows or recurse through duplicate wrappers.
{
 const decode=bytes=>decodeSnapshot(bytes,new TextDecoder());
 const line=Buffer.alloc(30);line[0]=11;line.writeUInt32LE(1,1);
 const message={op:'full',field:{lines:[],line_kinds:['wall']}};
 assert.equal(decode(Buffer.concat([line,enc(message)])).field.lines[0].kind,'wall');
 const wrong=Buffer.from(line);wrong[29]=1;
 assert.throws(()=>decode(Buffer.concat([wrong,enc(message)])),/bad line row/);
 assert.throws(()=>decode(Buffer.concat([line,line,enc(message)])),/bad line count/);
 assert.throws(()=>decode(Buffer.concat([line,enc({op:'full',field:{lines:[],line_kinds:['wall','wall']}})])),/missing line table/);
 const enemy=Buffer.alloc(51);enemy[0]=12;enemy.writeUInt32LE(1,1);enemy.writeUInt32LE(71,5);enemy[50]=8;
 assert.throws(()=>decode(Buffer.concat([enemy,enc({op:'full',enemies:[],enemy_arts:['phantom']})])),/bad enemy row/);
 const xor=Buffer.alloc(29);xor[0]=13;xor.writeUInt32LE(1,1);
 assert.throws(()=>decode(Buffer.concat([xor,xor,enc({op:'delta',moving:[]})])),/bad XOR count/);
 const patch=decode(Buffer.concat([xor,enc({op:'delta',session:1,base_id:4,tick:8,moving:[],field:{},enemies:[],bullets:[],gone:[]})]));
 assert.equal(restore({session:1,snapshot_id:5,tick:4},patch,64),null);
}
(async()=>{
 const output=resolve(process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-dense-codec');fs.mkdirSync(output,{recursive:true});
 const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{windowsHide:true,cwd:process.argv[3]||process.cwd()}),all=[];
 const url=String((await once(server.stdout,'data'))[0]).trim().split(' ').pop().replace('http:','ws:').replace('/v2/','/ws');
 const send=(p,session,op,extra={})=>p.ws.send(enc({session,command:{op,...extra}}));
 const connect=async (modern,token)=>{
  const ws=new WebSocket(url);ws.binaryType='arraybuffer';const p={ws,modern,hello:null,state:null,frames:[],errors:[],mismatches:0};all.push(p);
  ws.onmessage=e=>{try{const raw=snapshotBytes(e.data),msg=decodeSnapshot(raw,new TextDecoder());
   if(msg.op==='welcome'){p.hello=msg;return;}if(msg.op==='error'){p.errors.push(msg.code);return;}
   if(!['full','delta'].includes(msg.op))return;
   const ts=tags(raw);if(!modern&&ts.some(t=>[11,12,13].includes(t)))throw Error('new tag on legacy peer');
   const next=restore(p.state,msg,p.hello.hz);if(!next){p.mismatches++;return;}p.state=next;
   p.frames.push({tick:next.tick,session:next.session,op:msg.op,tags:ts,lines:next.field.lines.length,spectral:next.enemies.map(e=>!!e.spectral),...(next.session===3&&next.field.lines.length>=32?{geometry:next.field.lines.map(normLine),population:next.enemies.map(normEnemy)}:{})});
   if(p.frames.length>1200)p.frames.shift();
  }catch(err){p.errors.push(err.message);}};
  await once(ws,'open');ws.send(enc({...modern?flags:{v:8},...token?{token}:{}}));await wait(()=>p.hello&&p.state,'join');return p;
 };
 try {
  const peers=[];for(let i=0;i<8;i++)peers.push(await connect(true));const host=peers[0];
  send(host,1,'configure',{map:'campus',mode:'sandbox'});await wait(()=>peers.every(p=>p.state?.mode==='sandbox'),'sandbox');
  for(let i=0;i<8;i++){send(peers[i],1,'select',{class:host.hello.classes[i]});await wait(()=>peers[i].state.players.find(q=>q.id===peers[i].hello.id)?.class===i,'class '+i);send(peers[i],1,'ready',{value:true});}
  await wait(()=>host.state.players.every(p=>p.ready),'ready');send(host,1,'start');await wait(()=>host.state.session===2&&host.state.phase==='practice','start');
  const player=host.state.players[0];
  send(host,2,'scenario',{case:{map:'campus',enemy:'ramus',count:96,wave:30,difficulty:1,seed:77,point:[player.x,player.y-140],hp:1000000,stationary:false,attack:0}});
  await wait(()=>peers.every(p=>p.state.session===3&&p.state.enemies.length>=96),'96 enemies');
  try{await wait(()=>peers.every(p=>p.frames.some(f=>f.session===3&&f.tags.includes(11)&&f.tags.includes(13)&&f.lines>=32)),'actual line and XOR tables',15000);}catch(err){console.error('codec diagnostic',peers.map(p=>({tick:p.state?.tick,phase:p.state?.phase,maxLines:Math.max(...p.frames.map(f=>f.lines)),tags:[...new Set(p.frames.flatMap(f=>f.tags))],errors:p.errors,mismatches:p.mismatches})));throw err;}
  const token=peers[7].hello.token;
  assert.ok(peers.every(p=>p.frames.some(f=>f.session===3&&f.tags.includes(12)&&f.op==='full')));
  const sameTick=async (a,b,tag,why)=>{
    const pair=await wait(()=>{
      for(const q of b.frames.slice().reverse()){
        if(q.session!==3||!q.geometry||!tag(q))continue;
        const r=a.frames.find(f=>f.session===3&&f.tick===q.tick&&f.geometry&&tag(f));
        if(r)return [r,q];
      }
      return null;
    },why,10000);
    assert.deepEqual(pair[0].geometry,pair[1].geometry);
    assert.deepEqual(pair[0].population,pair[1].population);
    return {tick:pair[0].tick,lines:pair[0].lines,enemies:pair[0].population.length};
  };
  const modernWitness=await sameTick(host,peers[7],f=>f.tags.includes(11)&&f.tags.includes(13),'same modern exact tick');
  peers[7].ws.close();await wait(()=>!host.state.players.find(q=>q.id===peers[7].hello.id).online,'old socket offline');
  const legacy=await connect(false,token);
  const legacyWitness=await sameTick(host,legacy,f=>!f.tags.some(t=>[11,12,13].includes(t)),'same legacy exact tick');
  legacy.ws.close();await wait(()=>!host.state.players.find(q=>q.id===legacy.hello.id).online,'legacy offline');
  const upgraded=await connect(true,token);peers[7]=upgraded;
  const upgradeWitness=await sameTick(host,upgraded,f=>f.tags.includes(11)&&f.tags.includes(13),'same upgraded exact tick');
  // An old full-only reconnect gives an independent reference of real
  // materialization as the new clients process deltas.
  upgraded.ws.close();await wait(()=>!host.state.players.find(q=>q.id===upgraded.hello.id).online,'upgrade offline');
  const ref=await connect(false,token);peers[7]=ref;
  send(host,3,'scenario',{case:{map:'campus',enemy:'phantom',count:1,wave:10,difficulty:1,seed:77,point:[player.x,player.y-140],hp:1000000,stationary:false}});
  await wait(()=>host.state.session===4&&ref.state.session===4,'phantom scenario');
  await wait(()=>{const frames=host.frames.filter(f=>f.session===4&&f.op==='delta'&&f.spectral.length===1);return frames.some(f=>f.spectral[0])&&frames.some(f=>!f.spectral[0]);},'real spectral transitions',30000);
  const matches=[];for(const f of host.frames.filter(f=>f.session===4&&f.op==='delta')){const r=ref.frames.find(r=>r.session===4&&r.tick===f.tick&&r.spectral.length===1);if(r){assert.deepEqual(f.spectral,r.spectral);matches.push({tick:f.tick,spectral:f.spectral[0]});}}
  assert.ok(matches.some(x=>x.spectral)&&matches.some(x=>!x.spectral),'matching full and delta both states');
  assert.ok(all.every(p=>!p.errors.length&&!p.mismatches),JSON.stringify(all.map(p=>({errors:p.errors,mismatches:p.mismatches}))));
  const witness={modernWitness,legacyWitness,upgradeWitness,slots:8,legacyRestored:true,upgraded:true,spectralMatches:matches,peers:all.map(p=>({modern:p.modern,frames:p.frames.length,tag11:p.frames.filter(f=>f.tags.includes(11)).length,tag12:p.frames.filter(f=>f.tags.includes(12)).length,tag13:p.frames.filter(f=>f.tags.includes(13)).length,errors:p.errors,mismatches:p.mismatches}))};
  fs.writeFileSync(join(output,'witness.json'),JSON.stringify(witness,null,2)+'\n');console.log('PASS exact live line/enemy/XOR tables, legacy fallback/reconnect, both real spectral states',witness);
 }finally{for(const p of all)p.ws.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1;});
