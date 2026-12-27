'use strict';
// Short non-musical, original UI/battle signals using the game's existing
// Web Audio workflow. No audio context until an explicit nonzero volume and
// human gesture. One prioritized sound per authoritative snapshot, at most
// four oscillators; urgent feedback can displace a softer voice.
const BattleAudio=(()=>{
  const volume=document.getElementById('sound'),mode=document.getElementById('soundMode');
  const profiles={
    objectiveFriendly:{priority:100,type:'triangle',start:245,end:475,duration:.23,cool:.72,level:.92},
    objective:{priority:96,type:'triangle',start:185,end:112,duration:.25,cool:.65,level:1},
    objectiveWarning:{priority:94,type:'triangle',start:310,end:610,duration:.16,cool:.55,level:.86},
    ownDown:{priority:98,type:'sine',start:400,end:112,duration:.27,cool:.75,level:1},
    down:{priority:90,type:'triangle',start:320,end:145,duration:.22,cool:.65,level:.82},
    defeat:{priority:92,type:'triangle',start:220,end:650,duration:.25,cool:1.1,level:.9},
    revive:{priority:85,type:'sine',start:440,end:880,duration:.19,cool:.55,level:.83},
    friendly:{priority:83,type:'triangle',start:530,end:300,duration:.13,cool:.4,level:.68},
    damage:{priority:81,type:'triangle',start:175,end:90,duration:.12,cool:.32,level:.7},
    help:{priority:78,type:'sine',start:900,end:560,duration:.18,cool:.4,level:.76},
    phase:{priority:76,type:'triangle',start:310,end:510,duration:.22,cool:.75,level:.78},
    ping:{priority:72,type:'sine',start:720,end:1060,duration:.13,cool:.28,level:.7},
    spawn:{priority:68,type:'triangle',start:165,end:310,duration:.24,cool:.8,level:.8},
    warning:{priority:58,type:'square',start:280,end:215,duration:.09,cool:.4,level:.38},
    chat:{priority:35,type:'sine',start:520,end:680,duration:.11,cool:.35,level:.64},
    kill:{priority:46,type:'sine',start:600,end:920,duration:.11,cool:.25,level:.48,battle:true},
    heal:{priority:18,type:'sine',start:360,end:540,duration:.08,cool:.45,level:.45,battle:true},
    hit:{priority:12,type:'triangle',start:420,end:275,duration:.055,cool:.12,level:.34,battle:true}
  };
  const maximum=4,voices=new Set(),lastAt=new Map(),seenPings=new Map(),seenRisks=new Map();
  let ctx=null,session=null,lastEvent=0,lastMessage=0,lastStart=-Infinity,lastPriority=0,pending=null;
  let played=0,maxActive=0,dropped=0,examinedEvents=0,lastKind='',counts={};
  const strength=()=>Math.max(0,Math.min(100,Number(volume?.value)||0));
  function finish(v){
    voices.delete(v);
    try{v.osc.disconnect();v.gain.disconnect();}catch{}
  }
  function stop(v){
    try{v.osc.stop(ctx.currentTime);}catch{}
    finish(v);
  }
  function silence(){
    pending=null;
    if(ctx)for(const voice of [...voices])stop(voice);
  }
  async function unlock(){
    if(!strength()||!window.AudioContext)return false;
    try{
      ctx??=new AudioContext();
      if(ctx.state==='suspended')await ctx.resume();
      return ctx.state==='running';
    }catch{return false;}
  }
  function play(kind,preview=false){
    const p=profiles[kind],n=strength();
    if(!ctx||ctx.state!=='running'||!n||!p||p.battle&&mode?.value!=='battle')return false;
    const t=ctx.currentTime;
    if(!preview&&((t-(lastAt.get(kind)??-Infinity))<p.cool||
      t-lastStart<.11&&(p.priority<35||p.priority<=lastPriority||t-lastStart<.025)))return false;
    for(const v of [...voices])if(v.end<=t)finish(v);
    if(voices.size>=maximum){
      const quiet=[...voices].sort((a,b)=>a.priority-b.priority||a.start-b.start)[0];
      if(!quiet||quiet.priority>=p.priority){dropped++;return false;}
      stop(quiet);
    }
    let voice;
    try{
      const osc=ctx.createOscillator(),gain=ctx.createGain(),end=t+p.duration;
      voice={osc,gain,priority:p.priority,start:t,end};
      osc.type=p.type;
      osc.frequency.setValueAtTime(p.start,t);
      osc.frequency.exponentialRampToValueAtTime(p.end,end);
      gain.gain.setValueAtTime(.0001,t);
      gain.gain.linearRampToValueAtTime(n*.0008*p.level,t+.008);
      gain.gain.exponentialRampToValueAtTime(.0001,end-.004);
      osc.connect(gain);gain.connect(ctx.destination);
      osc.onended=()=>finish(voice);
      voices.add(voice);
      osc.start(t);osc.stop(end);
      played++;maxActive=Math.max(maxActive,voices.size);lastKind=kind;
      counts[kind]=(counts[kind]||0)+1;
      lastAt.set(kind,t);lastStart=t;lastPriority=p.priority;
      return true;
    }catch{if(voice)finish(voice);dropped++;return false;}
  }
  function baseline(s){
    lastEvent=Math.max(lastEvent,s.events?.at(-1)?.id||0);
    lastMessage=Math.max(lastMessage,s.messages?.at(-1)?.seq||0);
    for(const p of Object.values(s.pings||{}))seenPings.set(p.actor,p.tick);
    for(const [id,at] of seenRisks)if(at<=s.tick)seenRisks.delete(id);
    for(const warning of s.objective_risks||[])if(warning.at>s.tick)seenRisks.set(warning.threat,warning.at);
  }
  function shortGap(kind){
    const p=profiles[kind],t=ctx.currentTime;
    return (mode?.value==='battle'||!p.battle)&&p.priority>=35&&
      p.priority>lastPriority&&t-lastStart<.025&&t-(lastAt.get(kind)??-Infinity)>=p.cool;
  }
  function receive(s,me,hz=64,reset=false,archive=false){
    // A reconnect within the same session rehydrates the last half-second
    // of events. It is a baseline, not another set of audible impacts.
    const changed=session!==s.session;
    if(archive){
      silence();session=s.session;baseline(s);return;
    }
    if(changed){
      silence();session=s.session;lastEvent=lastMessage=0;seenPings.clear();seenRisks.clear();lastAt.clear();
      lastStart=-Infinity;lastPriority=0;
      if(s.tick>2*hz||s.phase==='lobby'){baseline(s);return;}
    }else if(reset){silence();baseline(s);return;}
    if(s.phase==='lobby'||!me||!strength()||!ctx||ctx.state!=='running'){pending=null;baseline(s);return;}
    const candidates=new Map();
    const note=(kind,until=s.tick+Math.ceil(hz/4),riskId=null)=>{
      if(kind&&profiles[kind]&&until>=s.tick){
        const old=candidates.get(kind);
        if(!old||(riskId!=null?until<old.until:until>old.until))candidates.set(kind,{kind,until,riskId});
      }
    };
    // Preserve only one briefly blocked higher-priority cue. Do not
    // extend it just because the next snapshot still contains old events.
    if(pending&&pending.until>=s.tick&&
      (pending.riskId==null||(s.objective_risks||[]).some(w=>w.threat===pending.riskId&&w.at>s.tick)))
      note(pending.kind,pending.until,pending.riskId);
    pending=null;
    const far=hz/2,crit=new Set((s.objectives||[]).filter(o=>o.critical).map(o=>o.id));
    let threats;
    const fresh=e=>Number.isFinite(e.tick)&&e.tick<=s.tick&&s.tick-e.tick<=far;
    // Events are monotonically ordered; scan only the unseen tail, not
    // the thousands of already-received impact records in the half-second.
    const tail=s.events||[];
    for(let i=tail.length-1;i>=0;i--){
      const e=tail[i];
      if(e.id<=lastEvent)break;
      examinedEvents++;
      if(!fresh(e))continue;
      switch(e.kind){
        case 'objective_hit':if(e.amount>0&&crit.has(e.target))note('objective');break;
        case 'objective_friendly_hit':if(e.amount>0&&crit.has(e.target))note('objectiveFriendly');break;
        case 'player_hit':if(e.amount>0&&e.target===me.id)note('damage');break;
        case 'friendly_player_hit':if(e.amount>0&&e.target===me.id)note('friendly');break;
        case 'down':note(e.target===me.id?'ownDown':'down');break;
        case 'revived':note('revive');break;
        case 'teacher_spawn':note('spawn');break;
        case 'teacher_phase':note('phase');break;
        case 'teacher_defeat':note('defeat');break;
        case 'enemy_hit':if(e.amount>0&&e.actor===me.id)note('hit');break;
        case 'enemy_defeated':if(e.actor===me.id)note('kill');break;
        case 'heal':case 'service_heal':case 'rewind':if(e.amount>0&&e.target===me.id)note('heal');break;
        case 'telegraph':{
          // An enemy on the other end of the map is not an audible warning
          // about this player's immediate safety. Use actual live geometry.
          threats??=new Map((s.threats||[]).map(t=>[t.id,t]));
          const t=threats.get(e.actor);
          if(me.hp>0&&t&&t.active>s.tick&&
            Math.hypot(t.x-me.x,t.y-me.y)<=t.r+120)note('warning');
          break;
        }
      }
    }
    for(const warning of s.objective_risks||[]){
      if(warning.at>s.tick&&!seenRisks.has(warning.threat))
        note('objectiveWarning',Math.min(warning.at-1,s.tick+Math.ceil(hz/4)),warning.threat);
    }
    for(const p of Object.values(s.pings||{})){
      if(seenPings.get(p.actor)!==p.tick&&p.actor!==me.id&&p.until>s.tick&&s.tick-p.tick<=hz)note('ping');
    }
    for(const m of s.messages||[]){
      if(m.seq>lastMessage&&m.actor!==me.id&&m.tick<=s.tick&&s.tick-m.tick<=hz)note(m.point?'help':'chat');
    }
    // Watermarks advance even when muted, so enabling sound never replays
    // missed events. Only one highest-priority eligible voice may start.
    baseline(s);
    for(const cue of [...candidates.values()].sort((a,b)=>profiles[b.kind].priority-profiles[a.kind].priority)){
      if(play(cue.kind))break;
      // A genuine higher-priority event arriving within 25 ms of a softer
      // cue used to be consumed forever by the watermark. Retry it once
      // per following receipt for at most a quarter second of game time.
      if(shortGap(cue.kind)&&cue.until>s.tick){pending=cue;break;}
    }
  }
  if(volume){
    volume.value=localStorage.getItem('v2.sound')||'0';
    volume.addEventListener('change',async()=>{
      localStorage.setItem('v2.sound',String(strength()));
      if(!strength()){silence();return;}
      if(await unlock())play('ping',true);
    });
  }
  if(mode){
    mode.value=localStorage.getItem('v2.soundMode')==='battle'?'battle':'important';
    mode.addEventListener('change',()=>localStorage.setItem('v2.soundMode',mode.value));
  }
  window.addEventListener('pointerdown',unlock);
  window.addEventListener('keydown',unlock);
  function diagnostics(){
    return {played,maxActive,active:voices.size,dropped,examinedEvents,lastKind,pending:pending?.kind||null,counts:{...counts},state:ctx?.state||'uninitialized',volume:strength()};
  }
  return {receive,unlock,silence,diagnostics};
})();
