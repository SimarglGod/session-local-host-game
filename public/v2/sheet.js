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
  function board(){
    const out=$('scoreboard');
    const sign=state.session+'-'+state.tick;
    if(sign===lastResult)return;
    lastResult=sign;
    const table=el('table','teamScores'),header=table.createTHead().insertRow();
    for(const text of ['Класс','Урон','Побеждено','Спасено','Лечение','Поглощено','Получено'])header.append(el('th','',text));
    const body=table.createTBody();
    for(const player of state.players){
      const s=player.stats.score||{},row=body.insertRow(),name=row.insertCell();
      name.textContent=Scene.names[player.class]+(player.id===me.id?' · вы':'');
      name.style.color=Scene.colors[player.class];
      for(const value of [s.dealt,s.defeated,s.rescues,s.healed,s.absorbed,s.received])row.insertCell().append(number(value||0));
    }
    const summary=el('div','resultSummary');
    const active=state.players.filter(p=>p.hp>0).length;
    summary.append(el('span','','В строю '+active+'/'+state.players.length));
    for(const o of state.objectives.filter(o=>o.critical)){
      const line=el('span','','Цель '+o.id+' · '+format(Math.max(0,o.hp))+' / '+format(o.max_hp)+' HP');
      if(o.protection.shield>0)line.textContent+=' · щит '+format(o.protection.shield);
      summary.append(line);
    }
    out.replaceChildren(summary,table);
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
