// Observe the Cursor's natural move, warning, dash, and an actual dodge on the built server.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,dirname}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const cases=['stay','dodge','interrupt'];
async function cursorDash(url,output=process.env.SESSION_CURSOR_OUTPUT||'tests/_browser/cursor/cursor-dash.json'){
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
      send(session-1,'scenario',{case:{map:'campus',count:1,wave:1,difficulty:1,enemy:'cursor',
        trace:true,seed:211,hp:name==='interrupt'?1:100}});
      const warning=await read(s=>s.session===session&&s.field?.lines.some(l=>l.kind==='roll'));
      const e=warning.enemies[0],p=warning.players[0];
      const line=warning.field.lines.find(l=>l.kind==='roll');
      const heading=Math.atan2(e.y-p.y,e.x-p.x);
      assert.equal(line.until,108);
      assert.ok(warning.tick>=76&&warning.tick<=82);
      if (name!=='stay'){
        send(session,'input',{seq:1,dx:name==='dodge'?1:0,dy:name==='dodge'?-1:0,
          angle:heading,fire:name==='interrupt',reload:false});
      }
      await read(s=>s.session===session&&s.tick>=132&&s.players);
      const samples=messages.filter(s=>s.session===session&&s.field&&s.tick<=132)
        .map(s=>({tick:s.tick,cursor:s.enemies.length?[s.enemies[0].x,s.enemies[0].y]:null,
          player:[s.players[0].x,s.players[0].y],hp:s.players[0].hp,
          warning:s.field.lines.some(l=>l.kind==='roll')}));
      const telegraph=samples.filter(s=>s.warning&&s.cursor);
      assert.ok(telegraph.length>=3, name);
      assert.ok(telegraph.every(s=>s.cursor[0]===e.x&&s.cursor[1]===e.y));
      const steps=samples.slice(1).flatMap((b,j)=>{
        const a=samples[j];
        return a.cursor&&b.cursor&&b.tick>a.tick?[{
          tick:b.tick,unitsPerSecond:64*Math.hypot(b.cursor[0]-a.cursor[0],b.cursor[1]-a.cursor[1])/(b.tick-a.tick)
        }]:[];
      });
      const firstHit=samples.find(s=>s.hp<100);
      const peak=Math.max(...steps.map(s=>s.unitsPerSecond));
      const death=samples.find(s=>!s.cursor)?.tick??null;
      if(name==='stay'){
        assert.ok(Math.abs(peak-760)<0.02);
        assert.ok(firstHit&&firstHit.tick>=114&&firstHit.tick<=118);
        assert.ok(Math.abs(firstHit.hp-88.181816)<0.001);
      }else if(name==='dodge'){
        assert.ok(Math.abs(peak-760)<0.02);
        assert.equal(firstHit,undefined);
        assert.ok(Math.hypot(samples.at(-1).player[0]-p.x,samples.at(-1).player[1]-p.y)>50);
      }else{
        assert.ok(death&&death<line.until,`kill: ${death}, deadline: ${line.until}`);
        assert.equal(firstHit,undefined);
        assert.ok(peak<200,'killed Cursor cannot dash');
        assert.ok(!samples.some(s=>s.tick>=death&&s.warning),'dead Cursor must clear its warning immediately');
      }
      report.push({name,warningObserved:warning.tick,dashStart:line.until,peakSpeed:peak,death,
        hit:firstHit??null,warningAfterDeath:death!==null&&samples.some(s=>s.tick>=death&&s.warning),samples});
    }
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    console.log(report.map(({name,warningObserved,peakSpeed,death,hit,warningAfterDeath})=>
      ({name,warningObserved,peakSpeed,death,hit:hit?.hp,warningAfterDeath})));
  } finally {ws.close();}
}
module.exports={cursorDash};
if(require.main===module){
  (async()=>{
    const exec=resolve(process.argv[2]);
    const server=spawn(exec,['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try {
      const [data]=await once(server.stdout,'data');
      await cursorDash(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(e=>{console.error(e);process.exitCode=1;});
}
