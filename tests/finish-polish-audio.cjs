// Bounded event routing: deterministic clock test and real Chromium
// AudioContext fed by actual game packets after actual pointer input.
const {chromium}=require('playwright'),{spawn}=require('node:child_process'),{once}=require('node:events');
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),vm=require('node:vm');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-audio';
fs.mkdirSync(out,{recursive:true});
const source=fs.readFileSync(path.resolve(__dirname,'../public/v2/audio.js'),'utf8');
function mockAudio(){
  let now=0,contexts=0,starts=0,maxSimultaneous=0;const nodes=[];
  class FakeOsc{
    constructor(){this.frequency={setValueAtTime(){},exponentialRampToValueAtTime(){}};this.end=Infinity;this.started=false;this.done=false;}
    connect(){} disconnect(){}
    start(t){this.started=true;this.startAt=t;starts++;maxSimultaneous=Math.max(maxSimultaneous,nodes.filter(n=>n.started&&!n.done&&n.end>now).length);}
    stop(t){this.end=t;if(t<=now){this.done=true;this.onended?.();}}
  }
  class FakeAudio{
    constructor(){contexts++;this.state='running';this.destination={};}
    get currentTime(){return now;}
    createOscillator(){const n=new FakeOsc();nodes.push(n);return n;}
    createGain(){return {gain:{setValueAtTime(){},linearRampToValueAtTime(){},exponentialRampToValueAtTime(){}},connect(){},disconnect(){}};}
    async resume(){this.state='running';}
  }
  const controls={sound:{value:'0',listeners:{},addEventListener(k,fn){this.listeners[k]=fn;}},soundMode:{value:'important',listeners:{},addEventListener(k,fn){this.listeners[k]=fn;}}};
  const saved={};
  const ctx=vm.createContext({window:{AudioContext:FakeAudio,addEventListener(){}},AudioContext:FakeAudio,document:{getElementById:id=>controls[id]},localStorage:{getItem:k=>saved[k]||null,setItem:(k,v)=>saved[k]=v},console});
  vm.runInContext(source,ctx);const audio=vm.runInContext('BattleAudio',ctx);
  function advance(t){now=t;for(const n of nodes)if(n.started&&!n.done&&n.end<=now){n.done=true;n.onended?.();}}
  return {audio,controls,advance,saved,metrics:()=>({contexts,starts,maxSimultaneous})};
}
async function deterministic(){
  const m=mockAudio(),p={id:1,x:0,y:0,hp:100,online:true};
  const frame=(session,tick,events=[],threats=[])=>({session,tick,phase:'practice',events,threats,objectives:[{id:1,critical:true}],pings:{},messages:[],players:[p]});
  const ev=(id,tick,kind,actor,target,amount=1)=>({id,tick,kind,actor,target,amount});
  m.audio.receive(frame(1,1,[ev(1,1,'player_hit',9,1)]),p,64);
  assert.equal(m.metrics().contexts,0);
  assert.equal(m.audio.diagnostics().played,0);
  m.controls.sound.value='60';await m.audio.unlock();m.controls.soundMode.value='battle';
  m.advance(.2);
  // Deliberately authored boundary fixture, not a claim about live combat.
  m.audio.receive(frame(2,1,[ev(1,1,'enemy_hit',1,99),ev(2,1,'objective_friendly_hit',7,1),ev(3,1,'telegraph',21,0)],
    [{id:21,x:0,y:0,r:50,active:50}]),p,64,true);
  assert.equal(m.audio.diagnostics().lastKind,'objectiveFriendly','urgent earlier event beats latest warning');
  assert.equal(m.audio.diagnostics().played,1);
  m.advance(.4);m.audio.receive(frame(2,2,[ev(1,1,'enemy_hit',1,99),ev(2,1,'objective_friendly_hit',7,1),ev(3,1,'telegraph',21,0)]),p,64);
  assert.equal(m.audio.diagnostics().played,1,'duplicate packet silent');
  m.advance(.6);m.audio.receive(frame(2,3,[ev(4,3,'down',9,1)]),p,64,true);
  assert.equal(m.audio.diagnostics().played,1,'reconnect history silent');
  m.advance(.8);m.audio.receive(frame(2,4,[ev(5,4,'down',9,1)]),p,64);
  assert.equal(m.audio.diagnostics().lastKind,'ownDown');
  m.advance(1.1);m.audio.receive(frame(3,1,[ev(1,1,'telegraph',21,0)],[{id:21,x:900,y:900,r:30,active:30}]),p,64,true);
  assert.equal(m.audio.diagnostics().played,2,'distant warning silent');
  m.advance(1.3);m.audio.receive(frame(3,2,[ev(2,2,'telegraph',22,0)],[{id:22,x:80,y:0,r:30,active:30}]),p,64);
  assert.equal(m.audio.diagnostics().lastKind,'warning');
  m.advance(1.5);m.controls.soundMode.value='important';
  m.audio.receive(frame(3,3,[ev(3,3,'enemy_hit',1,55)]),p,64);
  assert.equal(m.audio.diagnostics().played,3,'ordinary hit omitted in important mode');
  m.advance(1.7);m.controls.soundMode.value='battle';
  m.audio.receive(frame(3,4,Array.from({length:2000},(_,i)=>ev(i+4,4,'enemy_hit',1,55))),p,64);
  assert.equal(m.audio.diagnostics().lastKind,'hit');
  assert.equal(m.audio.diagnostics().played,4,'2000 simultaneous hit records yield one cue');
  // Increasing urgent priority can interrupt softer notes but never exceed 4.
  for(const [i,kind,target] of [[0,'teacher_spawn',0],[1,'teacher_phase',0],[2,'revived',1],[3,'down',2],[4,'objective_hit',1],[5,'objective_friendly_hit',1]]){
    m.advance(1.9+i*.04);m.audio.receive(frame(3,5+i,[ev(2004+i,5+i,kind,8,target)]),p,64);
  }
  assert.ok(m.audio.diagnostics().maxActive<=4&&m.metrics().maxSimultaneous<=4);
  const beforeMute=m.audio.diagnostics();m.controls.sound.value='0';await m.controls.sound.listeners.change();
  assert.equal(m.audio.diagnostics().active,0);m.advance(3);
  m.audio.receive(frame(3,15,[ev(2050,15,'objective_hit',8,1)]),p,64);
  assert.equal(m.audio.diagnostics().played,beforeMute.played,'mute prevents new voices');
  // Reproduce the exact sub-25 ms loss of a higher-priority kill after a
  // low hit. It is carried briefly, never repeated or played on reconnect.
  const q=mockAudio();q.controls.sound.value='60';q.controls.soundMode.value='battle';await q.audio.unlock();
  q.advance(1);q.audio.receive(frame(10,1,[ev(1,1,'enemy_hit',1,99)]),p,64);
  assert.equal(q.audio.diagnostics().lastKind,'hit');
  q.advance(1.01);q.audio.receive(frame(10,2,[ev(2,2,'enemy_defeated',1,99)]),p,64);
  assert.equal(q.audio.diagnostics().pending,'kill');
  q.advance(1.04);q.audio.receive(frame(10,3),p,64);
  assert.equal(q.audio.diagnostics().lastKind,'kill');assert.equal(q.audio.diagnostics().counts.kill,1);
  q.advance(1.20);q.audio.receive(frame(10,4,[ev(3,4,'enemy_hit',1,98)]),p,64);
  q.advance(1.21);q.audio.receive({...frame(10,5),objective_risks:[{target:1,at:70,threat:100,zones:1}]},p,64);
  assert.equal(q.audio.diagnostics().pending,'objectiveWarning');
  q.advance(1.24);q.audio.receive({...frame(10,6),objective_risks:[{target:1,at:70,threat:100,zones:1}]},p,64);
  assert.equal(q.audio.diagnostics().counts.objectiveWarning,1);
  q.advance(1.9);q.audio.receive({...frame(10,7),objective_risks:[{target:1,at:70,threat:100,zones:1}]},p,64);
  assert.equal(q.audio.diagnostics().counts.objectiveWarning,1,'unchanged risk does not repeat');
  q.advance(2.2);q.audio.receive(frame(10,8,[ev(4,8,'enemy_hit',1,97)]),p,64);
  q.advance(2.21);q.audio.receive({...frame(10,9),objective_risks:[{target:1,at:80,threat:101,zones:1}]},p,64);
  assert.equal(q.audio.diagnostics().pending,'objectiveWarning');
  q.advance(2.25);q.audio.receive(frame(10,10),p,64);
  assert.equal(q.audio.diagnostics().counts.objectiveWarning,1,'cancelled pending warning silent');
  q.advance(2.6);q.audio.receive(frame(10,11,[ev(5,11,'enemy_hit',1,96)]),p,64);
  q.advance(2.61);q.audio.receive(frame(10,12,[ev(6,12,'enemy_defeated',1,96)]),p,64);
  assert.equal(q.audio.diagnostics().pending,'kill');
  q.advance(2.7);q.audio.receive(frame(10,13),p,64,true);
  assert.equal(q.audio.diagnostics().counts.kill,1,'same-session reconnect clears pending audio');
  assert.ok(q.audio.diagnostics().maxActive<=4);
  let riskReplay=null;
  if(process.env.SESSION_RISK_WITNESS){
    const w=JSON.parse(fs.readFileSync(process.env.SESSION_RISK_WITNESS,'utf8'));
    const a=mockAudio();a.controls.sound.value='60';await a.audio.unlock();
    const s=w.before,me=s.players[0];
    a.advance(.1);a.audio.receive(s,me,w.welcome.hz);
    assert.equal(a.audio.diagnostics().lastKind,'objectiveWarning','engine actual stomp warning, not invented event');
    a.advance(.9);a.audio.receive(s,me,w.welcome.hz);
    assert.equal(a.audio.diagnostics().counts.objectiveWarning,1);
    a.advance(1.1);a.audio.receive(w.after,w.after.players[0],w.welcome.hz);
    assert.equal(a.audio.diagnostics().counts.objectiveWarning,1);
    riskReplay=a.audio.diagnostics();
  }
  let trajectory=null;
  if(process.env.SESSION_MIXED_COMBAT){
    const s=JSON.parse(fs.readFileSync(process.env.SESSION_MIXED_COMBAT,'utf8'));
    const a=mockAudio();a.controls.sound.value='60';a.controls.soundMode.value='battle';await a.audio.unlock();
    for(const f of s.audio_projection){
      a.advance(f.tick/64);a.audio.receive(f,f.players.find(p=>p.id===1),64);
    }
    const d=a.audio.diagnostics();
    assert.ok(d.played>0&&d.played<s.audio_projection.length&&d.maxActive<=4&&a.metrics().maxSimultaneous<=4);
    assert.ok(d.counts.objective||d.counts.damage);
    const before=d.played,last=s.audio_projection.at(-1);
    a.advance(last.tick/64+1);a.audio.receive(last,last.players.find(p=>p.id===1),64,true);
    assert.equal(a.audio.diagnostics().played,before);
    trajectory={frames:s.audio_projection.length,events:s.audio_projection.reduce((n,f)=>n+f.events.length,0),maxEvents:Math.max(...s.audio_projection.map(f=>f.events.length)),actual: d,nativeVoiceModel:a.metrics()};
  }
  return {boundary:beforeMute,mute:m.audio.diagnostics(),nativeVoiceModel:m.metrics(),queued:q.audio.diagnostics(),riskReplay,trajectory};
}
(async()=>{
  const mock=await deterministic();
  const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader','--mute-audio']});
    const page=await browser.newPage({viewport:{width:1366,height:768}}),errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(()=>{
      window.nativeOscillators=0;
      localStorage.setItem('v2.quality','low');
      localStorage.setItem('v2.fpsLimit','20');
      if(window.AudioContext){
        const original=AudioContext.prototype.createOscillator;
        AudioContext.prototype.createOscillator=function(){nativeOscillators++;return original.apply(this,arguments);};
      }
    });
    await page.goto(url+'?canvas');
    await page.waitForSelector('.slot');
    assert.equal(await page.evaluate(()=>BattleAudio.diagnostics().state),'uninitialized','muted by default');
    await page.locator('#display > summary').click();
    await page.locator('#soundMode').selectOption('battle');
    const box=await page.locator('#sound').boundingBox();assert.ok(box);
    await page.mouse.click(box.x+box.width*.65,box.y+box.height/2);
    await page.waitForFunction(()=>BattleAudio.diagnostics().state==='running'&&nativeOscillators>0,null,{polling:25});
    await page.locator('#display > summary').click();
    await page.selectOption('#modeChoice','sandbox');
    await page.locator('.slot').nth(4).click();await page.click('#ready');await page.click('#start');
    await page.waitForFunction(()=>state.phase==='practice'&&state.mode==='sandbox'&&me.class===4&&lastFrame>0,null,{polling:25});
    await page.evaluate(()=>{
      window.audioActual=[];
      const original=update,seen=new Set();
      update=function(next){
        original(next);
        for(const e of next.events||[])if(['enemy_hit','enemy_defeated','objective_hit'].includes(e.kind)&&
          !seen.has(next.session+':'+e.id)){
          seen.add(next.session+':'+e.id);audioActual.push({session:next.session,receipt:next.tick,event:e});
        }
      };
      window.deployBeamTarget=hp=>{
        const m=config.map,free=(x,y,r)=>x>r&&y>r&&x<m.w-r&&y<m.h-r&&m.rects.every(([a,b,w,h])=>
          Math.hypot(x-Math.max(a*m.cell,Math.min(x,(a+w)*m.cell)),y-Math.max(b*m.cell,Math.min(y,(b+h)*m.cell)))>r);
        for(let j=0;j<16;j++){
          const angle=j*Math.PI/8,dx=Math.cos(angle),dy=Math.sin(angle);
          if([35,70,105,140,175].every(d=>free(me.x+dx*d,me.y+dy*d,20))){
            command('scenario',{case:{map:'campus',enemy:'reptiloid',count:1,wave:1,difficulty:1,seed:77,point:[me.x+dx*175,me.y+dy*175],hp,stationary:true}});return angle;
          }
        }throw Error('No actual beam lane');
      };
    });
    const aim=await page.evaluate(()=>deployBeamTarget(130));
    await page.waitForFunction(()=>state.session===3&&state.enemies.length===1,null,{polling:25});
    await page.mouse.move(683+Math.cos(aim)*180,384+Math.sin(aim)*180);await page.mouse.down();
    try{await page.waitForFunction(()=>BattleAudio.diagnostics().counts.hit>0&&state.enemies.length===0,null,{polling:25,timeout:30000});}
    catch(err){console.error('actual sound diagnostic',await page.evaluate(()=>({audio:BattleAudio.diagnostics(),tick:state.tick,phase:state.phase,enemies:state.enemies.map(e=>({id:e.id,hp:e.hp})),receipts:audioActual})));throw err;}
    finally{await page.mouse.up();}
    // A separate actual weak target provides an unambiguous native kill
    // cue without demanding an audible status for every dense/competing hit.
    const killBefore=await page.evaluate(()=>({session:state.session,played:BattleAudio.diagnostics().counts.kill||0,aim:deployBeamTarget(1)}));
    await page.waitForFunction(b=>state.session>b.session&&state.enemies.length===1,killBefore,{polling:25});
    await page.mouse.move(683+Math.cos(killBefore.aim)*180,384+Math.sin(killBefore.aim)*180);
    await page.mouse.down();
    try{await page.waitForFunction(b=>(BattleAudio.diagnostics().counts.kill||0)>b.played&&
      audioActual.some(r=>r.session===state.session&&r.event.kind==='enemy_defeated'&&r.event.actor===me.id),killBefore,{polling:25,timeout:30000});}
    catch(err){console.error('isolated kill sound receipt',await page.evaluate(()=>({audio:BattleAudio.diagnostics(),state:state.tick,receipts:audioActual,remaining:state.enemies.length})));throw err;}
    finally{await page.mouse.up();}
    await page.evaluate(()=>{
      const o=state.objectives.find(o=>o.critical),m=config.map,r=28;
      const free=(x,y)=>m.rects.every(([a,b,w,h])=>Math.hypot(x-Math.max(a*m.cell,Math.min(x,(a+w)*m.cell)),y-Math.max(b*m.cell,Math.min(y,(b+h)*m.cell)))>r);
      const pt=Array.from({length:12},(_,i)=>[o.x+Math.cos(i*Math.PI/6)*90,o.y+Math.sin(i*Math.PI/6)*90]).find(([x,y])=>free(x,y));
      command('scenario',{case:{map:'campus',enemy:'techz',count:1,wave:10,difficulty:1,seed:77,point:pt,hp:10000,stationary:false}});
    });
    await page.waitForFunction(()=>BattleAudio.diagnostics().counts.objective>0,null,{polling:25,timeout:25000});
    const live=await page.evaluate(()=>({audio:BattleAudio.diagnostics(),nativeOscillators,objective:state.objectives[0].hp,receipts:audioActual}));
    assert.ok(live.audio.maxActive<=4&&live.nativeOscillators===live.audio.played);
    await page.locator('#display > summary').click();
    await page.locator('#sound').focus();await page.keyboard.press('Home');
    await page.waitForFunction(()=>BattleAudio.diagnostics().volume===0&&BattleAudio.diagnostics().active===0,null,{polling:25});
    const atMute=await page.evaluate(()=>({
      count:nativeOscillators,session:state.session,tick:state.tick,hp:state.objectives[0].hp}));
    await page.locator('#display > summary').click();
    // The first real siege can finish while a slow software compositor
    // opens the settings. Test mute against a freshly deployed real siege,
    // not against an already destroyed objective. Keep the actual slider
    // gesture and independent real game-event witness.
    await page.evaluate(()=>{
      const o=state.objectives.find(o=>o.critical),m=config.map,r=28;
      const free=(x,y)=>m.rects.every(([a,b,w,h])=>Math.hypot(x-Math.max(a*m.cell,Math.min(x,(a+w)*m.cell)),y-Math.max(b*m.cell,Math.min(y,(b+h)*m.cell)))>r);
      const pt=Array.from({length:12},(_,i)=>[o.x+Math.cos(i*Math.PI/6)*90,o.y+Math.sin(i*Math.PI/6)*90]).find(([x,y])=>free(x,y));
      command('scenario',{case:{map:'campus',enemy:'techz',count:1,wave:10,difficulty:1,seed:77,point:pt,hp:10000,stationary:false}});
    });
    await page.waitForFunction(b=>state.session>b.session&&state.objectives.some(o=>o.critical&&o.hp<o.max_hp),atMute,{polling:25,timeout:25000});
    assert.equal(await page.evaluate(()=>nativeOscillators),atMute.count,'mute stops voices despite actual new siege');
    const mutedSiege=await page.evaluate(()=>({session:state.session,tick:state.tick,hp:state.objectives[0].hp,max:state.objectives[0].max_hp}));
    assert.deepEqual(errors,[]);
    fs.writeFileSync(path.join(out,'audio-witness.json'),JSON.stringify({mock,live,mutedSiege,mute:await page.evaluate(()=>BattleAudio.diagnostics())},null,2)+'\n');
    console.log('PASS bounded priority, all-off/reconnect/mute, real AudioContext own hit/kill/critical siege',live.audio.counts);
  }finally{await browser?.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1;});
