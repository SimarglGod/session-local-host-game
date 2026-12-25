// Live server states, rendered through the shipped gauges module with a Canvas2D spy.
const {once}=require('node:events');
const {spawn}=require('node:child_process');
const {resolve,join,dirname}=require('node:path');
const fs=require('node:fs');
const vm=require('node:vm');
const assert=require('node:assert/strict');
const {snapshotBytes,decodeSnapshot}=require('../public/v2/snapshot.js');
const wsConnect=async url=>{
  const ws=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
  ws.binaryType='arraybuffer';
  const queue=[];
  const write=o=>ws.send(Buffer.from(JSON.stringify(o)));
  ws.onmessage=e=>{const s=decodeSnapshot(snapshotBytes(e.data),new TextDecoder());queue.push(s);};
  await once(ws,'open');write({v:8});
  const read=async match=>{
    const end=Date.now()+6500;
    while(Date.now()<end){
      const index=queue.findIndex(match);
      if(index!==-1) return queue.splice(0,index+1).pop();
      await new Promise(r=>setTimeout(r,5));
    }
    throw new Error(JSON.stringify(queue.slice(-5).map(s=>[s.op,s.code,s.tick,s.session,s.players?.map(p=>p.hp),s.phase,s.enemies?.length])));
  };
  return {ws,send:(session,op,extra={})=>write({session,command:{op,...extra}}),read,hello:await read(s=>s.id)};
};
function canvasProbe(){
  const ink=[];
  const surface={hidden:true,setAttribute(){}};
  const painter=new Proxy({fillText(value,x,y){ink.push({value,x,y});}},{get(target,key){return target[key]??(()=>{});}});
  surface.getContext=()=>painter;
  const sandbox={document:{getElementById:()=>surface},Scene:{colors:Array(8).fill('#fff')},
    activePhase:s=>!!s&&['practice','shop','countdown','reward','vote'].includes(s.phase),
    devicePixelRatio:1,Comms:{hints:s=>s},performance:{now:()=>1000}};
  const root=join(__dirname,'..','public','v2','gauges.js');
  const gauges=vm.runInNewContext(fs.readFileSync(root,'utf8')+'\nGauges;',sandbox);
  return (s,p)=>{
    ink.length=0;
    if(s.phase==='practice')gauges.sync(s,p,'');
    gauges.paint(1000,s,p,64,true);
    return {hidden:surface.hidden,labels:ink.map(l=>l.value)};
  };
}
async function observerHud(url,output=process.env.SESSION_OBSERVER_OUTPUT||'tests/_browser/observer/observer-hud.json'){
  const paint=canvasProbe();
  const report={};
  let a,b;
  try {
    a=await wsConnect(url);b=await wsConnect(url);
    a.send(1,'configure',{map:'campus',mode:'sandbox'});
    await b.read(s=>s.mode==='sandbox');
    a.send(1,'select',{class:'autocomplete'});b.send(1,'select',{class:'spammer'});
    a.send(1,'ready',{value:true});b.send(1,'ready',{value:true});
    await a.read(s=>s.players?.length===2&&s.players.every(p=>p.ready));
    a.send(1,'start');
    const base=await a.read(s=>s.phase==='practice');
    const self=s=>s.players?.find(p=>p.id===a.hello.id);
    const peer=s=>s.players?.find(p=>p.id===b.hello.id);
    a.send(base.session,'scenario',{case:{map:'campus',count:12,wave:1,difficulty:3,enemy:'antilev',
      trace:true,stationary:false,seed:211,hp:1000,point:[2075,2140]}});
    let s=await a.read(s=>s.session>base.session&&s.players&&s.enemies?.length===12);
    const session=s.session;
    a.send(session,'input',{seq:1,dx:0,dy:0,angle:0,fire:true,reload:false});
    b.send(session,'input',{seq:1,dx:0,dy:1,angle:0,fire:false,reload:false});
    s=await a.read(s=>s.session===session&&self(s)?.missiles===2&&self(s).gauges.bars.length===1);
    report.charging={tick:s.tick,bar:self(s).gauges.bars[0],...paint(s,self(s))};
    assert.equal(report.charging.hidden,false);
    assert.ok(report.charging.labels.includes('Ракетные ячейки'));
    assert.ok(report.charging.labels.includes('2 / 3'));
    a.send(session,'input',{seq:2,dx:0,dy:0,angle:0,fire:false,reload:false});
    s=await a.read(s=>s.session===session&&self(s)?.hp<=0);
    report.observing={tick:s.tick,phase:s.phase,hp:self(s).hp,peerHp:peer(s).hp,
      serverBars:self(s).gauges.bars,...paint(s,self(s))};
    assert.equal(s.phase,'practice');
    assert.ok(peer(s).hp>0);
    assert.equal(self(s).gauges.bars.length,1);
    assert.equal(report.observing.hidden,true);
    assert.deepEqual(report.observing.labels,[]);
    a.send(session,'lobby',{confirm:true});
    s=await a.read(s=>s.phase==='lobby'&&s.session>session);
    report.lobby={session:s.session,...paint(s,self(s))};
    assert.equal(report.lobby.hidden,true);
    assert.deepEqual(report.lobby.labels,[]);
    a.send(s.session,'select',{class:'patcher'});a.send(s.session,'ready',{value:true});
    b.send(s.session,'ready',{value:true});
    s=await a.read(s=>s.phase==='lobby'&&s.players?.every(p=>p.ready));
    a.send(s.session,'start');
    s=await a.read(s=>s.phase==='practice'&&s.session>session&&self(s).class===7&&s.tick===0);
    report.newClass={session:s.session,tick:s.tick,class:self(s).class,hp:self(s).hp,
      ammo:self(s).ammo,cap:self(s).gauges.cap,bars:self(s).gauges.bars,...paint(s,self(s))};
    assert.equal(self(s).ammo,30);
    assert.deepEqual(self(s).gauges.bars,[]);
    assert.equal(report.newClass.hidden,false);
    assert.ok(report.newClass.labels.includes('ЛКМ · Обычные'));
    assert.ok(report.newClass.labels.includes('ПКМ · Мутаген'));
    assert.ok(report.newClass.labels.includes('0 / 30'));
    assert.deepEqual(self(s).gauges.experiment,[0,30]);
    assert.equal(self(s).gauges.experiment_held??false,false);
    assert.ok(!report.newClass.labels.includes('Ракетные ячейки'));
    fs.mkdirSync(dirname(output),{recursive:true});
    fs.writeFileSync(output,JSON.stringify(report,null,2)+'\n');
    assert.ok(report.newClass.labels.includes('30 / 30'),
      'the first running frame after a class change must already show 30 / 30, saw '+report.newClass.labels.join(' | '));
    console.log('PASS observer HUD: old timer hidden, new class correct from tick zero');
  } finally {a?.ws.close();b?.ws.close();}
}
module.exports={observerHud};
if(require.main===module){
  (async()=>{
    const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
    try{
      const [data]=await once(server.stdout,'data');
      await observerHud(String(data).trim().split(' ').pop());
    } finally {server.kill();}
  })().catch(err=>{console.error(err);process.exitCode=1;});
}
