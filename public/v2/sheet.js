'use strict';
// Combat coefficients and scores are authoritative. Only round for display.
const sheets=(()=>{
  let last='',lastResult='';
  const digits=new Intl.NumberFormat('ru-RU',{maximumFractionDigits:2});
  const short=new Intl.NumberFormat('ru-RU',{notation:'compact',maximumFractionDigits:1});
  const format=n=>digits.format(n);
  const el=(tag,cls,label)=>{
    const node=document.createElement(tag);
    if(cls)node.className=cls;
    if(label!=null)node.textContent=label;
    return node;
  };
  function number(n){
    const value=el('b','',n>=10000?short.format(n):format(n));
    value.title=String(n);
    return value;
  }
  const attackLabels={contact:'Контакт',siege:'Осадная атака',attached:'Прикрепление',
    projectile:'Снаряд',telegraph:'Предупреждённая зона',rift:'Дружественный разрыв'};
  function sourceName(row){
    const label=row.art==='pusher'&&row.attack==='rift'?'Пушер':config.roster?.find(p=>p.key===row.art)?.name;
    return label||row.art||'Неизвестный источник';
  }
  function elapsed(ticks){
    const seconds=Math.floor(ticks/config.hz);
    return Math.floor(seconds/60)+':'+String(seconds%60).padStart(2,'0');
  }
  function resultReport(){
    const report={schema:'session-debrief-v1',build:config.build,archive:replay,session:state.session,
      map:state.map_id,mode:state.mode,difficulty:state.run?.difficulty,phase:state.phase,wave:state.wave,
      tick:state.tick,hz:config.hz,projects:state.run?.projects||[],
      objectives:state.objectives,players:state.players.map(p=>({id:p.id,class:config.classes[p.class],
        hp:p.hp,max_hp:p.max_hp,shield:p.protection?.shield||0,score:p.stats.score,levels:p.levels})),
      debrief:state.debrief||null};
    const link=document.createElement('a');
    link.download='session-result-'+state.session+'-'+state.tick+'.json';
    const url=URL.createObjectURL(new Blob([JSON.stringify(report,null,2)],{type:'application/json'}));
    link.href=url;link.click();setTimeout(()=>URL.revokeObjectURL(url),2000);
  }
  function lossRow(row,maximum){
    const node=el('div','lossRow'),labels=el('div','lossLabels'),name=el('b','',sourceName(row));
    const value=el('span','lossValue',format(row.hp)+' HP · '+format(row.shield)+' щит');
    labels.append(name,el('small','',attackLabels[row.attack]||row.attack));
    const track=el('div','lossTrack'),hp=el('span','lossHp'),shield=el('span','lossShield');
    hp.style.width=(maximum?row.hp/maximum*100:0)+'%';
    shield.style.width=(maximum?row.shield/maximum*100:0)+'%';
    track.append(hp,shield);
    node.title=sourceName(row)+' · '+(attackLabels[row.attack]||row.attack)+' · '+row.hits+' попаданий';
    node.append(labels,value,track);
    return node;
  }
  function board(){
    const out=$('scoreboard');
    const sign=[state.session,state.tick,state.phase,state.debrief?.reason,state.debrief?.destroyed?.join(',')].join('-');
    if(sign===lastResult)return;
    lastResult=sign;
    const goals=state.objectives.filter(o=>o.critical);
    const goalName=id=>goals.length>1?'Разработчик '+String.fromCharCode(1040+goals.findIndex(o=>o.id===id)):'Разработчик';
    const data=state.debrief;
    const destroyed=data?.destroyed||goals.filter(o=>o.hp<=0).map(o=>o.id);
    const active=state.players.filter(p=>p.hp>0).length;
    const reason=data?.reason||(state.phase==='won'?'victory':destroyed.length?(active?'critical':'critical_and_party'):active?'unknown':'party');
    const reasonText={
      victory:'Задача выполнена',
      critical:destroyed.map(goalName).join(', ')+' · потеряна критическая цель',
      critical_and_party:'Потеряна критическая цель и пала вся команда',
      party:data?'Вся команда пала, доступного спасения не осталось':'Вся команда пала',
      unknown:'Причина поражения не записана'
    };
    const status=el('div','resultCause '+(reason==='victory'?'resultWin':'resultLoss'));
    status.dataset.reason=reason;
    status.append(el('strong','',reasonText[reason]||reasonText.unknown));
    if(reason==='critical_and_party')status.append(el('small','',destroyed.map(goalName).join(', ')));
    const summary=el('div','resultSummary');
    summary.append(el('span','','В строю '+active+'/'+state.players.length),
      el('span','','Время сессии '+elapsed(data?.ticks??state.tick)),
      el('span','','Проекты '+(state.run?.projects?.length||0)));
    const cards=el('div','resultGoals');
    for(const o of goals){
      const card=el('section','resultGoal'+(o.hp<=0?' goalLost':''));
      card.dataset.goal=String(o.id);
      const head=el('div','goalHead');head.append(el('b','',goalName(o.id)),el('span','',o.hp<=0?'Уничтожен':format(o.hp)+' / '+format(o.max_hp)+' HP'));
      card.append(head);
      const meter=el('div','goalMeter'),fill=el('span','');
      fill.style.width=Math.max(0,Math.min(100,o.max_hp?o.hp/o.max_hp*100:0))+'%';
      meter.append(fill);card.append(meter);
      const g=data?.goals?.find(row=>row.id===o.id);
      const remain=el('div','goalRemaining','Остаток щита: '+format(o.protection?.shield||0));
      card.append(remain);
      if(g){
        const total=el('div','goalTotal','За сессию потеряно '+format(g.total.hp)+' HP и '+format(g.total.shield)+' щита');
        card.append(total);
        const maximum=Math.max(0,...g.sources.map(row=>row.hp+row.shield));
        for(const row of g.sources.slice(0,3))card.append(lossRow(row,maximum));
        if(g.sources.length>3){
          const more=el('details','lossMore');
          more.append(el('summary','','Ещё источники · '+(g.sources.length-3)));
          for(const row of g.sources.slice(3))more.append(lossRow(row,maximum));
          card.append(more);
        }
        if(g.last){
          const last=el('div','lossLast','Последний урон: '+sourceName(g.last)+' · '+(attackLabels[g.last.attack]||g.last.attack)+' · '+elapsed(g.last.tick));
          card.append(last);
        }else card.append(el('div','lossLast','Полученный урон не зафиксирован'));
      }else card.append(el('div','lossLast','В старом кадре нет разбиения по источникам'));
      cards.append(card);
    }
    const table=el('table','teamScores'),header=table.createTHead().insertRow();
    for(const text of ['Класс','Урон','Побеждено','Спасено','Лечение','Поглощено','Получено'])header.append(el('th','',text));
    const body=table.createTBody();
    for(const player of state.players){
      const s=player.stats.score||{},row=body.insertRow(),name=row.insertCell();
      name.textContent=Scene.names[player.class]+(player.id===me.id?' · вы':'');
      name.style.color=Scene.colors[player.class];
      for(const value of [s.dealt,s.defeated,s.rescues,s.healed,s.absorbed,s.received])row.insertCell().append(number(value||0));
    }
    const scroll=el('div','resultTable');scroll.append(table);
    const caption=el('div','resultLegend','Источники показаны за всю сессию. Последний удар не всегда определяет причину поражения.');
    const save=el('button','resultSave','Сохранить отчёт JSON');save.type='button';save.onclick=resultReport;
    const toolbar=el('div','resultToolbar');toolbar.append(summary,save);
    out.replaceChildren(status,toolbar,cards,caption,scroll);
  }
  const sources={
    aura:'Барьерная аура',generator:'Генератор',station:'Медстанция',module:'Барьерный модуль',
    injection:'Защитный препарат',serum:'Боевая сыворотка',buffer:'Аварийный буфер',
    shift:'Shift',shared_shift:'Shift Деплойера',overload:'Перегрузка',reserve:'Резерв',
    health_reserve:'Резерв здоровья',medical_surplus:'Избыточная помощь',
    protective_surplus:'Защитный избыток',beam:'Энергетический барьер',
    resonance:'Защитный резонанс',sandbox:'Песочница'
  };
  const tonics=[['regen','Регенерация'],['moving','Лечение в движении'],['armor','Броня'],
    ['damage','Урон'],['speed','Скорость'],['rate','Темп атак'],['haste','ПКМ и Shift'],
    ['reload','Перезарядка'],['immunity','Сопротивление замедлению']];
  function effects(nodes){
    const shields=Object.entries(me.barriers||{});
    if(shields.length){
      const group=el('div','sheetProjects sheetBarriers');
      group.append(el('strong','sheetLabel','Щит'));
      for(const [key,hp] of shields){
        group.append(el('span','',(sources[key]||key)+' · '+format(hp)+' HP'));
      }
      nodes.push(group);
    }
    const tonic=me.stats.tonic,group=el('div','sheetProjects sheetTonics');
    for(const [i,end] of (tonic?.expires||[]).entries()){
      if(end<=state.tick || !tonics[i])continue;
      const [key,name]=tonics[i],v=tonic[key];
      const bonus=key==='regen'?format(v)+' HP/с':key==='armor'?format(v):format(100*v)+'%';
      const time=Math.ceil((end-state.tick)*10/config.hz)/10;
      group.append(el('span','',name+' +'+bonus+' · '+format(time)+' с'));
    }
    if(group.children.length)nodes.push(group);
  }
  function sheet(){
    const panel=$('controls'),formula=me.class===7&&keys.has('KeyQ');
    panel.hidden=!activePhase(state)||(!keys.has('Tab')&&!formula);
    if(panel.hidden){last='';return;}
    const sig=[state.session,state.wave,me.id,Math.floor(state.tick/24),formula,JSON.stringify(me.levels)].join();
    if(sig===last)return;
    last=sig;
    const old=panel.scrollTop,k=me.kit,s=me.stats.sheet,score=me.stats.score||{};
    const top=el('header','sheetTop'),name=el('strong','',Scene.names[me.class]);
    name.style.color=Scene.colors[me.class];
    top.append(name,el('small','',Math.ceil(me.hp)+' / '+me.max_hp+' HP   ·   Щит '+Math.ceil(me.protection.shield)));
    const copy=el('div','sheetGuide',describe(me.class));
    const nodes=[top,copy];
    effects(nodes);
    if(me.class===7){
      const [factor,doubled,extra]=k.formula||[];
      const dose=n=>'×'+n+(s?.needle?' · Лечение '+format(s.needle[0]*n)+' HP':'');
      const line='Доза '+(extra===100?dose(doubled):dose(factor))+
        (extra>0&&extra<100?'   /   '+extra+'% на '+dose(doubled):'')+
        (s?.needle?'   ·   Урон шприца '+format(s.needle[1]):'')+
        '   ·   Мутации '+k.mutations;
      nodes.push(el('div','sheetNotice',line));
      if(me.levels['patcher.wave.103'])nodes.push(el('div','sheetRisk','Обычные шприцы ранят союзников. Удерживайте ПКМ для безопасного лечения из отдельной обоймы.'));
    }
    if(me.class===5)nodes.push(el('div','sheetNotice',Comms.hints('Q · '+structures[k.profile]+'    V · Перенести    X · Демонтаж')));
    if(me.class===3)nodes.push(el('div','sheetNotice',Comms.hints('V · '+profiles[k.profile]+'    Q · '+orders[k.order])));
    if(me.class===6)nodes.push(el('div','sheetNotice','До разрыва · '+k.threshold+' попаданий'));
    if(s){
      const grid=el('div','sheetMetrics');
      for(const [key,val] of [['Броня',format(s.armor)],['Восстановление',format(s.regen)+' HP/с'],['Скорость', '×'+format(s.speed)],['Темп атак','×'+format(s.rate)],['Обычные','×'+format(s.ordinary)],['Элита','×'+format(s.elite)],['Преподаватели','×'+format(s.boss)],['Урон за игру',short.format(score.dealt||0)]]){
        const cell=el('div');cell.append(el('small','',key),el('b','',val));grid.append(cell);
      }
      nodes.push(grid);
    }
    if(!formula&&typeof Intel!=='undefined'){const intel=Intel.sheet(state,config);if(intel)nodes.push(intel);}
    const projects=el('div','sheetProjects');
    for(const i of new Set(state.run.projects)){
      const chip=el('span','',config.projects[i].name+' ×'+state.run.projects.filter(v=>v===i).length);
      chip.title=config.projects[i].effect;projects.append(chip);
    }
    if(projects.children.length)nodes.push(projects);
    const active=config.playable.filter(t=>me.levels[t.id]);
    if(active.length){
      const list=el('div','sheetList');
      for(const [src,title] of [['boss','Легендарные'],['wave','За волны'],['shop','Магазин']]){
        const rows=active.filter(t=>t.source===src);
        if(!rows.length)continue;
        list.append(el('strong','sheetLabel',title+' · '+rows.length));
        for(const t of rows){
          const row=el('div','sheetRow');
          const line=el('div','');
          const label=el('b','',t.name);row.dataset.talent=t.id;
          row.title=[title+' · '+t.id,talentEffect(t),t.requires?'Требуется '+t.requires:''].filter(Boolean).join('\n');
          label.title=row.title;
          line.append(label,el('span','','Ур. '+me.levels[t.id]+(t.max?' / '+t.max:'')));
          row.append(line,el('div',t.id==='patcher.wave.103'?'sheetRisk':'',talentEffect(t)));
          list.append(row);
        }
      }
      nodes.push(list);
    }
    panel.replaceChildren(...nodes);
    panel.scrollTop=old;
  }
  return {sheet,board};
})();
function drawSheet(){sheets.sheet();}
function drawScoreboard(){sheets.board();}
