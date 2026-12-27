'use strict';
// Pure presentation of authoritative recent events. No inferred damage,
// no client-side kills, no artificial hit events and no wall-clock state.
const CombatFeedback=(()=>{
  const damageKinds={
    player_hit:'player',friendly_player_hit:'friendlyPlayer',ally_hit:'ally',
    objective_hit:'objective',objective_friendly_hit:'friendlyObjective',
    heal:'heal',service_heal:'heal',rewind:'heal',unit_hit:'unit'
  };
  let cache=null;
  function frame(s,me,hz=64){
    if(cache?.source===s&&cache.me===me.id&&cache.hz===hz)return cache;
    const groups=new Map(),kills=new Map(),objectives=new Map(),players=new Map();
    const teachers=new Set((s.events||[]).filter(e=>e.kind==='teacher_defeat').map(e=>e.actor));
    for(const e of s.events||[]){
      const age=(s.tick-e.tick)/hz;
      if(!Number.isFinite(age)||age<0||age>=.45||!Number.isFinite(e.x)||!Number.isFinite(e.y))continue;
      if(e.kind==='enemy_defeated'){
        if(!teachers.has(e.target)&&!kills.has(e.target))
          kills.set(e.target,{id:e.target,x:e.x,y:e.y,tick:e.tick,mine:e.actor===me.id});
        continue;
      }
      const kind=e.kind==='enemy_hit'?(e.actor===me.id?'own':'other'):damageKinds[e.kind];
      if(!kind||!Number.isFinite(e.amount)||e.amount<=0)continue;
      const key=kind+':'+e.target;
      let g=groups.get(key);
      if(!g){g={kind,id:e.target,x:e.x,y:e.y,tick:e.tick,amount:0,count:0};groups.set(key,g);}
      g.amount+=e.amount;g.count++;
      if(e.tick>=g.tick){g.tick=e.tick;g.x=e.x;g.y=e.y;}
      const map=kind==='objective'||kind==='friendlyObjective'?objectives:kind==='player'||kind==='friendlyPlayer'?players:null;
      if(map){
        let impact=map.get(e.target);
        if(!impact){impact={hostile:0,friendly:0,tick:e.tick};map.set(e.target,impact);}
        impact[kind==='friendlyObjective'||kind==='friendlyPlayer'?'friendly':'hostile']+=e.amount;
        impact.tick=Math.max(impact.tick,e.tick);
      }
    }
    const hits=[...groups.values()];
    // One rim per enemy even when personal and other damage both land.
    const mixed=new Set(hits.filter(g=>g.kind==='own').map(g=>g.id));
    return cache={source:s,me:me.id,hz,hits,kills:[...kills.values()],mixed,objectives,players};
  }
  function mode(){
    return document.getElementById('combatNumbers')?.value||'own';
  }
  function amount(n){
    if(!(n>0))return '0';
    if(n<.1)return n.toFixed(2);
    if(n<10)return (Math.round(n*10)/10).toString();
    return Math.round(n).toString();
  }
  return {frame,mode,amount};
})();

// Public teacher clocks are exact server ticks. This is a source wind-up
// indicator, NOT a prediction of attack position, reach, or damage.
const TeacherCues=(()=>{
  const kinds={
    volley:{label:'Залп',color:'#ffce8b'},
    zone:{label:'Зона',color:'#ff9586'},
    formation:{label:'Призыв',color:'#9ae8dd'},
    special:{label:'Манёвр',color:'#dcafff'},
    exam:{label:'Экзамен',color:'#efb4ff'}
  };
  function active(boss,tick,hz=64){
    return (boss?.casts||[]).filter(c=>kinds[c.kind]&&Number.isInteger(c.at)&&c.at>tick&&c.at-tick<=2*hz)
      .map(c=>({...c,...kinds[c.kind],seconds:(Math.ceil((c.at-tick)*10/hz)/10).toFixed(1)}))
      .sort((a,b)=>a.at-b.at||a.kind.localeCompare(b.kind));
  }
  return {active};
})();
