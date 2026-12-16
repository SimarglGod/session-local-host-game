'use strict';
const $=id=>document.getElementById(id);
const query=new URLSearchParams(location.search);
const replay=query.has('replay');
const encoder=new TextEncoder(),decoder=new TextDecoder();
let ws,config,state,me,seq=0,fire=false,angle=0,lastSent=0,bytes=0,frames=0;
const keys=new Set();
const modes={practice:'Тренировка',drill:'Три волны',sandbox:'Песочница'};
const names={dev:'Разработчик',power:'Энергия',compute:'Вычисления',service:'Обслуживание',storage:'Резерв'};
const messages={
  no_boss:'Шизик побеждён. Начните новую волну.',
  full:'Все восемь мест заняты',duplicate:'Это место уже занято в другой вкладке',
  in_progress:'Тренировка уже идёт',version:'Версия клиента устарела',occupied:'Класс уже занят',
  not_ready:'Дождитесь готовности команды',host_only:'Доступно только хосту'
};
function status(text){
  $('status').hidden=!text;
  $('status').textContent=text;
}
function send(data){
  if(ws?.readyState===WebSocket.OPEN) ws.send(encoder.encode(JSON.stringify(data)));
}
function command(op,extra={}){
  if(!replay && state) send({session:state.session,command:{op,...extra}});
}
function connect(){
  ws=new WebSocket((location.protocol==='https:'?'wss://':'ws://')+location.host+'/ws');
  ws.binaryType='arraybuffer';
  ws.onopen=()=>send({v:8,delta:true,token:sessionStorage.getItem('v2.token')});
  ws.onclose=()=>{
    clearInput();
    status('Восстанавливаем соединение…');
    setTimeout(connect,1100);
  };
  ws.onmessage=e=>{
    bytes+=e.data.byteLength;
    const packet=JSON.parse(decoder.decode(e.data));
    if(packet.op==='error'){
      if(packet.code==='expired'){sessionStorage.removeItem('v2.token');return;}
      if(['version','full','in_progress'].includes(packet.code)){
        ws.onclose=null;
        if(packet.code==='in_progress'||packet.code==='full')setTimeout(connect,5000);
      }
      if(packet.code==='duplicate'){status('Ожидаем освобождения подключения…');return;}
      if(!['stale_session','invalid_input','paused'].includes(packet.code)){
        status(messages[packet.code]||packet.code);
        if(config)setTimeout(()=>status(''),2200);
      }
    }else if(packet.op==='welcome'){
      sessionStorage.setItem('v2.token',packet.token);
      setup(packet);
    }else if(packet.op==='full'||packet.op==='delta'){
      const next=restoreSnapshot(state,packet,config.hz);
      if(!next){ws.close();return;}
      update(next);
    }
  };
}
async function setup(packet){
  config=packet;
  $('mapChoice').replaceChildren(...Object.entries(config.maps).map(([id,m])=>new Option(m.title,id)));
  status('');
  document.querySelectorAll('.duration').forEach(el=>el.textContent=packet.limit/packet.hz);
  await Scene.init(config);
  const manifest=await (await fetch('/assets/sprites.json')).json();
  $('classes').replaceChildren(...config.classes.map((key,i)=>{
    const button=document.createElement('button');
    button.className='slot';
    button.style.setProperty('--ink',Scene.colors[i]);
    button.innerHTML='<img alt=""><strong></strong><span></span>';
    button.firstChild.src='/'+manifest['pl_'+key];
    button.querySelector('strong').textContent=Scene.names[i];
    button.onclick=()=>command('select',{class:key});
    return button;
  }));
  if(state?.phase==='lobby') lobby();
}
function lobby(){
  $('mapChoice').value=state.map_id;
  $('modeChoice').value=state.mode;
  $('modeChoice').disabled=$('mapChoice').disabled=state.host!==me.id;
  $('mission').textContent=state.mode==='sandbox'?'Хост управляет сценой через F2. Для спасения союзника удерживайте E.':
    'Защитите '+(state.map_id==='twin'?'обоих разработчиков':'разработчика')+
    (state.mode==='drill'?' в трёх волнах по ':' в течение ')+config.limit/config.hz+' с. Для спасения союзника удерживайте E.';
  $('count').textContent=state.players.length+' / '+config.classes.length;
  $('role').textContent=(me.id===state.host?'Хост':'Участник')+'  /  Игрок '+me.id;
  Array.from($('classes').children).forEach((btn,i)=>{
    btn.disabled=state.players.some(p=>p.id!==me.id && p.class===i);
    btn.setAttribute('aria-pressed',String(me.class===i));
    btn.lastChild.textContent=btn.disabled?'Занято':config.hp[i]+' HP';
  });
  $('roster').replaceChildren(...state.players.map(p=>{
    const row=document.createElement('div');
    row.className='person';
    row.innerHTML='<b></b><span></span>';
    row.firstChild.textContent=(p.id===me.id?'Вы':('№'+p.id))+' · '+(Scene.names[p.class]||'Без класса');
    row.firstChild.style.color=Scene.colors[p.class]||'inherit';
    row.lastChild.textContent=!p.online?'Нет связи':p.ready?'Готов':'Выбор';
    row.lastChild.className=p.ready?'ok':'';
    return row;
  }));
  $('release').disabled=me.class===null;
  $('ready').disabled=me.class===null;
  $('ready').textContent=me.ready?'Отменить готовность':'Я готов';
  $('start').hidden=state.host!==me.id;
  $('start').disabled=!state.players.every(p=>p.online && p.ready);
}
function meter(id,label,health,max){
  const el=$(id);
  if(!el.children.length)el.innerHTML='<span></span><div></div>';
  el.firstChild.textContent=label+' · '+Math.ceil(health)+' / '+max;
  el.style.setProperty('--hp',health/max*100+'%');
}
function update(next){
  const reset=next.session!==state?.session;
  state=next;
  config.map=config.maps[state.map_id];
  document.querySelector('.mode').textContent=config.map.title+' · '+modes[state.mode];
  me=state.players.find(p=>p.id===config.id);
  if(reset||next.paused)clearInput();
  if(reset){
    seq=0;
    lastFrame=0;
    samples.length=historySeconds.length=0;
    frames=bytes=0;
    measuredAt=performance.now();
  }
  seq=Math.max(seq,me.ack);
  const waiting=state.phase==='lobby';
  $('pause').hidden=state.phase!=='practice'||state.players.length!==1||replay;
  $('pause').textContent=state.paused?'Продолжить':'Пауза';
  $('paused').hidden=!state.paused;
  if(reset||waiting||me.id!==state.host||state.mode!=='sandbox'||state.phase!=='practice')$('sandbox').hidden=true;
  document.body.classList.toggle('waiting',waiting);
  G.render.canvas.hidden=waiting;
  $('lobby').hidden=!waiting;
  $('hud').hidden=waiting;
  $('restart').hidden=$('back').hidden=waiting || me.id!==state.host || replay;
  $('result').hidden=!['won','lost'].includes(state.phase);
  if(waiting){lobby();return;}
  if(!$('result').hidden){
    $('result').querySelector('h2').textContent=state.phase==='won'?'Зачёт!':'Попробуйте ещё';
    $('result').querySelector('p').textContent=me.id===state.host?'Начните заново или вернитесь в лобби.':'Ожидаем решения хоста.';
  }
  $('time').textContent=state.mode==='sandbox'?(me.id===state.host?'F2':'∞'):(state.mode==='drill'?state.wave+'/3 · ':'')+
    Math.ceil((config.limit-state.tick+state.wave_start)/config.hz)+' с';
  const boss=state.enemies.find(e=>e.art==='shizik');
  $('boss').textContent=boss?'I  ·  Шизик   '+Math.ceil(100*boss.hp/boss.max_hp)+'%':'Врагов '+state.enemies.length;
  const targets=state.objectives.filter(o=>o.critical);
  $('minimap').title=state.objectives.map(o=>names[o.kind]+' '+Math.ceil(o.hp)+' / '+o.max_hp).join('\n');
  const total=targets.reduce((hp,o)=>hp+o.hp,0);
  const shield=targets[0].protection.shield;
  const title=targets.length===1?'Разработчик'+(shield?' ◈ '+Math.ceil(shield):''):
    'А '+Math.ceil(targets[0].hp)+'   Б '+Math.ceil(targets[1].hp);
  meter('developer',title,total,config.dev_max*targets.length);
  meter('player',Scene.names[me.class]+(me.protection.shield?' ◈ '+Math.ceil(me.protection.shield):''),me.hp,me.max_hp);
  const secs=until=>Math.ceil(Math.max(0,until-state.tick)/config.hz);
  const ability=(key,until)=>key+' '+(secs(until)||'✓');
  const resource=[me.reload?'Перезарядка '+(me.reload/config.hz).toFixed(1)+' с':'Патроны '+me.ammo+' · R',
    'Заряды '+me.missiles,ability('Расширение',me.primary_until)];
  $('hint').textContent=me.hp<=0?'Наблюдение':me.class<3?
    resource[me.class]+'   /   '+ability('ПКМ',me.secondary_until)+'   /   '+ability('Shift',me.shift_until):'WASD · Движение';
  const team=state.players.filter(p=>p.id!==me.id);
  $('team').textContent=team.map(p=>Scene.names[p.class]+'   '+(!p.online?'Нет связи':p.dead?'Погиб':p.downed_until?'✚ '+secs(p.downed_until)+' с':Math.ceil(p.hp)+' HP')).join('\n');
  const ally=team.filter(p=>p.downed_until && Math.hypot(me.x-p.x,me.y-p.y)<=config.reach)
    .sort((a,b)=>Math.hypot(a.x-me.x,a.y-me.y)-Math.hypot(b.x-me.x,b.y-me.y))[0];
  $('rescue').textContent=me.dead?'Возвращение после волны':me.downed_until?'До гибели '+secs(me.downed_until)+' с':
    ally?'Удерживайте E · '+Math.floor(ally.rescue/config.revive*100)+'%':'';
}
$('mapChoice').onchange=$('modeChoice').onchange=()=>command('configure',{map:$('mapChoice').value,mode:$('modeChoice').value});
$('pause').onclick=()=>command('pause',{value:!state.paused});
for(const button of $('sandbox').children)button.onclick=()=>command('sandbox',{action:button.dataset.action});
$('ready').onclick=()=>command('ready',{value:!me.ready});
$('start').onclick=()=>command('start');
$('release').onclick=()=>command('release');
$('restart').onclick=()=>{if(confirm('Начать тренировку заново для всей команды?'))command('restart',{confirm:true});};
$('back').onclick=()=>{if(confirm('Вернуть всю команду в лобби?'))command('lobby',{confirm:true});};
function clearInput(){keys.clear();fire=false;}
function input(shift=false,secondary=false){
  if(replay || state?.phase!=='practice' || state.paused || !me?.online || ws?.readyState!==WebSocket.OPEN)return;
  const held=code=>Number(keys.has('Key'+code));
  command('input',{seq:++seq,dx:held('D')-held('A'),dy:held('S')-held('W'),angle,fire,reload:!!held('R'),interact:!!held('E'),shift,secondary});
  lastSent=performance.now();
}
window.addEventListener('keydown',e=>{
  if(e.code==='F3'){
    e.preventDefault();
    if(!e.repeat && e.shiftKey && state)exportStats();
    else if(!e.repeat)$('stats').hidden=!$('stats').hidden;
    return;
  }
  if(e.code==='Escape' && !$('pause').hidden && !e.repeat){$('pause').click();return;}
  if(e.code==='F2' && !replay && state?.mode==='sandbox' && me?.id===state.host && state.phase==='practice'){
    e.preventDefault();if(!e.repeat)$('sandbox').hidden=!$('sandbox').hidden;return;
  }
  if(!e.repeat && !state?.paused){keys.add(e.code);input(e.code.startsWith('Shift'));}
});
window.addEventListener('keyup',e=>{keys.delete(e.code);input();});
function aim(e){angle=Math.atan2(e.clientY-innerHeight/2,e.clientX-innerWidth/2);}
window.addEventListener('pointermove',aim);
window.addEventListener('contextmenu',e=>{if(e.target===G.render.canvas)e.preventDefault();});
window.addEventListener('pointerdown',e=>{
  if(e.target!==G.render.canvas || state?.paused)return;
  aim(e);if(e.button===0)fire=true;input(false,e.button===2);
});
window.addEventListener('pointerup',e=>{if(!e.button){fire=false;input();}});
window.addEventListener('blur',()=>{clearInput();input();});
setInterval(()=>{if(performance.now()-lastSent>25)input();},16);
let lastFrame=0;
const samples=[],historySeconds=[];
let measuredAt=performance.now();
function exportStats(){
  const report={session:state.session,mode:state.mode,map:state.map_id,hz:config.hz,
    viewport:[innerWidth,innerHeight],renderer:G.render.mode,historySeconds};
  const link=document.createElement('a');
  link.download='session-'+state.session+'-'+state.tick+'.json';
  link.href=URL.createObjectURL(new Blob([JSON.stringify(report,null,2)],{type:'application/json'}));
  link.click();
  setTimeout(()=>URL.revokeObjectURL(link.href),2000);
}
function draw(t){
  if(state && state.phase!=='lobby' && t-lastFrame>=($('quality').value==='low'?32:15)){
    Scene.paint(config,state,me);
    if(lastFrame){
      samples.push(t-lastFrame);
      if(samples.length>300)samples.shift();
    }
    lastFrame=t;
    frames++;
  }
  requestAnimationFrame(draw);
}
requestAnimationFrame(draw);
setInterval(()=>{
  const now=performance.now(),seconds=(now-measuredAt)/1000;
  if(config && state && seconds>0.25 && state.phase!=='lobby'){
    const tail=[...samples].sort((a,b)=>b-a).slice(0,Math.ceil(samples.length/100));
    const rate=Math.round(frames/seconds),low=tail.length?Math.round(tail.length*1000/tail.reduce((a,b)=>a+b,0)):0;
    const traffic=Math.round(bytes/seconds);
    historySeconds.push({seconds,quality:$('quality').value,tick:state.tick,paused:state.paused,fps:rate,low1:low,
      bytesPerSecond:traffic,enemies:state.enemies.length,bullets:state.bullets.length,players:state.players.length});
    if(historySeconds.length>120)historySeconds.shift();
    $('stats').textContent=G.render.mode+' · '+rate+' FPS · 1% low '+low+'\n'+config.hz+' Гц · тик '+state.tick+
      '\n'+traffic+' Б/с · сеанс '+state.session+'\nВраги '+state.enemies.length+' · снаряды '+state.bullets.length+
      '\nShift + F3 · сохранить JSON';
  }
  measuredAt=now;
  bytes=0;frames=0;
},1000);
async function showReplay(){
  const [welcome,...snapshots]=await (await fetch('replay.json')).json();
  await setup(welcome);
  $('replay').hidden=false;
  $('frame').onchange=()=>update(snapshots[$('frame').selectedIndex]);
  $('frame').onchange();
  $('card').textContent=config.card.name;
  $('change').textContent=config.card.effect+' · '+config.card.before+' → '+config.card.after;
  $('change').title=config.card.id+' · '+config.card.rarity;
}
if(replay)showReplay();else connect();
