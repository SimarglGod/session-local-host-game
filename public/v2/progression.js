'use strict';
let lastDesk='';
function drawProgression(){
  const {phase,wave,run,players}=state;
  const panel=$('break');
  panel.hidden=!['shop','vote','reward','countdown'].includes(phase);
  if(panel.hidden){lastDesk='';return;}
  const seconds=Math.ceil(run.left/config.hz);
  $('seconds').textContent=seconds+' с';
  const key=JSON.stringify([state.session,wave,phase,me.offer?.id,me.wallet,me.last_tx,players.map(p=>[p.confirmed,p.vote,p.online])]);
  if(key===lastDesk)return;
  lastDesk=key;
  const decisions=$('decisions'),actions=$('actions');
  const focus=$('focus')?.value||'any',amount=$('amount')?.value||'50',to=$('to')?.value;
  decisions.replaceChildren();actions.replaceChildren();
  $('round').textContent='Этап '+Math.ceil(wave/4)+'  /  Волна '+wave+' пройдена';
  $('purse').textContent=me.wallet+' ₽';
  const title=(head,body)=>{$('breakTitle').textContent=head;$('subtitle').textContent=body;};
  const node=(type,label)=>{const n=document.createElement(type);n.textContent=label;return n};
  const button=(label,fn)=>{const n=node('button',label);n.onclick=fn;return n};
  const card=(data,caption,footer,fn)=>{
    const b=button('',fn);
    b.className='pick '+(data.rarity||'project');
    const effect=talentEffect(data);
    b.title=effect+(data.requires?' · Требуется '+data.requires:'');
    const text=node('span',effect);
    const split=effect.match(/^(.+?);\s*(−.+)$/);
    if(data.id==='patcher.wave.103'){
      const [bonus]=data.effect.split(';');
      text.replaceChildren(node('em',bonus),node('em','Огонь по союзникам! Обычные шприцы наносят урон. Лечение безопасно при ПКМ.'));
    }else if(split){
      text.replaceChildren(node('em',split[1]),node('em',split[2]));
    }
    b.append(node('small',caption),node('strong',data.name),text,node('b',footer));
    decisions.append(b);
    return b;
  };
  if(me.offer){
    const {id,choices}=me.offer;
    title(phase==='shop'?'Выберите улучшение':wave%4===0?'Награда преподавателя':'Выберите талант',
      'Выберите одну карточку. Когда время истечёт, сервер применит первую.');
    const labels={C:'Обычный',U:'Необычный',R:'Редкий',E:'Эпический',L:'Легендарный'};
    for(const key of choices){
      const data=config.playable.find(t=>t.id===key),level=me.levels[key]||0;
      const scope=data.scope==='common'?'Общий':Scene.names[me.class];
      const b=card(data,labels[data.rarity]+' · '+scope,'Уровень '+level+' → '+(level+1),()=>command('choose',{offer:id,talent:key}));
      b.dataset.talent=key;
      b.title=[phase==='shop'?'Магазин':wave%4===0?'Преподаватель':'Волна',key].join(' · ')+'\n'+b.title;
      const rows=me.offer.preview?.[key];
      if(rows?.length){
        const full=rows.map(([name,from,to])=>name+' '+from+' → '+to);
        b.title+='\nПостоянные параметры без временных эффектов\n'+full.join('\n');
        const diff=node('div','');
        diff.className='preview';
        const fmt=new Intl.NumberFormat('ru-RU',{maximumFractionDigits:3});
        for(const [name,from,to] of rows){
          const same=fmt.format(from)===fmt.format(to);
          const line=node('div',name+' '+(same?from:fmt.format(from))+' → '+(same?to:fmt.format(to)));
          diff.append(line);
        }
        b.insertBefore(diff,b.lastChild);
      }
    }
  }else if(phase==='vote'){
    const online=players.filter(p=>p.online);
    title('Проект команды','У каждого участника один голос. Выбранный проект действует до конца сессии.');
    for(const i of run.ballot){
      const n=online.filter(p=>p.vote===i).length;
      const level=run.projects.filter(k=>k===i).length;
      const b=card(config.projects[i],'Проект · Уровень '+(level+1),(me.vote===i?'Ваш выбор  ·  ':'')+'Голоса '+n+' / '+online.length,()=>command('vote',{wave,project:i}));
      b.disabled=me.vote!=null;
      b.classList.toggle('selected',me.vote===i);
    }
  }else if(phase==='countdown'){
    const project=wave%4===3&&config.projects[run.projects.at(-1)];
    title(project?'Внедрён проект «'+project.name+'»':'Следующая волна · '+(wave+1),project?project.effect:'Возвращайтесь к разработчику и приготовьтесь к бою.');
  }else if(phase==='reward'||me.confirmed){
    title('Выбор принят','Ожидаем остальных участников команды.');
  }else{
    const discount=run.projects.includes(10);
    title('Магазин', 'Покупка даёт один выбор из трёх улучшений. Баланс сохраняется между волнами.'+(discount?' Скидка команды 10%.':''));
    const selector=node('select','');selector.id='focus';selector.setAttribute('aria-label','Фокус магазина');
    for(const [k,v] of Object.entries({any:'Без фокуса',attack:'Атака',defense:'Защита',special:'Специализация'}))selector.add(new Option(v,k));
    selector.value=focus;
    const label=node('label','Направление');label.append(selector);actions.append(label);
    [150,300,500].forEach((price,i)=>{
      const cost=discount?price*9/10:price;
      const data={name:cost+' ₽',rarity:['U','R','E'][i],effect:['От обычных до редких','От необычных до эпических','Только редкие и эпические'][i]};
      const b=card(data,['Базовый','Продвинутый','Высший'][i],cost>me.wallet?'Не хватает '+(cost-me.wallet)+' ₽':'Купить  →',()=>command('buy',{price,wave,focus:selector.value,tx:me.last_tx+1}));
      b.dataset.price=price;b.disabled=cost>me.wallet;
    });
    if(players.length>1){
      const target=node('select','');target.id='to';target.setAttribute('aria-label','Получатель перевода');
      for(const p of players.filter(p=>p.id!==me.id))target.add(new Option(Scene.names[p.class],p.id));
      if(to)target.value=to;
      const input=node('input','');input.type='number';input.min=1;input.max=me.wallet;input.value=amount;input.id='amount';input.setAttribute('aria-label','Сумма перевода');
      actions.append(target,input,button('Передать ₽',()=>command('transfer',{wave,to:Number(target.value),amount:Number(input.value),tx:me.last_tx+1})));
    }
    const proceed=button(wave%4===3?'К голосованию':'Готов к бою',()=>command('continue',{wave}));
    proceed.id='proceed';proceed.className='primary';actions.append(proceed);
  }
}
