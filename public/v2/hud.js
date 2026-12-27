'use strict';
// Health and phase data are never inferred from a local hit, threshold or
// animation. Every number below is backed by the most recent server state.
const BattleHUD=(()=>{
  const roman=['','I','II','III','IV','V','VI','VII','VIII','IX'];
  const labels=['Шизик','Пряниковая дама','Надоеда','Старец','Безумец','Свиноматка','Демон','Жирный самородок','Чистое зло'];
  const keys=['shizik','pryanik','nadoeda','starets','bezumets','svinomatka','demon','samorodok','chistoe_zlo'];
  const lines=[
    ['Проверим, что вы знаете о физике.','Перейдём к опытам.','Время сложных задач.','Последний эксперимент!'],
    ['Сладкого зачёта не будет.','Не теряйте концентрацию.','Держите дистанцию!','А теперь последний вопрос.'],
    ['Я ещё не закончил!','Запомните это правило.','Не расслабляйтесь!','Ещё один обязательный вопрос.'],
    ['Начнём с основ.','Дальше будет труднее.','Пора применить знания.','Покажите, чему научились.'],
    ['Никаких шаблонных решений!','Изменим условия.','Теперь всё наоборот!','Выдержите хаос!'],
    ['Приготовьтесь к проверке.','Поднимем нагрузку.','Терпение заканчивается.','Ни шага назад!'],
    ['Откройте экзаменационные билеты.','Круг замыкается.','Последствия неизбежны.','Время расплаты.'],
    ['Оценка зависит от результата.','Увеличим давление.','Становится тесно?','Устоите против последнего удара?'],
    ['Итак, начнём итоговый экзамен.','Вам ещё рано праздновать.','Последний рубеж близко.','Докажите, что достойны зачёта.']
  ];
  const text=(el,value)=>{value=String(value);if(el.textContent!==value)el.textContent=value;};
  const by=id=>document.getElementById(id);
  const make=(tag,cls,content)=>{const el=document.createElement(tag);if(cls)el.className=cls;if(content!=null)text(el,content);return el;};
  const value=n=>Math.max(0,Math.ceil(Number(n)||0));
  const percent=(n,max)=>Math.max(0,Math.min(100,max>0?(Number(n)||0)/max*100:0));
  function line(cls){
    const track=make('div','health-track '+cls);
    track.append(make('div','health-fill'));
    track.setAttribute('role','meter');
    track.setAttribute('aria-valuemin','0');
    return track;
  }
  function fill(track,hp,max,label){
    const amount=value(hp),cap=Math.max(amount,value(max),1);
    const width=Number(percent(hp,max).toFixed(2))+'%';
    if(track.firstElementChild.style.width!==width)track.firstElementChild.style.width=width;
    if(track.getAttribute('aria-valuenow')!==String(amount))track.setAttribute('aria-valuenow',amount);
    if(track.getAttribute('aria-valuemax')!==String(cap))track.setAttribute('aria-valuemax',cap);
    if(track.getAttribute('aria-label')!==label)track.setAttribute('aria-label',label);
    if(track.title!==label)track.title=label;
  }
  function vitals(hpTrack,shieldTrack){
    const bar=make('div','vital-track');
    bar.append(hpTrack,shieldTrack);
    return bar;
  }
  function paintVitals(r,label,hp,max,shield,barrier='Щит'){
    // Reserve all max HP, including lost health. Only shield changes move the seam.
    const capacity=Math.max(1,Number(max)||0),extra=Math.max(0,Number(shield)||0);
    const share=percent(capacity,capacity+extra).toFixed(5)+'%';
    if(r.share!==share){r.hpTrack.style.width=share;r.share=share;}
    fill(r.hpTrack,hp,capacity,'HP '+label+': '+value(hp)+' / '+value(max));
    fill(r.shieldTrack,extra,extra,barrier+' '+label+': '+value(extra));
  }
  function row(type){
    const node=make('section','health-row '+type);
    const head=make('div','health-label');
    const name=make('strong'),hp=make('span'),impact=make('span','impact-tag');
    impact.hidden=true;head.append(name,hp);
    const hpTrack=line('hp-track');
    const barrierHead=make('div','health-sub');
    const barrierLabel=make('span'),barrierValue=make('span');
    barrierHead.append(barrierLabel,impact,barrierValue);
    const shieldTrack=line('shield-track');
    const unitHead=make('div','health-sub unit-caption'),unitLabel=make('span'),unitValue=make('span'),unitTrack=line('unit-track');
    unitHead.append(unitLabel,unitValue);
    const risk=make('div','goal-risk'),riskTime=make('b'),riskSource=make('span');
    risk.append(riskTime,riskSource);risk.hidden=true;
    node.append(head,vitals(hpTrack,shieldTrack),barrierHead,risk,unitHead,unitTrack);
    unitHead.hidden=unitTrack.hidden=true;
    return {node,name,hp,impact,hpTrack,barrierHead,barrierLabel,barrierValue,shieldTrack,risk,riskTime,riskSource,unitHead,unitLabel,unitValue,unitTrack};
  }
  function health(r,label,hp,max,shield,barrier='Щит'){
    text(r.name,label);text(r.hp,value(hp)+' / '+value(max));
    paintVitals(r,label,hp,max,shield,barrier);
    text(r.barrierLabel,barrier);text(r.barrierValue,value(shield));
  }
  function damageCue(r,hit,annotate=false){
    const kind=hit?(hit.friendly>0?hit.hostile>0?'mixed':'friendly':'hostile'):'';
    if(r.node.dataset.impact!==kind)r.node.dataset.impact=kind;
    r.impact.hidden=!kind||!annotate;
    if(kind){
      const label=kind==='mixed'?'ДВОЙНОЙ УРОН':kind==='friendly'?'СВОЙ ОГОНЬ':'ПОД УДАРОМ';
      const detail=[hit.hostile>0?'Урон: '+CombatFeedback.amount(hit.hostile):'',hit.friendly>0?'Свой огонь: '+CombatFeedback.amount(hit.friendly):''].filter(Boolean).join(' · ');
      text(r.impact,label);r.impact.title=detail;
      r.node.title=detail;
    }else if(r.node.title)r.node.title='';
  }
  const devRows=new Map(),teamRows=new Map(),bossRows=new Map();
  let personal,devKey='',teamKey='',bossKey='';
  function reconcile(container,rows,items,makeRow,signature,previous,heading=''){
    if(signature===previous)return;
    const live=new Set(items.map(x=>x.id));
    for(const [id,r] of rows)if(!live.has(id)){r.node.remove();rows.delete(id);}
    const nodes=heading?[make('div','hud-heading',heading)]:[];
    for(const item of items){
      if(!rows.has(item.id))rows.set(item.id,makeRow());
      nodes.push(rows.get(item.id).node);
    }
    container.replaceChildren(...nodes);
  }
  function paintHealth(s,c,p){
    const targets=s.objectives.filter(o=>o.critical),players=s.players.filter(x=>x.class!=null);
    const feedback=CombatFeedback.frame(s,p,c.hz);
    const dk=targets.map(x=>x.id).join('/'),tk=players.map(x=>x.id).join('/');
    reconcile(by('developer'),devRows,targets,()=>row('developer-health'),dk,devKey,'РАЗРАБОТЧИК');devKey=dk;
    reconcile(by('team'),teamRows,players,()=>row('player-health'),tk,teamKey,'КОМАНДА');teamKey=tk;
    targets.forEach((o,i)=>{
      const r=devRows.get(o.id);
      health(r,targets.length>1?'Разработчик '+(i===0?'А':'Б'):'Разработчик',o.hp,o.max_hp,o.protection?.shield,'Барьер');
      damageCue(r,feedback.objectives.get(o.id),true);
      const warning=(s.objective_risks||[]).find(w=>w.target===o.id&&w.at>s.tick);
      r.risk.hidden=!warning;
      if(warning){
        const seconds=(Math.ceil((warning.at-s.tick)*10/c.hz)/10).toFixed(1).replace('.',',');
        const source=c.roster?.find(t=>t.key===warning.art)?.name||warning.art||'Источник неизвестен';
        text(r.riskTime,'△ '+seconds+' с');
        text(r.riskSource,(warning.zones>1?'×'+warning.zones+' · ':'')+source);
        r.risk.title='Зона сейчас накрывает разработчика · ближайшая активация через '+seconds+' с · '+source+' · зон '+warning.zones;
      }
    });
    const sums=new Map();
    for(const u of s.field?.units||[]){
      if(!(u.hp>0))continue;
      const aggregate=sums.get(u.owner)||{count:0,hp:0,max:0};
      aggregate.count++;aggregate.hp+=u.hp;aggregate.max+=u.max_hp;
      sums.set(u.owner,aggregate);
    }
    const seconds=until=>Math.max(0,Math.ceil((until-s.tick)/c.hz));
    for(const player of players){
      const r=teamRows.get(player.id),label=Scene.names[player.class]+(player.id===p.id?' · Вы':'');
      health(r,label,player.hp,player.max_hp,player.protection?.shield);
      damageCue(r,feedback.players.get(player.id));
      const status=!player.online?'Нет связи':player.dead?'Погиб':player.downed_until?'✚ '+seconds(player.downed_until)+' с':'';
      if(status)text(r.hp,status);
      const medical=player.agent_rescue?.medical_ticks!=null
        ? ' · агент '+Math.floor(100*Scene.agentRescueFraction(player))+'%' : '';
      const reserve=player.agent_rescue?.manual_at!=null
        ? ' · резерв '+(player.agent_rescue.manual_at<=s.tick?'готов':seconds(player.agent_rescue.manual_at)+' с') : '';
      r.node.title=player.downed_until?('Спасение: '+seconds(player.downed_until)+' с'+medical+reserve):'';
      if(r.node.dataset.class!==String(player.class)){r.node.dataset.class=player.class;r.name.style.color=Scene.colors[player.class];}
      r.node.classList.toggle('inactive',!player.online||player.dead);
      const summoned=player.class===3||player.class===5;
      r.unitHead.hidden=r.unitTrack.hidden=!summoned;
      if(summoned){
        const a=sums.get(player.id)||{count:0,hp:0,max:0};
        text(r.unitLabel,(player.class===3?'Агенты':'Постройки')+' · '+a.count);
        text(r.unitValue,a.count?value(a.hp)+' / '+value(a.max):'—');
        fill(r.unitTrack,a.hp,a.max,'HP призванных юнитов: '+value(a.hp)+' / '+value(a.max));
      }
    }
    if(!personal){personal=row('personal-health');by('player').replaceChildren(personal.node);}
    health(personal,Scene.names[p.class]||'Игрок',p.hp,p.max_hp,p.protection?.shield);
    damageCue(personal,feedback.players.get(p.id),true);
    personal.node.classList.toggle('inactive',p.dead);
  }
  const bossesOf=s=>Array.isArray(s.bosses)?s.bosses:(s.enemies||[]).filter(e=>e.boss).map(e=>({
    id:e.id,kind:e.art,hp:e.hp,max_hp:e.max_hp,shield:e.protection?.shield||0,phase:null,phases:null
  }));
  const identity=(boss,c)=>{
    const idx=keys.indexOf(boss.kind);
    return (idx>=0?labels[idx]:c.roster?.find(b=>b.key===boss.kind)?.name)||boss.kind||'Преподаватель';
  };
  function bossRow(){
    const node=make('section','boss-health');
    const head=make('div','health-label'),name=make('strong'),phase=make('span','phase-label'),hp=make('span');
    head.append(name,phase,hp);
    const hpTrack=line('boss-track');
    const thresholds=make('div','boss-thresholds');
    for(const threshold of [20,45,75]){
      const marker=make('i','boss-threshold');marker.style.left=threshold+'%';marker.title=threshold+'% HP';thresholds.append(marker);
    }
    thresholds.hidden=true;hpTrack.append(thresholds);
    const marks=make('div','boss-phases');
    const shieldTrack=line('shield-track');
    const shieldLabel=make('div','boss-shield-label');
    const casts=make('div','boss-casts');casts.setAttribute('aria-label','Подготовка следующего действия преподавателя');
    for(let i=0;i<2;i++)casts.append(make('span','boss-cast'));
    node.append(head,vitals(hpTrack,shieldTrack),marks,casts,shieldLabel);
    return {node,name,phase,hp,hpTrack,thresholds,marks,casts,shieldTrack,shieldLabel};
  }
  function paintBosses(s,c){
    const bosses=bossesOf(s).filter(b=>b.hp>0);
    const el=by('boss-bars'),sig=bosses.map(b=>b.id).join('/');
    el.hidden=!bosses.length;
    reconcile(el,bossRows,bosses,bossRow,sig,bossKey);bossKey=sig;
    for(const b of bosses){
      const r=bossRows.get(b.id),name=identity(b,c),idx=keys.indexOf(b.kind);
      text(r.name,(idx>=0?roman[idx+1]+' · ':'')+name);
      text(r.hp,value(b.hp)+' / '+value(b.max_hp)+' HP');
      paintVitals(r,name,b.hp,b.max_hp,b.shield);
      r.phase.hidden=!b.phase;
      r.thresholds.hidden=b.phases!==4||!b.phase;
      r.node.dataset.phase=b.phase||0;
      const next=b.phases===4?[75,45,20][b.phase-1]:undefined;
      r.phase.title=next?'Следующая фаза при '+next+'% HP':'Текущая фаза';
      text(r.phase,b.phase?'ФАЗА '+(roman[b.phase]||b.phase)+(b.phases?' / '+(roman[b.phases]||b.phases):''):'');
      r.marks.hidden=!b.phase||!b.phases;
      if(!r.marks.hidden){
        const total=Math.min(12,b.phases);
        if(r.marks.children.length!==total)r.marks.replaceChildren(...Array.from({length:total},(_,i)=>make('span','',roman[i+1]||String(i+1))));
        for(const [i,mark] of [...r.marks.children].entries()){
          mark.classList.toggle('current',i+1===b.phase);
          mark.classList.toggle('passed',i+1<b.phase);
          if(total===4)mark.title=['100–75% HP','75–45% HP','45–20% HP','20–0% HP'][i];
        }
      }
      const cues=TeacherCues.active(b,s.tick,c.hz||64);
      r.casts.hidden=!b.phase;
      r.casts.dataset.active=String(cues.length>0);
      for(const [i,el] of [...r.casts.children].entries()){
        const cue=cues[i];
        el.hidden=!cue;
        if(cue){
          text(el,cue.label+' · '+cue.seconds.replace('.',',')+' с');
          if(el.dataset.kind!==cue.kind){el.dataset.kind=cue.kind;el.style.color=cue.color;}
          el.title='Подготовка действия до тика '+cue.at+'; это не область попадания';
        }
      }
      r.shieldLabel.hidden=!(b.shield>0);
      if(b.shield>0)text(r.shieldLabel,'Щит · '+value(b.shield));
    }
  }
  let session=null,lastEvent=0,known=new Map(),lastProjects=[],notices=[],active=null,timer=0,lastBrief=0;
  function finishNotice(){
    active=null;timer=0;by('battle-announcement').hidden=true;
    if(notices.length)startNotice(notices.shift());
  }
  function startNotice(n){
    active=n;
    const el=by('battle-announcement');
    el.hidden=false;el.dataset.kind=n.kind;
    text(el.children[0],n.label);text(el.children[1],n.title);text(el.children[2],n.line);
    clearTimeout(timer);
    timer=setTimeout(finishNotice,n.kind==='project'?3000:2400);
  }
  function queue(n){
    // Rapid phase jumps never leave stale taunts on screen after a teacher
    // is defeated. Other teachers and project notifications keep their order.
    notices=notices.filter(m=>m.key!==n.key);
    if(!active||active.key===n.key){startNotice(n);return;}
    notices.push(n);
    if(notices.length>8)notices.shift();
  }
  function announce(kind,b,c,phase=b.phase){
    const name=identity(b,c),idx=keys.indexOf(b.kind);
    const n={kind,key:'teacher:'+b.id,title:name,line:''};
    if(kind==='spawn'){
      n.label='ПРЕПОДАВАТЕЛЬ ПРИБЫЛ';n.line=lines[idx]?.[0]||'Начинается экзамен.';
    }else if(kind==='phase'){
      n.label='НОВАЯ ФАЗА '+(roman[phase]||phase);n.line=lines[idx]?.[Math.min(3,(phase||1)-1)]||'Новый этап экзамена.';
    }else{
      // One kill does not imply a cleared wave. The live counters stay visible.
      n.label='ПРЕПОДАВАТЕЛЬ ПОБЕЖДЁН';
    }
    queue(n);
  }
  function observe(s,c){
    const fresh=session!==s.session,previous=fresh?new Map():known;
    if(fresh){
      session=s.session;lastEvent=0;known=new Map();lastProjects=[];lastBrief=0;notices=[];clearTimeout(timer);active=null;timer=0;by('battle-announcement').hidden=true;
    }
    if(s.phase==='lobby'){notices=[];clearTimeout(timer);finishNotice();known.clear();lastProjects=[];return;}
    if(s.phase==='practice'&&lastBrief!==s.wave&&typeof Intel!=='undefined'){
      const brief=Intel.brief(s,c);
      if(brief&&(!fresh||s.tick-(s.wave_start||0)<=(c.hz||64)*2)){
        lastBrief=s.wave;
        queue({kind:'brief',key:'course:'+s.wave,title:brief.title,label:'НОВЫЙ КУРС',line:brief.line});
      }
    }
    const current=new Map(bossesOf(s).filter(b=>b.hp>0).map(b=>[b.id,b]));
    // Snapshot events are monotonically ordered; only the newly received
    // tail matters. A dense AoE fight must not rebuild/filter the full
    // half-second history for a handful of boss announcements each tick.
    const tail=s.events||[],events=[];
    for(let i=tail.length-1;i>=0&&tail[i].id>lastEvent;i--){
      const e=tail[i];
      if(e.kind==='teacher_spawn'||e.kind==='teacher_phase'||e.kind==='teacher_defeat'||e.kind==='enemy_defeated'&&previous.has(e.target))
        events.push(e);
    }
    events.reverse();
    const handled=new Set();
    for(const e of events){
      if(e.kind!=='teacher_spawn'&&e.kind!=='teacher_phase'&&e.kind!=='teacher_defeat')continue;
      const b=current.get(e.actor)||previous.get(e.actor)||{id:e.actor,kind:keys[e.target],phase:e.amount};
      // Don't narrate already finished events from an old reconnect snapshot.
      if(fresh&&s.tick-e.tick>(c.hz||64)*2)continue;
      const kind=e.kind.slice(8);
      announce(kind,b,c,kind==='phase'?e.amount:b.phase);
      handled.add(e.actor+':'+kind);
    }
    // State changes are also authoritative, e.g. a reconnect can skip a
    // phase event. Do not mistake a reset or an offscreen entity for a kill.
    for(const b of current.values()){
      const p=previous.get(b.id);
      if(!p&&(!fresh||s.tick<=(c.hz||64)*2)&&!handled.has(b.id+':spawn'))announce('spawn',b,c);
      else if(p&&b.phase>0&&p.phase>0&&b.phase!==p.phase&&!handled.has(b.id+':phase'))announce('phase',b,c);
    }
    if(!fresh)for(const e of events){
      if(e.kind==='enemy_defeated'&&previous.has(e.target)&&!current.has(e.target)&&!handled.has(e.target+':defeat'))
        announce('defeat',previous.get(e.target),c);
    }
    if(tail.length)lastEvent=Math.max(lastEvent,tail[tail.length-1].id);
    known=current;
    const projects=s.run?.projects||[];
    if(!fresh&&projects.length>lastProjects.length){
      for(const idx of projects.slice(lastProjects.length)){
        const p=c.projects?.[idx];if(!p)continue;
        queue({kind:'project',key:'project:'+idx,title:p.name,label:'НОВЫЙ ПРОЕКТ ГОТОВ',line:p.effect||'Проект уже работает.'});
      }
    }
    lastProjects=projects.slice();
  }
  function paint(s,c,p){paintHealth(s,c,p);paintBosses(s,c);}
  return {observe,paint,bossesOf};
})();
