'use strict';
// A non-modal drawer. Only its own bounds receive pointer events; combat
// continues and the reward/vote state remains authoritative on the server.
let lastDesk='',deskPage=null,deskReturn=null,deskSession=null,deskPhase=null,deskWave=null,deskOffer=null;
function deskAvailable(){
  return !replay&&state&&me&&['campaign','endless'].includes(state.mode)&&
    ['practice','shop','reward','vote','countdown'].includes(state.phase);
}
function setDesk(page,back=null){
  if(!deskAvailable())return;
  if(document.activeElement?.closest('#break'))document.activeElement.blur();
  deskPage=page;deskReturn=back;lastDesk='';drawProgression();
}
function toggleRewards(){
  if(!deskAvailable())return false;
  if(deskPage==='reward'){
    const back=deskReturn==='shop'?'shop':deskReturn==='vote'?'vote':null;
    setDesk(back);
  }else{
    setDesk('reward',deskPage);
  }
  return true;
}
function closeProgression(){
  if(!deskAvailable()||!deskPage)return false;
  setDesk(null);return true;
}
function selectProgressionKey(code){
  if(!deskAvailable()||$('break').hidden||$('break').dataset.page!==deskPage||!['reward','vote'].includes(deskPage))return false;
  const match=code.match(/^(?:Digit|Numpad)([1-5])$/);
  if(!match)return false;
  const button=$('decisions').querySelectorAll('button.pick')[Number(match[1])-1];
  if(!button||button.disabled)return false;
  button.click();return true;
}
document.getElementById('reward-button').onclick=toggleRewards;
document.getElementById('shop-button').onclick=()=>setDesk(deskPage==='shop'?null:'shop');
document.getElementById('vote-button').onclick=()=>setDesk(deskPage==='vote'?null:'vote');
document.getElementById('close-desk').onclick=()=>closeProgression();
function drawProgression(){
  const {phase,wave,run,players}=state;
  const panel=$('break'),toolbar=$('progress-tools');
  if(!deskAvailable()){
    panel.hidden=toolbar.hidden=true;lastDesk='';deskPage=deskReturn=null;
    deskSession=deskPhase=deskWave=deskOffer=null;return;
  }
  toolbar.hidden=false;
  const canShop=phase==='shop',canVote=run.ballot.length>0;
  const offer=me.offer,paid=offer&&(offer.source==='shop'||offer.source==null&&phase==='shop');
  const first=deskSession!==state.session;
  const enteringShop=canShop&&(first||deskPhase!=='shop'||deskWave!==wave);
  if(first){deskPage=null;deskReturn=null;}
  // Market opens once at the start of a break, only if no other page is
  // selected. All tabs remain visible and an opened tab survives wave changes.
  if(paid&&(first||deskOffer!==offer.id)&&canShop&&deskPage==='shop'){
    deskPage='reward';deskReturn='shop';
  }else if(enteringShop&&!deskPage){
    deskPage=paid?'reward':'shop';
  }else if(phase==='reward'&&!deskPage&&offer){
    deskPage='reward';
  }else if(canShop&&deskPage==='reward'&&deskOffer!=null&&!offer){
    deskPage='shop';deskReturn=null;
  }
  deskSession=state.session;deskPhase=phase;deskWave=wave;deskOffer=offer?.id??null;
  const rewardButton=$('reward-button'),shopButton=$('shop-button'),voteButton=$('vote-button');
  const label=(el,text)=>{if(el.textContent!==text)el.textContent=text;};
  const badge=offer?1+(offer.queued||0):0;
  label(rewardButton,Comms.hints('[C]')+' '+(offer?.source==='boss'?'Легенда':'Таланты')+(badge?' · '+badge:''));
  rewardButton.title=Comms.hints('C — открыть/свернуть улучшения');
  rewardButton.classList.toggle('available',badge>0);
  shopButton.hidden=voteButton.hidden=false;
  shopButton.title=canShop?'Магазин открыт. Покупки и переводы доступны.':'Магазин доступен для просмотра. Покупки только в перерыве.';
  shopButton.classList.toggle('available',canShop&&!me.confirmed);
  label(shopButton,paid?'Магазин · 1 ждёт':canShop&&!me.confirmed?'Магазин · открыт':'Магазин');
  voteButton.classList.toggle('available',canVote&&me.vote==null);
  label(voteButton,canVote?(me.vote!=null?'Голос ✓':'Проекты · '+Math.ceil((run.vote_left??run.left)/config.hz)+'с'):'Проекты');
  for(const [button,page] of [[rewardButton,'reward'],[shopButton,'shop'],[voteButton,'vote']]){
    const expanded=String(deskPage===page);
    if(button.getAttribute('aria-expanded')!==expanded)button.setAttribute('aria-expanded',expanded);
  }
  const short=$('progress-short');
  short.hidden=!['shop','countdown'].includes(phase)||(canShop&&deskPage==='shop');
  label(short,(phase==='countdown'?'Волна '+(wave+1)+' · ':'Перерыв · ')+Math.ceil(run.left/config.hz)+' с');
  panel.hidden=!deskPage;
  if(panel.hidden){lastDesk='';return;}
  const previousPage=panel.dataset.page;
  panel.dataset.page=deskPage;
  panel.classList.toggle('legend-mode',deskPage==='reward'&&offer?.source==='boss');
  const voteWave=run.vote_wave||wave;
  const left=deskPage==='vote'?(run.vote_left??run.left):deskPage==='reward'&&offer?.expires_at&&phase!=='reward'?
    Math.max(0,offer.expires_at-state.tick):run.left;
  label($('seconds'),
    deskPage==='shop'&&!canShop?'Закрыт для покупок':paid&&deskPage==='reward'?'Без срока':left?Math.ceil(left/config.hz)+' с':'');
  $('seconds').title=deskPage==='shop'?'Покупки только в межволновой перерыв':'До автоматического решения';
  label($('round'),deskPage==='vote'?'Волна '+voteWave+' · проект':
    deskPage==='reward'&&offer?'Волна '+(offer.wave||wave)+' · выбор':'Этап '+Math.ceil(wave/4)+' · Волна '+wave);
  label($('purse'),me.wallet+' ₽');
  // Currency and the active timer tick while the player is aiming. They
  // update only their text: never replace an active card or its info toggle
  // when unrelated enemies are killed or another player gets ready.
  const relevant=deskPage==='reward'?[offer?.id,offer?.queued,!offer?me.levels:null]:
    deskPage==='vote'?[voteWave,run.ballot,run.projects,players.map(p=>[p.vote,p.online])]:
    [offer?.id,me.last_tx,me.confirmed,run.projects,players.map(p=>[p.id,p.class,p.online])];
  const key=JSON.stringify([state.session,wave,phase,deskPage,...relevant]);
  const refreshShop=()=>{
    if(deskPage!=='shop')return;
    const blocked=!canShop||!!offer||me.confirmed;
    for(const b of $('decisions').querySelectorAll('button[data-price]')){
      const cost=Number(b.dataset.cost);
      b.disabled=blocked||cost>me.wallet;
      b.title=!canShop?'Покупки доступны только в перерыве':offer?'Сначала выберите награду':
        me.confirmed?'Вы уже готовы к бою':cost>me.wallet?'Не хватает '+(cost-me.wallet)+' ₽':'Купить пакет';
      label(b.querySelector('.buy-state'),!canShop?'В перерыве':offer?'Ждёт награда':
        me.confirmed?'Вы готовы':cost>me.wallet?b.title:'Купить');
    }
    if($('focus'))$('focus').disabled=blocked;
    if($('to'))$('to').disabled=blocked;
    if($('amount')){$('amount').disabled=blocked;$('amount').max=me.wallet;}
    const give=$('transfer');
    if(give){
      const online=players.some(p=>p.id===Number($('to').value)&&p.online);
      give.disabled=blocked||!online;
      give.title=online?'':'Получатель не в сети';
    }
  };
  if(key===lastDesk){refreshShop();return;}
  lastDesk=key;
  const decisions=$('decisions'),actions=$('actions'),scroll=previousPage===deskPage?panel.scrollTop:0;
  const focus=$('focus')?.value||'any',amount=$('amount')?.value||'50',to=$('to')?.value;
  const openDetails=new Set(Array.from(decisions.querySelectorAll('details[open]'),el=>el.dataset.choice));
  decisions.replaceChildren();$('shop-focus').replaceChildren();actions.replaceChildren();actions.classList.remove('shop-actions');
  requestAnimationFrame(()=>{if(key===lastDesk)panel.scrollTop=scroll;});
  const title=(head,body)=>{$('breakTitle').textContent=head;$('subtitle').textContent=body;};
  const node=(type,label)=>{const n=document.createElement(type);n.textContent=label;return n};
  const button=(label,fn)=>{const n=node('button',label);n.onclick=fn;return n};
  const card=(data,caption,footer,fn,number=null)=>{
    const row=node('div','');row.className='choice-row';
    const b=button('',fn);b.className='pick '+(data.rarity||'project');
    const effect=talentEffect(data);
    b.title=effect+(data.requires?' · Требуется '+data.requires:'');
    const main=node('div','');main.className='choice-main';
    main.append(node('strong',data.name),node('small',caption));
    if(number!=null){
      const key=node('kbd',String(number));key.className='choice-key';
      b.append(key);
    }
    const foot=node('b',footer);foot.className='choice-foot';
    b.append(main,foot);
    row.append(b);decisions.append(row);
    const text=node('span',effect);text.className='choice-effect';
    const split=effect.match(/^(.+?);\s*(−.+)$/);
    if(data.id==='patcher.wave.103'){
      const [bonus]=data.effect.split(';');
      text.replaceChildren(node('em',bonus),node('em','Огонь по союзникам! Обычные шприцы наносят урон. Лечение безопасно при ПКМ.'));
    }else if(split){
      text.replaceChildren(node('em',split[1]),node('em',split[2]));
    }
    if(number!=null){
      // A concise row stays visible in combat; descriptions and exact
      // parameter previews are available on demand, not over the battle.
      row.classList.add('has-details');
      const brief=node('span',effect);brief.className='choice-brief';
      brief.setAttribute('aria-hidden','true');main.append(brief);
      const detail=node('details','');detail.className='choice-detail';
      detail.dataset.choice=data.id||'project-'+number;
      const summary=node('summary','ⓘ');summary.title='Показать описание';
      summary.setAttribute('aria-label','Описание: '+data.name);
      const body=node('div','');body.className='choice-body';body.append(text);
      if(data.requires)body.append(node('small','Требуется: '+data.requires));
      detail.append(summary,body);row.append(detail);detail.open=openDetails.has(detail.dataset.choice);
      detail.ontoggle=()=>{
        if(detail.isConnected&&detail.open)for(const other of decisions.querySelectorAll('details[open]'))if(other!==detail)other.open=false;
      };
    }else{
      main.append(text);
    }
    return b;
  };
  if(deskPage==='reward'){
    if(!offer){
      const acquired=config.playable.filter(t=>me.levels[t.id]);
      title('Таланты','Свободных наград пока нет. Следующий выбор появится после волны или покупки.'+(acquired.length?' Уже получено: '+acquired.length+'.':''));
      for(const data of acquired){
        const b=card(data,(data.scope==='common'?'Общий':Scene.names[me.class]),'ур. '+me.levels[data.id],()=>{});
        b.disabled=true;b.classList.add('read-only');
      }
      return;
    }
    const {id,choices}=offer;
    const source=offer.source||(phase==='shop'?'shop':wave%4===0?'boss':'wave');
    panel.classList.toggle('legend-mode',source==='boss');
    title(source==='shop'?'Куплено':source==='boss'?'Легендарный талант':'Выберите талант',
      Comms.hints('1–5 — выбрать · C — свернуть.')+(source==='shop'?' Купленный выбор сохранится до вашего решения.':'')+(offer.queued?' В очереди ещё '+offer.queued+'.':'')+' ⓘ — описание.');
    const labels={C:'Обычный',U:'Необычный',R:'Редкий',E:'Эпический',L:'Легендарный'};
    for(const [index,key] of choices.entries()){
      const data=config.playable.find(t=>t.id===key),level=me.levels[key]||0;
      if(!data)continue;
      const scope=data.scope==='common'?'Общий':Scene.names[me.class];
      const b=card(data,labels[data.rarity]+' · '+scope,'ур. '+level+' → '+(level+1),()=>command('choose',{offer:id,talent:key}),index+1);
      b.dataset.talent=key;
      const rarity=node('span',labels[data.rarity]);rarity.className='rarity';
      b.querySelector('.choice-foot').prepend(rarity);
      b.querySelector('small').textContent=scope;
      b.title=[source==='shop'?'Магазин':source==='boss'?'Преподаватель':'Волна',key].join(' · ')+'\n'+b.title;
      const rows=offer.preview?.[key];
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
        b.closest('.choice-row').querySelector('.choice-body').append(diff);
      }
    }
  }else if(deskPage==='vote'){
    const online=players.filter(p=>p.online);
    title('Проекты команды',canVote?'1–3 — голосовать · бой продолжается.':'Голосования сейчас нет. Все проекты можно просмотреть.');
    if(!canVote){
      for(const [i,data] of config.projects.entries()){
        const level=run.projects.filter(k=>k===i).length;
        const b=card(data,level?'Уже работает':'Не выбран',level?'ур. '+level:'—',()=>{});
        b.disabled=true;b.classList.add('read-only');
      }
      return;
    }
    for(const [index,i] of run.ballot.entries()){
      const n=online.filter(p=>p.vote===i).length;
      const level=run.projects.filter(k=>k===i).length;
      const b=card(config.projects[i],'ур. '+(level+1), (me.vote===i?'✓ ':'')+n+'/'+online.length,()=>command('vote',{wave:voteWave,project:i}),index+1);
      b.disabled=me.vote!=null;
      b.classList.toggle('selected',me.vote===i);
    }
  }else if(deskPage==='shop'){
    const discount=run.projects.includes(10);
    title('Магазин',(canShop?'':'Покупки откроются в перерыве. ')+(discount?'Скидка 10%.':'')+(canShop&&me.confirmed?' Вы готовы.':''));
    $('actions').classList.add('shop-actions');
    const selector=node('select','');selector.id='focus';selector.setAttribute('aria-label','Фокус магазина');
    for(const [k,v] of Object.entries({any:'Без фокуса',attack:'Атака',defense:'Защита',special:'Специализация'}))selector.add(new Option(v,k));
    selector.value=focus;
    const label=node('label','Направление');label.append(selector);$('shop-focus').append(label);
    [150,300,500].forEach((price,i)=>{
      const cost=discount?price*9/10:price;
      const data={name:['Базовый','Продвинутый','Высший'][i],rarity:['U','R','E'][i],effect:['От обычных до редких','От необычных до эпических','Только редкие и эпические'][i]};
      const b=card(data,'',cost+' ₽',()=>command('buy',{price,wave,focus:selector.value,tx:me.last_tx+1}));
      const action=node('span','');action.className='buy-state';action.id='buy-'+price;
      b.querySelector('.choice-foot').append(action);
      b.setAttribute('aria-describedby',action.id);
      b.setAttribute('aria-label',data.name+' · '+cost+' ₽');
      b.dataset.price=price;b.dataset.cost=cost;
    });
    if(offer){const notice=button('Награда ждёт выбора →',()=>setDesk('reward','shop'));notice.className='shop-pending';actions.append(notice);}
    if(players.length>1){
      const target=node('select','');target.id='to';target.setAttribute('aria-label','Получатель перевода');
      for(const p of players.filter(p=>p.id!==me.id)){
        const option=new Option(Scene.names[p.class]+(p.online?'':' · нет связи'),p.id);
        option.disabled=!p.online;
        target.add(option);
      }
      // Never silently redirect a prepared transfer when its recipient disconnects.
      if(to)target.value=to;
      target.onchange=refreshShop;
      const input=node('input','');input.type='number';input.min=1;input.max=me.wallet;input.value=amount;input.id='amount';input.setAttribute('aria-label','Сумма перевода');
      const give=button('Передать ₽',()=>{
        const id=Number(target.value);
        if(!state?.players.some(p=>p.id===id&&p.online)){status(messages.recipient_offline);return;}
        command('transfer',{wave,to:id,amount:Number(input.value),tx:me.last_tx+1});
      });
      give.id='transfer';
      actions.append(target,input,give);
    }
    const proceed=button(me.confirmed?'Готов ✓':'Готов к бою',()=>command('continue',{wave}));
    proceed.id='proceed';proceed.className='primary';proceed.disabled=!canShop||me.confirmed;actions.append(proceed);
    refreshShop();
  }
}
