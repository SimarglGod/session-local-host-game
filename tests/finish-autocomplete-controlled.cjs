// Observe actual controlled-enemy attacks triggered by Skip.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=[
  {name:'no-skip-card',cards:[],enemy:'reptiloid'},
  {name:'ordinary',cards:[['autocomplete.wave.043',1]],enemy:'reptiloid'},
  {name:'time',cards:[['autocomplete.wave.043',1],['autocomplete.wave.046',2]],enemy:'reptiloid'},
  {name:'power',cards:[['autocomplete.wave.043',1],['autocomplete.wave.048',1]],enemy:'reptiloid'},
  {name:'frequency',cards:[['autocomplete.wave.043',1],['autocomplete.wave.049',1]],enemy:'reptiloid'},
  {name:'distributed',cards:[['autocomplete.wave.043',1],['autocomplete.wave.051',1]],enemy:'reptiloid'},
  {name:'elite',cards:[['autocomplete.wave.043',1]],enemy:'much'},
  {name:'elite-full-leak',cards:[['autocomplete.wave.043',1],['common.wave.004',5]],enemy:'much'},
  {name:'elite-half-inheritance',cards:[['autocomplete.wave.043',1],['common.wave.004',5],['autocomplete.wave.052',1]],enemy:'much'},
  {name:'opening-leak',cards:[['autocomplete.wave.043',1],['common.wave.006',4]],enemy:'reptiloid'},
  {name:'opening-half-inheritance',cards:[['autocomplete.wave.043',1],['common.wave.006',4],['autocomplete.wave.052',1]],enemy:'reptiloid'},
];
async function controlSources(url,output=process.env.SESSION_CONTROL_OUTPUT||'tests/_browser/autocomplete/control-sources.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:4,wave:1,difficulty:1,enemy:c.enemy,
        trace:true,stationary:true,seed:211,hp:1000,armor:0,point:[2300,2160]}});
      send(session,'pause',{value:true});
      for(const [talent,level] of c.cards)send(session,'level',{player:hello.id,talent,level,prepare:false});
      const ready=await read(s=>s.session===session&&s.paused&&s.players&&c.cards.every(([talent,level])=>s.players[0].levels[talent]===level));
      send(session,'pause',{value:false});
      send(session,'input',{dx:0,dy:0,fire:false,reload:false,angle:0,seq:1,shift:true});
      const start=await read(s=>s.session===session&&s.tick>=ready.tick+4&&s.field);
      const end=await read(s=>s.session===session&&s.tick>=ready.tick+78&&s.field);
      send(session,'pause',{value:true});
      await read(s=>s.session===session&&s.paused);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const impacts=trace.events.filter(r=>r.tick<=end.tick&&r.kind==='impact')
        .map(({tick,attack,executor,target,hp})=>({tick,attack,executor,target,hp}));
      const row={...c,initialTick:ready.tick,control:start.field.controlled,positions:start.enemies.map(e=>({id:e.id,x:e.x,y:e.y})),
        finalHp:end.enemies.map(e=>({id:e.id,hp:e.hp})),impacts};
      report.push(row);
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    const byName=Object.fromEntries(report.map(r=>[r.name,r]));
    const hits=name=>byName[name].impacts;
    const power=(name,want)=>{
      const rows=hits(name);
      assert.equal(rows.length,6,name);
      for(const row of rows)assert.ok(Math.abs(row.hp-want)<0.002,`${name} expected ${want}, actual ${row.hp}`);
    };
    assert.deepEqual(byName['no-skip-card'].control,{});
    assert.equal(hits('no-skip-card').length,0);
    for(const name of Object.keys(byName).filter(n=>n!=='no-skip-card')){
      assert.equal(Object.keys(byName[name].control).length,3,name);
      assert.equal(new Set(hits(name).map(h=>h.target)).size,1,name);
    }
    const duration=name=>Object.values(byName[name].control)[0]-hits(name)[0].tick;
    assert.equal(duration('ordinary'),192);
    assert.equal(duration('time'),320);
    assert.equal(duration('elite'),96);
    const interval=name=>hits(name)[3].tick-hits(name)[0].tick;
    assert.equal(interval('ordinary'),64);
    assert.equal(interval('frequency'),52);
    power('ordinary',24);
    power('power',31.2);
    power('distributed',26.4);
    power('elite',24);
    power('elite-full-leak',24);
    power('elite-half-inheritance',36);
    power('opening-leak',24);
    power('opening-half-inheritance',36);
    assert.ok(hits('ordinary').every(h=>h.attack==='controlled'&&Object.hasOwn(byName.ordinary.control,h.executor)));
    assert.equal(new Set(hits('ordinary').map(h=>h.executor)).size,3);
    console.log('PASS Autocomplete controlled attacks: three sources, power, cooldown and exact inherited share');
  } finally {ws.close();}
}
module.exports={controlSources};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await controlSources(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
