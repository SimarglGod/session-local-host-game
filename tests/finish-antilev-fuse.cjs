// Observe the Antilev fuse, live explosion, dodge and interrupted warning.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=['stay','dodge','interrupt'];
async function antilevFuse(url,output=process.env.SESSION_ANTILEV_OUTPUT||'tests/_browser/antilev/fuse.json'){
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  try {
    ws.binaryType='arraybuffer';
    const queue=[];
    const send=(session, op, extra={})=>ws.send(Buffer.from(JSON.stringify({session,command:{op,...extra}})));
    const messages=[];
    ws.onmessage=e=>{
      const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());
      queue.push(s);messages.push(s);
    };
    await once(ws,'open');
    ws.send(Buffer.from(JSON.stringify({v:8})));
    const read=async match=>{
      const end=Date.now()+6000;
      while(Date.now()<end){
        const index=queue.findIndex(match);
        if(index!==-1) return queue.splice(0,index+1).pop();
        await new Promise(r=>setTimeout(r,5));
      }
      throw new Error(JSON.stringify(queue.slice(-4).map(s=>[s.op,s.code,s.tick,s.session,s.enemies?.length])));
    };
    const hello=await read(s=>s.id);
    send(1,'configure',{map:'campus',mode:'sandbox'});
    await read(s=>s.mode==='sandbox');
    send(1,'select',{class:'spammer'});send(1,'ready',{value:true});
    await read(s=>s.players?.find(p=>p.id===hello.id&&p.ready));
    send(1,'start');
    const base=await read(s=>s.phase==='practice');
    const report=[];
    for (const [i,name] of cases.entries()){
      const session=base.session+i+1;
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'antilev',
        trace:true,seed:211,hp:name==='interrupt'?1:1000,point:[2075,2140]}});
      const warning=await read(s=>s.session===session&&s.enemies?.length&&s.threats?.length);
      const e=warning.enemies[0],p=warning.players[0];
      const hazard=warning.threats.find(t=>t.source===e.id);
      if(name!=='stay'){
        const angle=Math.atan2(e.y-p.y,e.x-p.x);
        send(session,'input',{seq:1,dx:name==='dodge'?-1:0,dy:0,angle,fire:name==='interrupt',reload:false});
      }
      const last=await read(s=>s.session===session&&s.tick>=hazard.fade+3&&s.players);
      send(session,'report');
      const trace=await read(s=>s.session===session&&s.op==='lab_report');
      const samples=messages.filter(s=>s.session===session&&s.players&&s.tick<=last.tick).map(s=>({
        t:s.tick,enemy:s.enemies.some(q=>q.id===e.id)?[s.enemies.find(q=>q.id===e.id).x,s.enemies.find(q=>q.id===e.id).y]:null,
        hp:s.players[0].hp,player:[s.players[0].x,s.players[0].y],warning:s.threats?.some(q=>q.id===hazard.id)
      }));
      const firstHit=samples.find(s=>s.hp<100);
      const died=samples.find(s=>s.t>warning.tick&&s.enemy===null);
      const signalled=samples.filter(s=>s.warning&&s.t>=warning.tick&&s.t<hazard.active&&s.enemy!==null);
      report.push({name,warningObserved:warning.tick,hazard,warningStationary:signalled.length>1&&signalled.every(s=>s.enemy[0]===e.x&&s.enemy[1]===e.y),
        hit:firstHit??null,death:died?.t??null,warningAfterDeath:died&&samples.some(s=>s.t>=died.t&&s.warning),
        finalBase:last.objectives.filter(o=>o.critical).map(o=>o.hp),
        lastPlayer:samples.at(-1),events:trace.events.map(x=>[x.kind,x.tick]).slice(0,20)});
    }
    const [stay,dodge,interrupt]=report;
    assert.ok(report.every(r=>r.warningStationary&&r.hazard.r===120&&
      r.hazard.active-r.warningObserved>=58&&r.hazard.active-r.warningObserved<=61));
    assert.ok(stay.hit&&Math.abs(stay.hit.hp-76.86363)<0.002);
    assert.ok(stay.events.some(([kind,tick])=>kind==='player_hit'&&tick===stay.hazard.active));
    assert.ok(stay.death>=stay.hazard.active&&stay.death<=stay.hazard.active+4);
    assert.equal(dodge.hit,null);
    assert.ok(dodge.lastPlayer.player[0]<stay.lastPlayer.player[0]-100);
    assert.equal(interrupt.hit,null);
    assert.ok(interrupt.death<interrupt.hazard.active);
    assert.equal(interrupt.warningAfterDeath,false);
    assert.ok(report.every(r=>r.finalBase[0]===500));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log('PASS Antilev: fuse, damage, dodge and early cancellation');
  } finally {ws.close();}
}
module.exports={antilevFuse};
if(require.main===module){
  (async()=>{
    const exec=resolve(process.argv[2]);
    const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try {
      const [data]=await once(server.stdout,'data');
      await antilevFuse(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(e=>{console.error(e);process.exitCode=1;});
}
