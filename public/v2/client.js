'use strict';
const $=id=>document.getElementById(id);
const query=new URLSearchParams(location.search);
const replay=query.has('replay');
const encoder=new TextEncoder(),decoder=new TextDecoder();
let decoded=0,packed=0,received=0;
let ws,config,state,me,seq=0,fire=false,altFire=false,angle=0,lastSent=0,bytes=0,frames=0;
let reconnectTimer=0,hudDirty=false,lastGaugeFrame=0,lastAppliedAt=0;
const STALE_FRAME_MS=1800;
const arenaPacer=new FramePacer(),gaugePacer=new FramePacer();
// Roster slots survive disconnects; benchmark only observed online peers.
let measuredOnlineMin=null,measuredSocketContinuous=false;
function reconnect(socket,delay){
  if(ws!==socket)return;
  clearTimeout(reconnectTimer);
  reconnectTimer=setTimeout(()=>{
    reconnectTimer=0;
    if(ws===socket)connect();
  },delay);
}
const keys=new Set();
const activePhase=s=>!!s&&['practice','shop','countdown','reward','vote'].includes(s.phase);
let cursorPixels=0;
const specialties=['Огонь очередями','Самонаведение','Урон аурой','Вызов агентов','Лазер','Постройки','Ударные волны','Лечение'];
const guide=[
  ['Огонь очередями','Антиспам','Рывок','R перезаряжает магазин'],
  ['Самонаведение','Круговой залп','Скачок','Каждая из трёх ракет восстанавливается отдельно'],
  ['Расширение','Перегрузка','Ускорение','Аура наносит урон автоматически'],
  ['Вызов агента','Агенты команде','Обмен позициями','Q меняет приказ, X распускает агента под курсором'],
  ['Лазер','Мощный луч','Свободный ход','Удерживайте луч на цели для нагрева'],
  ['Строительство','Разгон сети','Барьер','Удерживайте E для ремонта или улучшения. Q меняет тип, V переносит, X разбирает здание'],
  ['Волна','Сингулярность','Инерция','Восемь попаданий открывают разрыв'],
  ['Обычные шприцы','Удерживайте: отдельная обойма мутагена','Откат','Лечите союзников на линии выстрела. ПКМ не тратит ЛКМ; отпустите её для обычного огня. R перезаряжает ЛКМ, Q показывает состав']
];
const structures=['Турель','Артиллерия','Лазер','Станция','Генератор','Перехватчик','Узел','Стена','Сервер'];
const profiles=['Штурмовой','Тяжёлый','Снайпер','Диверсант'];
const orders=['Свободный бой','Следовать','Эскорт','Охрана'];
function describe(i){
  if(i==null)return 'Выберите свободный класс, чтобы посмотреть его умения. В бою удерживайте Tab для подсказки.';
  const [main,alt,shift,extra]=guide[i];
  return 'ЛКМ · '+main+'     ПКМ · '+alt+'     Shift · '+shift+'\n'+Comms.hints(extra+' · G/СКМ метка · H помощь · Enter чат');
}
const modes={campaign:'Кампания',endless:'Вечная сессия',practice:'Тренировка',drill:'Три волны',sandbox:'Песочница'};
const names={dev:'Разработчик',power:'Энергия',compute:'Вычисления',service:'Обслуживание',storage:'Резерв'};
const messages={
  unavailable:'Талант ещё не доступен',ineligible:'Проверьте класс и уровень таланта',
  pool:'Недостаточно доступных направлений. Смените фокус. Деньги сохранены.',
  invalid_vote:'Голос уже принят или голосование закрыто',funds:'Недостаточно средств',
  invalid_tx:'Проверьте сумму и получателя',shop_closed:'Магазин закрыт',invalid_offer:'Выбор уже принят или время истекло',
  no_boss:'Шизик побеждён. Начните новую волну.',
  full:'Все восемь мест заняты',duplicate:'Это место уже занято в другой вкладке',
  in_progress:'Игра уже идёт',version:'Версия клиента устарела',occupied:'Класс уже занят',
  recipient_offline:'Получатель не в сети. Деньги остались у вас.',
  not_ready:'Дождитесь готовности команды',host_only:'Доступно только хосту',
  invalid_ping:'Метка вне карты',ping_unavailable:'Метки доступны во время игры'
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
let lastTacticalPing=-Infinity;
function requestTacticalPing(point){
  if(replay||!activePhase(state)||state.paused||!me?.online||ws?.readyState!==WebSocket.OPEN)return;
  if(!point.every(Number.isFinite)||performance.now()-lastTacticalPing<1010)return;
  const map=config.maps[state.map_id];
  lastTacticalPing=performance.now();
  command('ping',{point:[Math.max(0,Math.min(map.w,point[0])),Math.max(0,Math.min(map.h,point[1]))]});
}
function pingAtCursor(){
  if(!me)return;
  const d=cursorPixels/Scene.scale;
  requestTacticalPing([me.x+Math.cos(angle)*d,me.y+Math.sin(angle)*d]);
}
function pingOnMinimap(e){
  if(e.button!==0||!state)return;
  const canvas=$('minimap'),r=canvas.getBoundingClientRect(),m=config.maps[state.map_id];
  const k=Math.min((canvas.width-16)/m.w,(canvas.height-16)/m.h);
  const x=((e.clientX-r.left-canvas.clientLeft)*canvas.width/canvas.clientWidth-(canvas.width-m.w*k)/2)/k;
  const y=((e.clientY-r.top-canvas.clientTop)*canvas.height/canvas.clientHeight-(canvas.height-m.h*k)/2)/k;
  if(x>=0&&x<=m.w&&y>=0&&y<=m.h)requestTacticalPing([x,y]);
}
$('minimap').addEventListener('click',pingOnMinimap);
function paintLag(now=performance.now()){
  const badge=$('net-lag');
  if(!badge)return;
  // This is applied-state age, not an RTT estimate or a claim that the
  // server is disconnected. Simulation and controls are never paused here.
  const age=now-lastAppliedAt;
  const stale=!replay&&lastAppliedAt>0&&activePhase(state)&&!state.paused&&me?.online&&
    ws?.readyState===WebSocket.OPEN&&!document.hidden&&age>=STALE_FRAME_MS;
  const title=stale?'Нет обновлений '+Math.floor(age/1000)+' с · переподключиться':'';
  if(stale&&badge.textContent!==title)badge.textContent=title;
  if(badge.hidden===!!stale)badge.hidden=!stale;
}
$('net-lag').addEventListener('click',()=>{
  if($('net-lag').hidden||ws?.readyState!==WebSocket.OPEN||performance.now()-lastAppliedAt<STALE_FRAME_MS)return;
  // Keep the existing sessionStorage token and ordinary reconnect route.
  // No forced reload, room reset, or automatic reconnect on momentary lag.
  clearInput();$('net-lag').hidden=true;ws.close();
});
function connect(){
  // No command or paint may reuse the previous socket's base. A welcome
  // has maps, but no selected map or session until the first full snapshot.
  clearTimeout(reconnectTimer);reconnectTimer=0;
  state=null;
  me=null;
  measuredSocketContinuous=false;
  measuredOnlineMin=null;
  hudDirty=false;
  lastAppliedAt=0;paintLag();
  clearInput();
  const socket=new WebSocket((location.protocol==='https:'?'wss://':'ws://')+location.host+'/ws');
  // config can belong to a previous connection until this socket joins.
  let joined=false;
  ws=socket;
  socket.binaryType='arraybuffer';
  socket.onopen=()=>{
    if(ws!==socket)return;
    send({v:8,delta:true,lz4:true,front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true,binary_moving:true,binary_lines:true,binary_enemies:true,binary_xor_moving:true,binary_events:true,token:sessionStorage.getItem('v2.token')});
  };
  socket.onclose=()=>{
    if(ws!==socket)return;
    measuredSocketContinuous=false;
    lastAppliedAt=0;paintLag();
    clearInput();
    BattleAudio.silence();
    status('Восстанавливаем соединение…');
    reconnect(socket,1100);
  };
  socket.onmessage=e=>{
    if(ws!==socket)return;
    const arrived=performance.now();
    bytes+=e.data.byteLength;
    let packet;
    try{
      const data=snapshotBytes(e.data);
      decoded+=data.length;
      if(data.buffer!==e.data)packed++;
      received++;
      packet=decodeSnapshot(data,decoder);
    }
    catch(error){console.warn('Snapshot decoding failed',error);socket.close();return;}
    if(packet.op==='lab_report'){Lab.save(packet);return;}
    if(packet.op==='error'){
      if(!joined&&packet.code==='expired'){sessionStorage.removeItem('v2.token');return;}
      if(!joined&&['version','full','in_progress'].includes(packet.code)){
        socket.onclose=null;
        if(packet.code==='in_progress'||packet.code==='full')reconnect(socket,5000);
      }
      if(!joined&&packet.code==='duplicate'){status('Ожидаем освобождения подключения…');return;}
      if(!['stale_session','invalid_input','paused','ping_cooldown'].includes(packet.code)){
        status(joined&&packet.code==='in_progress'?'Сейчас действие недоступно':messages[packet.code]||packet.code);
        if(joined)setTimeout(()=>{if(ws===socket&&socket.readyState===WebSocket.OPEN)status('');},2200);
      }
    }else if(packet.op==='welcome'){
      joined=true;
      // Negotiate only when the server advertises support (old hosts
      // continue to receive the original v8 hello and commands).
      if(Number.isInteger(packet.snapshot_credit)&&packet.snapshot_credit>0)send({snapshot_ack:0});
      sessionStorage.setItem('v2.token',packet.token);
      setup(packet,socket);
    }else if(packet.op==='full'||packet.op==='delta'){
      const restoreAt=performance.now();
      const next=restoreSnapshot(state,packet,config.hz);
      if(!next){console.warn('Snapshot base mismatch',state?.snapshot_id,packet.base_id);socket.close();return;}
      const restored=performance.now();
      update(next);
      lastAppliedAt=performance.now();
      if(!$('net-lag').hidden)paintLag(lastAppliedAt);
      // Acknowledge only after the actual packet has been restored/applied.
      if(config.snapshot_credit)send({snapshot_ack:next.snapshot_id});
      cost.decode.push(restoreAt-arrived);
      cost.restore.push(restored-restoreAt);

      const live=next.phase==='practice'&&!next.paused;
      if(live&&lastActive)cost.gap.push(arrived-lastActive);
      lastActive=live?arrived:0;
    }
  };
}
const classRoles=['Сдерживание толпы','Ракеты и цепи','Поле поддержки','Командование агентами','Луч и мощность','Инженерная оборона','Контроль пространства','Лечение и мутагены'];
let previewMap=null;
function paintLobbyMap(id){
  const m=config.maps[id],canvas=$('mapPreview'),ctx=canvas.getContext('2d');
  if(!m||previewMap===id)return;
  previewMap=id;
  $('mapPreviewName').textContent=m.title;
  $('mapPreviewMeta').textContent=m.esp.length+' · точки входа';
  canvas.setAttribute('aria-label',m.title+': '+m.esp.length+' точек входа противников; '+m.devs.filter(o=>o[0]==='dev').length+' разработчиков');
  const cw=canvas.width,ch=canvas.height,k=Math.min((cw-32)/m.w,(ch-24)/m.h),dx=(cw-m.w*k)/2,dy=(ch-m.h*k)/2;
  ctx.clearRect(0,0,cw,ch);ctx.save();ctx.translate(dx,dy);ctx.fillStyle='#33434f';ctx.fillRect(0,0,m.w*k,m.h*k);
  ctx.fillStyle='#121b25';for(const [x,y,w,h] of m.rects)ctx.fillRect(x*m.cell*k,y*m.cell*k,w*m.cell*k,h*m.cell*k);
  ctx.lineWidth=2;ctx.strokeStyle='#536678';ctx.strokeRect(0,0,m.w*k,m.h*k);
  for(const [i,[x,y]] of m.esp.entries()){
    ctx.fillStyle='#e8ad71';ctx.beginPath();ctx.moveTo(x*k,y*k-7);ctx.lineTo(x*k+7,y*k);ctx.lineTo(x*k,y*k+7);ctx.lineTo(x*k-7,y*k);ctx.closePath();ctx.fill();
    ctx.font='600 14px Segoe UI,sans-serif';ctx.fillStyle='#faddb8';ctx.textAlign='center';ctx.fillText(String(i+1),x*k,y*k-12);
  }
  for(const [kind,x,y] of m.devs){ctx.fillStyle=kind==='dev'?'#8bdaf7':'#8bc5b6';ctx.beginPath();ctx.arc(x*k,y*k,kind==='dev'?9:5,0,Math.PI*2);ctx.fill();}
  ctx.restore();
}
async function setup(packet,socket=null){
  if(config?.token!==packet.token || config?.id!==packet.id) measuredSession=null;
  config=packet;
  previewMap=null;
  Lab.setup(packet);
  document.title='Сессия · клиент 2.1.3 beta5 · сервер '+(packet.build||'архив');
  const badge=$('buildBadge');
  if(badge){const match=packet.build==='2.1.3 • Бета 5';badge.textContent=replay?'Архив · '+(packet.build||'повтор'):match?'2.1.3 Б5':'Клиент Б5 / '+(packet.build||'архив');badge.title='Клиент 2.1.3 Бета 5 · сервер '+(packet.build||'архив');badge.style.color=match||replay?'var(--sub)':'#ffb360';}
  $('mapChoice').replaceChildren(...Object.entries(config.maps).map(([id,m])=>new Option(m.title,id)));
  status('');
  document.querySelectorAll('.duration').forEach(el=>el.textContent=packet.limit/packet.hz);
  await Scene.init(packet);
  if(socket&&ws!==socket)return;
  const manifest=await (await fetch('/assets/sprites.json')).json();
  if(socket&&ws!==socket)return;
  $('classes').replaceChildren(...config.classes.map((key,i)=>{
    const button=document.createElement('button');
    button.className='slot';
    button.style.setProperty('--ink',Scene.colors[i]);
    button.innerHTML='<img alt=""><strong></strong><small class="class-role"></small><span></span>';
    button.firstChild.src='/'+manifest['pl_'+key];
    button.querySelector('strong').textContent=Scene.names[i];
    button.querySelector('.class-role').textContent=classRoles[i];button.title=specialties[i]+' · '+describe(i);
    button.onclick=()=>command('select',{class:key});
    return button;
  }));
  if(state?.phase==='lobby') lobby();
}
let rosterKey='';
function lobby(){
  const help=$('guide'),description=describe(me.class);
  if(help.dataset.description!==description){
    help.dataset.description=description;
    help.style.setProperty('--ink',Scene.colors[me.class]||'var(--amber)');
    if(me.class==null)help.textContent=description;
    else{
      const keys=document.createElement('span');
      keys.className='skills';
      for(const [i,name] of ['ЛКМ','ПКМ','Shift'].entries()){
        const skill=document.createElement('span'),key=document.createElement('kbd');
        key.textContent=name;skill.append(key,' '+guide[me.class][i]);keys.append(skill);
      }
      help.replaceChildren(keys,description.split('\n')[1]);
    }
  }
  $('mapChoice').value=state.map_id;
  paintLobbyMap(state.map_id);
  $('modeChoice').value=state.mode;
  $('modeChoice').disabled=$('mapChoice').disabled=state.host!==me.id;
  const campaign=['campaign','endless'].includes(state.mode);
  $('diffLabel').hidden=!campaign;
  $('difficulty').disabled=state.host!==me.id;
  $('difficulty').value=state.run.difficulty;
  $('mission').textContent=campaign?(state.mode==='campaign'?'Защитите разработчиков в 36 волнах и победите 9 преподавателей.':'Все семейства врагов с первой волны. После девятого этапа преподаватели выступают парами.'):state.mode==='sandbox'?'Хост управляет сценой через F2. Для спасения союзника удерживайте E.':
    'Защитите '+(state.map_id==='twin'?'обоих разработчиков':'разработчика')+
    (state.mode==='drill'?' в трёх волнах по ':' в течение ')+config.limit/config.hz+' с. Для спасения союзника удерживайте E.';
  if(campaign&&state.map_id==='twin')$('mission').textContent+=' Потеря любого из двух разработчиков означает поражение.';
  if(campaign&&state.map_id==='complex')$('mission').textContent+=' Защитите разработчика. Остальные четыре модуля помогают обороне.';
  $('count').textContent=state.players.length+' / '+config.classes.length;
  const ready=state.players.filter(p=>p.online&&p.ready).length;
  $('readySummary').textContent='В сети '+state.players.filter(p=>p.online).length+' из '+state.players.length;
  $('role').textContent=(me.id===state.host?'Хост':'Участник')+'  /  Игрок '+me.id;
  Array.from($('classes').children).forEach((btn,i)=>{
    btn.disabled=state.players.some(p=>p.id!==me.id && p.class===i);
    btn.setAttribute('aria-pressed',String(me.class===i));
    btn.lastChild.textContent=btn.disabled?'Занято':config.hp[i]+' HP';
  });
  const host=me.id===state.host;
  const offline=state.players.filter(p=>!p.online).length,all=ready===state.players.length;
  $('settings-title').textContent=host?'Параметры игры':'Настройки меняет хост';
  $('ready-count').textContent='Готовы '+ready+' из '+state.players.length;
  const note=me.class==null?'Выберите свободный класс':!me.ready?'Подтвердите готовность':
    offline?'Нет связи с игроками · '+offline:!all?'Ждём игроков · '+(state.players.length-ready):
    host?'Вся команда готова':'Ждём запуска от хоста';
  if($('ready-note').textContent!==note)$('ready-note').textContent=note;
  const roster=$('roster'),slots=$('classes').children;
  const key=JSON.stringify([me.id,slots.length,state.players.map(p=>[p.id,p.class,p.online,p.ready])]);
  if(key!==rosterKey){
    rosterKey=key;
    roster.replaceChildren(...state.players.map(p=>{
      const row=document.createElement('div');
      row.className='person';
      row.innerHTML='<b></b><span></span>';
      row.firstChild.textContent=(p.id===me.id?'Вы':('№'+p.id))+' · '+(Scene.names[p.class]||'Без класса');
      row.firstChild.style.color=Scene.colors[p.class]||'inherit';
      row.lastChild.textContent=!p.online?'Нет связи':p.ready?'Готов':'Выбор';
      row.lastChild.className=p.online&&p.ready?'ok':'';
      const icon=slots[p.class]?.firstChild;
      if(icon)row.prepend(icon.cloneNode());
      return row;
    }));
  }
  $('release').disabled=me.class===null;
  $('ready').disabled=me.class===null;
  $('ready').textContent=me.ready?'Отменить готовность':'Я готов';
  $('ready').classList.toggle('primary',!me.ready&&me.class!=null);
  $('start').hidden=!host;
  $('start').disabled=!all;
  $('start').classList.toggle('primary',all);
}
function update(next){
  const applyAt=performance.now();
  const reset=next.session!==state?.session;
  const phaseChanged=next.phase!==state?.phase||next.paused!==state?.paused;
  const priorBosses=state?.bosses||[],nextBosses=next.bosses||[];
  // Phase/arrival/defeat is critical public state, not ordinary HP paint.
  // A slow compositor must not postpone a received teacher phase.
  const bossPhaseChanged=priorBosses.length!==nextBosses.length||
    nextBosses.some((b,i)=>b.id!==priorBosses[i]?.id||b.phase!==priorBosses[i]?.phase);
  const priorRisks=state?.objective_risks||[],nextRisks=next.objective_risks||[];
  const riskChanged=priorRisks.length!==nextRisks.length||
    nextRisks.some((r,i)=>r.target!==priorRisks[i]?.target);
  const voteChanged=next.run?.vote_wave!==state?.run?.vote_wave||
    next.run?.ballot?.length!==state?.run?.ballot?.length;
  const previous=me;
  state=next;
  config.map=config.maps[state.map_id];
  me=state.players.find(p=>p.id===config.id);
  const online=next.players.filter(p=>p.online).length;
  const socketOpen=!replay&&ws?.readyState===WebSocket.OPEN&&!!me?.online;
  if(reset||next.paused||!activePhase(next))clearInput();
  if(reset){
    lastTacticalPing=-Infinity;
    seq=0;
    lastFrame=lastGaugeFrame=0;
    arenaPacer.reset();gaugePacer.reset();
    // Discard the incomplete interval and frame timings across sockets.
    // Keep completed samples on a resume, even after the last combat tick.
    lastActive=0;
    for(const values of Object.values(cost))values.length=0;
    samples.length=0;
    measuredOnlineMin=online;
    // First interval after resuming is conservatively not counted as a
    // continuously connected window; the lost time stays in disconnect evidence.
    measuredSocketContinuous=socketOpen&&measuredSession!==next.session;
    if(measuredSession===next.session){
      resumes++;
    }else{
      historySeconds.length=0;
      resumes=0;
      measuredSession=next.session;
    }
    decoded=received=packed=frames=bytes=0;
    measuredAt=performance.now();
  }else{
    measuredOnlineMin=Math.min(measuredOnlineMin??online,online);
    measuredSocketContinuous=measuredSocketContinuous&&socketOpen;
  }
  Comms.receive(state,reset);seq=Math.max(seq,me.ack);
  if(!replay)BattleHUD.observe(state,config);
  if(state.phase!=='lobby')Gauges.observe(state,me);
  if(reset||state.phase==='lobby'||me.id!==state.host||state.mode!=='sandbox'||state.phase!=='practice')$('sandbox').hidden=true;
  const urgent=reset||phaseChanged||bossPhaseChanged||riskChanged||voteChanged||replay||!activePhase(state)||
    previous?.offer?.id!==me.offer?.id||previous?.class!==me.class||!!(previous?.hp>0)!==!!(me.hp>0);
  if(urgent&&!(me.hp>0&&activePhase(state)))$('gauges').hidden=true;
  hudDirty=true;
  cost.apply.push(performance.now()-applyAt);
  // Accept every authoritative packet immediately, including delta bases.
  // Continuous HUD DOM work is coalesced to at most one paint per animation
  // frame. Phase changes and menus remain synchronous for control clarity.
  if(urgent)flushHud();
}
function flushHud(){
  if(!hudDirty||!state||!me)return;
  hudDirty=false;
  const at=performance.now();
  paintHud();
  cost.hud.push(performance.now()-at);
}
function paintHud(){
  document.querySelector('.mode').textContent=config.map.title+' · '+modes[state.mode];
  const waiting=state.phase==='lobby';
  $('pause').hidden=state.phase!=='practice'||state.players.length!==1||replay;
  $('pause').textContent=state.paused?'Продолжить':'Пауза';
  $('paused').hidden=!state.paused;
  document.body.classList.toggle('waiting',waiting);
  G.render.canvas.hidden=waiting;
  $('lobby').hidden=!waiting;
  $('hud').hidden=waiting;
  $('restart').hidden=$('back').hidden=waiting || me.id!==state.host || replay;
  $('result').hidden=!['won','lost'].includes(state.phase);
  drawProgression();
  if(waiting){lobby();return;}
  if(!$('result').hidden){
    drawScoreboard();
    $('result').querySelector('.eyebrow').textContent=modes[state.mode]+' · Волна '+state.wave;
    $('result').querySelector('h2').textContent=state.phase==='won'?'Зачёт!':lossReason(state);
    $('result').querySelector('#result-note').textContent=me.id===state.host?'Начните заново или вернитесь в лобби.':'Ожидаем решения хоста.';
  }
  const series=['campaign','endless'].includes(state.mode);
  $('money').hidden=!series;
  $('money').textContent=me.wallet+' ₽ · Проекты '+state.run.projects.length;
  $('money').title=state.run.projects.map(i=>config.projects[i].name).join('\n');
  $('time').textContent=series?'Волна '+state.wave+(state.mode==='campaign'?'/36':''):state.mode==='sandbox'?(me.id===state.host?'F2':'∞'):(state.mode==='drill'?state.wave+'/3 · ':'')+
    Math.ceil((config.limit-state.tick+state.wave_start)/config.hz)+' с';
  const bosses=BattleHUD.bossesOf(state).filter(e=>e.hp>0);
  $('boss').textContent=bosses.length?(bosses.length>1?'Преподаватели':'Преподаватель'):'Врагов '+(series?state.run.remaining:state.enemies.length);
  if(series&&!bosses.length&&state.phase==='practice'&&state.reinforcements>0)
    $('boss').textContent+=' · вход '+state.reinforcements;
  const lane=state.run.solo_lane;
  if(lane&&state.phase==='practice'&&!bosses.length){
    const side=lane.point?['из северной аудитории','из центральной аудитории','из южной аудитории'][lane.side]:lane.side===1?'справа (Б)':'слева (А)';
    const eta=Math.max(0,Math.ceil((lane.opens_at-state.tick)/config.hz));
    $('boss').textContent=eta?'Атака '+side+' через '+eta+' с':'Атака '+side+' · Врагов '+state.run.remaining;
  }
  $('minimap').title='ЛКМ по карте — метка отряда\n'+state.objectives.map(o=>objectiveName(state,o)+' '+Math.ceil(o.hp)+' / '+o.max_hp).join('\n');
  BattleHUD.paint(state,config,me);
  const secs=until=>Math.ceil(Math.max(0,until-state.tick)/config.hz);
  const ability=(key,until)=>key+' '+(secs(until)||'✓');
  if(!$('sandbox').hidden)syncGrants();
  const k=me.kit;
  const magazine=me.reload?'Перезарядка '+(me.reload/config.hz).toFixed(1)+' с':me.ammo+' · R';
  const unitCount=state.field.units.filter(u=>u.owner===me.id && !u.until).length;
  const stock=k.stock+(k.next_charge?' · +1 через '+secs(k.next_charge)+' с':'');
  const specialClip=me.gauges?.experiment||[0,30];
  const resource=['Патроны '+magazine,'Ракеты '+me.missiles,ability('Расширение',me.primary_until),
    profiles[k.profile]+' · '+orders[k.order]+' · '+unitCount+'/'+(k.slots||5)+' · Заряды '+stock,'Энергия '+Math.round(k.power*100)+'%',
    k.progress?'Улучшение '+Math.floor(100*k.progress/(3*config.hz))+'%':(k.moving?'Перенос':structures[k.profile])+' · '+unitCount+'/'+(k.slots||8)+' · Заряды '+stock,
    'Волны '+stock,'ЛКМ '+magazine+' · ПКМ '+specialClip.join('/')+' · '+(me.gauges?.experiment_held?'Мутаген':'Обычные')];
  const statusKey=(label,end,active,stock,pair)=>stock
    ? label+' '+stock.join('/')+(secs(active)>0?' ● '+secs(active):stock[0]?'':' · '+secs(pair[1])+' с')
    : secs(active)>0?label+' ● '+secs(active):ability(label,end);
  $('hint').textContent=me.hp<=0?'Наблюдение':resource[me.class]+'   /   '+
    statusKey('ПКМ',me.secondary_until,k.active,me.gauges?.alt_stock,me.gauges?.alt)+'   /   '+
    statusKey('Shift',me.shift_until,me.boost_until,me.gauges?.shift_stock,me.gauges?.shift)+'   /   Tab';
  if(me.class===5&&k.offline>state.tick)$('hint').textContent+=' · Сеть отключена на '+secs(k.offline)+' с';
  if(me.class===5&&k.confirm>state.tick)$('hint').textContent='Сервер отключит здания на 30 с. Ещё раз X для демонтажа';

  if(me.levels?.['patcher.wave.103'])$('hint').textContent+=' · ЛКМ: огонь по союзникам!';
  if(me.stats.tonic.until>state.tick)$('hint').textContent+=' · Препараты '+secs(me.stats.tonic.until)+' с';
  if(me.stats.slow_until>state.tick)$('hint').textContent+=' · Замедление '+secs(me.stats.slow_until)+' с';
  const suppressed=me.hp>0 && me.stats.suppressed_until>state.tick
    ? 'ПКМ и Shift заблокированы '+secs(me.stats.suppressed_until)+' с' : '';
  if(suppressed)$('hint').textContent+=' · '+suppressed;
  const rooted=me.hp>0 && me.stats.rooted_until>state.tick
    ? 'Блокировка движения '+secs(me.stats.rooted_until)+' с' : '';
  if(rooted)$('hint').textContent+=' · '+rooted;
  const marked=me.hp>0 && me.stats.marked_until>state.tick
    ? 'Отмечен '+secs(me.stats.marked_until)+' с' : '';
  const vulnerable=me.hp>0 && me.stats.vulnerable_until>state.tick
    ? 'Повышенный входящий урон '+secs(me.stats.vulnerable_until)+' с' : '';
  if(marked)$('hint').textContent+=' · '+marked;
  if(vulnerable)$('hint').textContent+=' · '+vulnerable;
  Gauges.setNotice($('hint').textContent);
  if(me.gauges && me.hp>0 && activePhase(state)){
    const alerts=[];
    if(me.kit.confirm>state.tick)alerts.push('Сервер отключит здания на 30 с. Ещё раз X для демонтажа');
    if(me.stats.tonic.until>state.tick)alerts.push('Препараты '+secs(me.stats.tonic.until)+' с');
    if(me.stats.slow_until>state.tick)alerts.push('Замедление '+secs(me.stats.slow_until)+' с');
    if(suppressed)alerts.push(suppressed);
    if(rooted)alerts.push(rooted);
    if(marked)alerts.push(marked);
    if(vulnerable)alerts.push(vulnerable);
    $('hint').textContent=alerts.join(' · ');
  }
  drawSheet();
  const team=state.players.filter(p=>p.id!==me.id);
  const point=me.kit.preview;
  const target=point && state.field.units.filter(u=>u.owner===me.id && !u.until && Math.hypot(u.x-point[0],u.y-point[1])<=48)
    .sort((a,b)=>Math.hypot(a.x-point[0],a.y-point[1])-Math.hypot(b.x-point[0],b.y-point[1]))[0];
  const selection=target?(target.turret?structures[target.profile]+' · ур. '+target.level:profiles[target.profile])+
    ' · '+Math.ceil(target.hp)+' / '+target.max_hp+' HP'+(target.turret && Math.hypot(me.x-target.x,me.y-target.y)<=100?
      target.hp<target.max_hp?' · E ремонт':target.level<4?' · E улучшить':'':'')+' · X убрать':'';
  const ally=team.filter(p=>p.downed_until && Math.hypot(me.x-p.x,me.y-p.y)<=config.reach)
    .sort((a,b)=>Math.hypot(a.x-me.x,a.y-me.y)-Math.hypot(b.x-me.x,b.y-me.y))[0];
  const agent=me.agent_rescue;
  const reserve=agent?.manual_at!=null
    ? (agent.manual_at<=state.tick?'X — резервная жизнь (1 агент)':'Резервная жизнь через '+secs(agent.manual_at)+' с'):'';
  const medical=agent?.medical_ticks!=null
    ? 'Агент-спасатель '+Math.floor(100*Scene.agentRescueFraction(me))+'%':'';
  $('rescue').textContent=['lost','won'].includes(state.phase)?'':me.dead?'Возвращение после волны':
    me.downed_until?['До гибели '+secs(me.downed_until)+' с',reserve,medical].filter(Boolean).join(' · '):
    ally?['Удерживайте E · '+Math.floor(Scene.rescueFraction(ally)*100)+'%',
      ally.agent_rescue?.medical_ticks!=null?'Агент '+Math.floor(Scene.agentRescueFraction(ally)*100)+'%':''].filter(Boolean).join(' · '):selection;
}
function objectiveName(s,o){
  return s.map_id==='twin'&&o.critical?'Разработчик '+(o.id===1?'А':'Б'):names[o.kind];
}
function lossReason(s){
  const fallen=s.objectives.filter(o=>o.critical&&o.hp<=0);
  if(fallen.length>1)return 'Оба разработчика погибли';
  if(fallen.length)return objectiveName(s,fallen[0])+' погиб';
  return s.players.every(p=>p.hp<=0)?'Вся команда выбыла':'Попробуйте ещё';
}
$('difficulty').onchange=()=>command('difficulty',{value:Number($('difficulty').value)});
$('mapChoice').onchange=$('modeChoice').onchange=()=>command('configure',{map:$('mapChoice').value,mode:$('modeChoice').value});
$('pause').onclick=()=>command('pause',{value:!state.paused});
for(const button of document.querySelectorAll('#sandbox [data-action]'))button.onclick=()=>command('sandbox',{action:button.dataset.action});
let menuKey='';
function syncGrants(){
  const target=$('recipient'),talent=$('talent');
  const roster=state.players.map(p=>[p.id,p.class]);
  const key=JSON.stringify(roster);
  if(target.dataset.roster!==key){
    target.dataset.roster=key;
    target.replaceChildren(...roster.map(([id,c])=>new Option((id===me.id?'Вы':'№'+id)+' · '+Scene.names[c],id)));
    target.value=me.id;
    menuKey='';
  }
  const recipient=state.players.find(p=>p.id===Number(target.value));
  if(!recipient)return;
  const cards=config.playable.filter(t=>t.scope==='common'||t.scope===config.classes[recipient.class]);
  const revision=target.value+JSON.stringify(recipient.levels);
  if(menuKey!==revision){
    const previous=talent.value;
    talent.replaceChildren();
    for(const [kind,label] of Object.entries({wave:'Волна',boss:'Преподаватель',shop:'Магазин'})){
      for(const common of [false,true]){
        const group=document.createElement('optgroup');
        group.label=label+' · '+(common?'Общие':Scene.names[recipient.class]);
        for(const t of cards.filter(t=>t.source===kind && (t.scope==='common')===common)){
          group.append(new Option(t.name+' · '+(recipient.levels[t.id]||0)+'/'+(t.max??'∞'),t.id));
        }
        if(group.children.length)talent.append(group);
      }
    }
    if(cards.some(c=>c.id===previous))talent.value=previous;
    menuKey=revision;
  }
  const current=cards.find(t=>t.id===talent.value);
  const full=!current || (current.max!=null && recipient.levels[current.id]>=current.max);
  $('talentInfo').textContent=current?talentEffect(current)+(current.requires?' · Требуется «'+current.requires+'»':''):'Нет доступных талантов';
  $('give').disabled=full;
  $('give').textContent=full?'Максимальный уровень':'Добавить уровень';
}
$('recipient').onchange=$('talent').onchange=syncGrants;
$('give').onclick=()=>command('grant',{player:Number($('recipient').value),talent:$('talent').value});
$('ready').onclick=()=>command('ready',{value:!me.ready});
$('start').onclick=()=>command('start');
$('release').onclick=()=>command('release');
$('restart').onclick=()=>{if(confirm('Начать сессию заново для всей команды?'))command('restart',{confirm:true});};
$('back').onclick=()=>{if(confirm('Вернуть всю команду в лобби?'))command('lobby',{confirm:true});};
function clearInput(){keys.clear();fire=false;altFire=false;}
function input(shift=false,secondary=false,action=null){
  if(replay || !activePhase(state) || state.paused || !me?.online || ws?.readyState!==WebSocket.OPEN)return;
  const held=code=>Number(keys.has('Key'+code));
  command('input',{cursor:Math.min(10000,cursorPixels/Scene.scale),action,seq:++seq,dx:held('D')-held('A'),dy:held('S')-held('W'),angle,fire,reload:!!held('R'),interact:!!held('E'),shift,secondary:secondary||(me.class===7&&altFire)});
  lastSent=performance.now();
}
window.addEventListener('keydown',e=>{
  if(Comms.keyboard(e))return;
  if(e.code==='F3'){
    e.preventDefault();
    if(!e.repeat && e.shiftKey && state)exportStats();
    else if(!e.repeat)$('stats').hidden=!$('stats').hidden;
    return;
  }
  if(e.code==='Escape' && $('display').open){$('display').open=false;return;}
  if(e.code==='Escape' && !$('pause').hidden && !e.repeat){$('pause').click();return;}
  if(e.code==='F2' && !replay && state?.mode==='sandbox' && me?.id===state.host && state.phase==='practice'){
    e.preventDefault();
    if(!e.repeat){
      const panel=$('sandbox');
      panel.hidden=!panel.hidden;
      if(!panel.hidden){
        syncGrants();
        panel.querySelector('[data-action=wave]').focus();
      }else if(panel.contains(document.activeElement))document.activeElement.blur();
    }
    return;
  }
  if(e.target.closest?.('input,textarea'))return;
  if(e.code==='Tab' && e.target.closest?.('#sandbox'))return;
  if(e.code==='Tab' && activePhase(state)){e.preventDefault();if(!e.repeat){keys.add('Tab');drawSheet();}return;}
  if(!e.repeat && activePhase(state) && !state.paused){
    const code=Comms.action(e.code);keys.add(code);
    const build=me.class===5;
    input(code.startsWith('Shift'),false,code==='KeyQ'?(build?'profile':'cycle'):code==='KeyX'?'remove':code==='KeyV'?(build?'cycle':'profile'):null);
  }
});
window.addEventListener('keyup',e=>{keys.delete(Comms.action(e.code));if(e.code==='Tab'&&state&&me)drawSheet();input();});
function aim(e){cursorPixels=Math.hypot(e.clientX-innerWidth/2,e.clientY-innerHeight/2);angle=Math.atan2(e.clientY-innerHeight/2,e.clientX-innerWidth/2);}
window.addEventListener('pointermove',aim);
window.addEventListener('contextmenu',e=>{if(e.target===G.render.canvas)e.preventDefault();});
window.addEventListener('mousedown',e=>{
  if(e.target!==G.render.canvas || state?.paused || !$('chat').hidden || $('display').open || document.querySelector('dialog[open]'))return;
  aim(e);if(e.button===1){e.preventDefault();pingAtCursor();return;}
  if(e.button===0)fire=true;if(e.button===2)altFire=true;input(false,e.button===2);
});
window.addEventListener('auxclick',e=>{if(e.button===1&&e.target===G.render.canvas)e.preventDefault();});
window.addEventListener('mouseup',e=>{if(!e.button){fire=false;input();}else if(e.button===2){altFire=false;input();}});
window.addEventListener('blur',()=>{clearInput();input();});
document.addEventListener('visibilitychange',()=>{if(document.hidden){clearInput();input();}});
setInterval(()=>{
  // Repeated unchanged heartbeat samples must not queue for seconds behind
  // an unresponsive browser/socket. Physical press/release and one-shot
  // abilities still use input() immediately, with their original sequence.
  // Healthy LAN clients never approach this 12-input receipt window.
  if(config?.snapshot_credit&&me&&seq-me.ack>=12)return;
  if(performance.now()-lastSent>25)input();
},16);
let lastFrame=0;
const samples=[],historySeconds=[],benchLog=[];
const benchmark=query.has('bench');
const cost={gap:[],decode:[],restore:[],apply:[],hud:[],render:[],gauges:[],frame:[]};
let lastActive=0;
function distribution(values){
  if(!values.length)return null;
  const sorted=values.splice(0).sort((a,b)=>a-b);
  const at=q=>+sorted[Math.ceil(q*sorted.length)-1].toFixed(3);
  return {count:sorted.length,p50:at(.5),p95:at(.95),p99:at(.99),max:at(1),over50:sorted.filter(n=>n>50).length};
}
let measuredAt=performance.now(),measuredSession=null,resumes=0;
function exportStats(){
  const report={build:config.build,me:me?.id,host:state.host,
    browser:navigator.userAgent,threads:navigator.hardwareConcurrency,devicePixelRatio,
    seed:state.mode==='sandbox'?null:211,exportedAt:new Date().toISOString(),
    session:state.session,mode:state.mode,map:state.map_id,hz:config.hz,
    viewport:[innerWidth,innerHeight],renderer:G.render.mode,scale:G.render.renderScale,fpsLimit:Number($('fpsLimit').value),resumes,historySeconds,...(benchmark?{benchLog}:{})};
  const link=document.createElement('a');
  link.download='session-'+state.session+'-'+state.tick+'.json';
  link.href=URL.createObjectURL(new Blob([JSON.stringify(report,null,2)],{type:'application/json'}));
  link.click();
  setTimeout(()=>URL.revokeObjectURL(link.href),2000);
}
function draw(t){
  flushHud();
  // The chosen FPS limit applies to both canvases. Gauges still interpolate
  // from real arrivals and game time, rather than advancing by paint count.
  if(gaugePacer.due(t,Scene.frameInterval)){
    const before=performance.now();
    Gauges.paint(t,state,me,config?.hz,ws?.readyState===WebSocket.OPEN&&!replay);
    if(activePhase(state))cost.gauges.push(performance.now()-before);
    lastGaugeFrame=t;
  }
  if(state && state.phase!=='lobby' && arenaPacer.due(t,Scene.frameInterval)){
    const paintAt=performance.now();
    Scene.paint(config,state,me);
    cost.render.push(performance.now()-paintAt);
    if(lastFrame){
      samples.push(t-lastFrame);cost.frame.push(t-lastFrame);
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
  paintLag(now);
  if(config && state && seconds>0.25 && state.phase!=='lobby'){
    const tail=[...samples].sort((a,b)=>b-a).slice(0,Math.ceil(samples.length/100));
    const rate=Math.round(frames/seconds),low=tail.length?Math.round(tail.length*1000/tail.reduce((a,b)=>a+b,0)):0;
    const traffic=Math.round(bytes/seconds);
    const timing=state.diagnostics;
    const queue=ws?.bufferedAmount||0;
    const heap=performance.memory?.usedJSHeapSize??null;
    const objects=state.field.units.length+state.field.drones.length+state.field.fronts.length+state.field.echoes.length;
    const frameTimesUs=benchmark&&config.local_bench?cost.frame.slice(0,120).map(n=>Math.max(0,Math.round(n*1000))):[];
    // Keep complete windows for the local pooled percentile. distribution drains the arrays.
    const receiveGapsMs=benchmark&&cost.gap.length<=128?cost.gap.map(n=>+n.toFixed(3)):undefined;
    const ms=Object.fromEntries(Object.entries(cost).map(([k,v])=>[k,distribution(v)]));
    const onlinePlayers=state.players.filter(p=>p.online).length;
    const socketOpen=!replay&&ws?.readyState===WebSocket.OPEN&&!!me?.online;
    historySeconds.push({seconds,resumes,ms,at:Date.now(),session:state.session,mode:state.mode,map:state.map_id,
      wave:state.wave,phase:state.phase,host:me?.id===state.host,visible:!document.hidden,
      activeGapMs:lastActive&&state.phase==='practice'&&!state.paused?Math.round(now-lastActive):null,stateAgeMs:lastAppliedAt&&activePhase(state)&&!state.paused?Math.round(now-lastAppliedAt):null,server:timing??null,decodedBytesPerSecond:Math.round(decoded/seconds),packed,received,queue,heap,objects,quality:$('quality').value,tick:state.tick,paused:state.paused,fps:rate,low1:low,
      bytesPerSecond:traffic,enemies:state.enemies.length,bullets:state.bullets.length,players:state.players.length,
      onlinePlayers,onlineMin:Math.min(measuredOnlineMin??onlinePlayers,onlinePlayers),socketOpen,socketContinuous:measuredSocketContinuous&&socketOpen});
    if(benchmark){
      benchLog.push({...historySeconds.at(-1),receiveGapsMs});
      if(benchLog.length>9000)benchLog.shift();
      // Opt-in local host backup: bounded numeric sample, not chat or identity.
      // Shift+F3 remains the full independent export on each client.
      if(config.local_bench&&socketOpen&&queue<8192){
        send({bench:{session:state.session,tick:state.tick,seconds,fps:Math.max(0,rate),low1:Math.max(0,low),
          bytes_per_second:traffic,frame_count:ms.frame?.count||0,frame_over50:ms.frame?.over50||0,frame_times_us:frameTimesUs,
          frame_p95:ms.frame?.p95??null,frame_p99:ms.frame?.p99??null,frame_max:ms.frame?.max??null,
          render_p95:ms.render?.p95??null,decode_p95:ms.decode?.p95??null,restore_p95:ms.restore?.p95??null,
          heap,queue,visible:!document.hidden,online:onlinePlayers,online_min:Math.min(measuredOnlineMin??onlinePlayers,onlinePlayers),phase:state.phase,paused:state.paused,continuous:measuredSocketContinuous&&socketOpen,
          width:innerWidth,height:innerHeight,fps_limit:Number($('fpsLimit').value)||0,quality:$('quality').value,renderer:G.render.mode}});
      }
    }
    if(historySeconds.length>120)historySeconds.shift();
    $('stats').textContent=G.render.mode+' · '+rate+' FPS · 1% low '+low+'\n'+config.hz+' Гц · тик '+state.tick+
      '\n'+traffic+' Б/с · сеанс '+state.session+'\nВраги '+state.enemies.length+' · снаряды '+state.bullets.length+
      '\nСущности '+objects+' · LZ4 '+packed+'/'+received+
      (timing?'\nШаг p95 / p99 '+(timing.tick_p95_us/1000).toFixed(2)+' / '+(timing.tick_p99_us/1000).toFixed(2)+' мс'+
      '\nЗа бюджетом '+timing.over_budget+'/'+config.hz+' · снимков '+timing.snapshots+
      '\nОчередь команд '+timing.queue_peak+' · отправка '+queue+' Б':'')+
      (heap?'\nПамять JS '+Math.round(heap/1048576)+' МБ':'')+
      '\nShift + F3 · сохранить JSON';
  }
  measuredAt=now;
  measuredOnlineMin=state?.players.filter(p=>p.online).length??null;
  measuredSocketContinuous=!replay&&ws?.readyState===WebSocket.OPEN&&!!me?.online;
  for(const values of Object.values(cost))values.length=0;
  decoded=received=packed=0;bytes=0;frames=0;
},1000);
async function showReplay(){
  const [welcome,...snapshots]=await (await fetch('replay.json')).json();
  await setup(welcome);
  $('replay').hidden=false;
  const frame=$('frame');
  if(snapshots.length!==frame.options.length || snapshots.some(s=>s.replay_label)){
    frame.replaceChildren(...snapshots.map((s,i)=>new Option(s.replay_label||'Кадр '+(i+1),String(i))));
  }
  $('frame').onchange=()=>update(snapshots[$('frame').selectedIndex]);
  $('frame').onchange();
  $('card').textContent=config.card.name;
  $('change').textContent=config.card.effect+' · '+config.card.before+' → '+config.card.after;
  $('change').title=config.card.id+' · '+config.card.rarity;
}
if(replay)showReplay();else connect();
