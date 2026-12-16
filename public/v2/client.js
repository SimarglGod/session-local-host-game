'use strict';
const $=id=>document.getElementById(id);
const query=new URLSearchParams(location.search);
const replay=query.has('replay');
const encoder=new TextEncoder(),decoder=new TextDecoder();
let ws,config,state,me,seq=0,fire=false,angle=0,lastSent=0,bytes=0,frames=0;
const keys=new Set();
const messages={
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
  ws.onopen=()=>send({v:8,token:sessionStorage.getItem('v2.token')});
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
      if(!['stale_session','invalid_input'].includes(packet.code)){
        status(messages[packet.code]||packet.code);
        if(config)setTimeout(()=>status(''),2200);
      }
    }else if(packet.op==='welcome'){
      sessionStorage.setItem('v2.token',packet.token);
      setup(packet);
    }else if(packet.op==='full') update(packet);
  };
}
async function setup(packet){
  config=packet;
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
  me=state.players.find(p=>p.id===config.id);
  if(reset){clearInput();seq=0;}
  seq=Math.max(seq,me.ack);
  const waiting=state.phase==='lobby';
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
  $('time').textContent=Math.ceil((config.limit-state.tick)/config.hz)+' с';
  const boss=state.enemies.find(e=>e.art==='shizik');
  $('boss').textContent=boss?'I  ·  Шизик   '+Math.ceil(100*boss.hp/boss.max_hp)+'%':'Корпус';
  meter('developer','Разработчик',state.dev_hp,config.dev_max);
  meter('player',Scene.names[me.class],me.hp,me.max_hp);
  $('hint').textContent=me.hp<=0?'Наблюдение':me.class===0?
    'WASD · ЛКМ · '+(me.reload?'Перезарядка '+(me.reload/config.hz).toFixed(1)+' с':'Патроны '+me.ammo+' · R'):'WASD · Движение';
}
$('ready').onclick=()=>command('ready',{value:!me.ready});
$('start').onclick=()=>command('start');
$('release').onclick=()=>command('release');
$('restart').onclick=()=>{if(confirm('Начать тренировку заново для всей команды?'))command('restart',{confirm:true});};
$('back').onclick=()=>{if(confirm('Вернуть всю команду в лобби?'))command('lobby',{confirm:true});};
function clearInput(){keys.clear();fire=false;}
function input(){
  if(replay || state?.phase!=='practice' || !me?.online || ws?.readyState!==WebSocket.OPEN)return;
  const held=code=>Number(keys.has('Key'+code));
  command('input',{seq:++seq,dx:held('D')-held('A'),dy:held('S')-held('W'),angle,fire,reload:!!held('R')});
  lastSent=performance.now();
}
window.addEventListener('keydown',e=>{
  if(e.code==='F3'){e.preventDefault();$('stats').hidden=!$('stats').hidden;return;}
  if(!e.repeat){keys.add(e.code);input();}
});
window.addEventListener('keyup',e=>{keys.delete(e.code);input();});
function aim(e){angle=Math.atan2(e.clientY-innerHeight/2,e.clientX-innerWidth/2);}
window.addEventListener('pointermove',aim);
window.addEventListener('pointerdown',e=>{if(e.target===G.render.canvas && !e.button){aim(e);fire=true;input();}});
window.addEventListener('pointerup',()=>{fire=false;input();});
window.addEventListener('blur',()=>{clearInput();input();});
setInterval(()=>{if(performance.now()-lastSent>25)input();},16);
let lastFrame=0;
function draw(t){
  if(state && state.phase!=='lobby' && t-lastFrame>=($('quality').value==='low'?32:15)){
    Scene.paint(config,state,me);
    lastFrame=t;
    frames++;
  }
  requestAnimationFrame(draw);
}
requestAnimationFrame(draw);
setInterval(()=>{
  if(config && state)$('stats').textContent=G.render.mode+' · '+frames+' FPS\n'+config.hz+' Гц · тик '+state.tick+
    '\n'+bytes+' Б/с · сеанс '+state.session;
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
