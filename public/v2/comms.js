'use strict';
const Comms=(()=>{
  const by=id=>document.getElementById(id);
  const fields={KeyW:'Вверх',KeyA:'Влево',KeyS:'Вниз',KeyD:'Вправо',KeyE:'Спасение',KeyR:'Перезарядка',KeyQ:'Класс',KeyV:'Профиль / перенос',KeyX:'Демонтаж',KeyH:'Помощь',KeyC:'Награда'};
  const chat=by('chat'),messages=by('messages'),sound=by('sound');
  const layout=Object.fromEntries(Object.keys(fields).map(k=>[k,k]));
  let audio,timer,last=0,waiting=null,lastEvent=0;
  try{
    const saved=JSON.parse(localStorage.getItem('v2.bindings'));
    if(saved&&Object.keys(layout).every(k=>/^Key[A-Z]$/.test(saved[k]))&&new Set(Object.values(saved)).size===Object.keys(layout).length)
      Object.assign(layout,saved);
  }catch{}
  const action=code=>Object.keys(layout).find(k=>layout[k]===code)||(code in layout?'Unassigned':code);
  function refresh(){
    const el=by('bindings');el.replaceChildren();
    for(const [key,name] of Object.entries(fields)){
      const button=document.createElement('button');
      button.dataset.action=key;
      button.setAttribute('aria-label',name+' · '+layout[key].slice(3));
      button.textContent=waiting===key?'Буква…':layout[key].slice(3);
      button.onclick=()=>{waiting=key;clearInput();input();refresh();};
      el.append(name,button);
    }
  }
  refresh();
  by('display').addEventListener('toggle',()=>{if(by('display').open){clearInput();input();}else{waiting=null;refresh();}});
  function ping(f){
    if(!audio||!Number(sound.value)||audio.state!=='running')return;
    const t=audio.currentTime,osc=audio.createOscillator(),gain=audio.createGain();
    osc.frequency.value=f;
    gain.gain.setValueAtTime(Number(sound.value)*.001,t);
    gain.gain.exponentialRampToValueAtTime(.0001,t+.16);
    osc.connect(gain);gain.connect(audio.destination);
    osc.start(t);osc.stop(t+.17);
  }
  function unlock(){if(Number(sound.value)&&window.AudioContext){audio??=new AudioContext();if(audio.state==='suspended')audio.resume();}}
  sound.value=localStorage.getItem('v2.sound')||'0';
  sound.onchange=()=>{localStorage.setItem('v2.sound',sound.value);unlock();ping(690);};
  window.addEventListener('pointerdown',unlock);
  // A mouse click should not trap the next chat shortcut on a button.
  // Keep keyboard focus and the browser's native activation for keyboard users.
  window.addEventListener('click',e=>{
    if(!e.detail||!activePhase(state))return;
    const control=e.target.closest('button,summary');
    if(control&&control===document.activeElement)control.blur();
  });
  function close(){chat.hidden=true;chat.blur();chat.value='';messages.hidden=true;}
  function keyboard(e){
    if(e.isComposing)return true;
    if(waiting){
      e.preventDefault();
      if(e.code==='Escape'){waiting=null;refresh();return true;}
      if(!/^Key[A-Z]$/.test(e.code))return true;
      const used=Object.keys(layout).find(k=>layout[k]===e.code);
      if(used)layout[used]=layout[waiting];
      layout[waiting]=e.code;
      localStorage.setItem('v2.bindings',JSON.stringify(layout));
      waiting=null;refresh();return true;
    }
    if(!chat.hidden){
      if(e.code==='Enter'||e.code==='Escape'){
        if(e.code==='Enter'&&chat.value.trim())command('talk',{body:chat.value.trim()});
        close();e.preventDefault();
      }
      return true;
    }
    if(e.code==='F2'&&e.target.closest?.('#sandbox'))return false;
    if(e.target.matches('input,textarea')&&e.code!=='Escape')return true;
    if(['Enter','NumpadEnter','Space'].includes(e.code)&&e.target.matches('button,summary,select,a[href]'))return true;
    if(by('display').open&&e.code!=='Escape')return true;
    if(e.code==='Enter'&&!e.repeat&&!replay&&state&&state.phase!=='lobby'){
      clearInput();input();chat.hidden=false;messages.hidden=!messages.textContent;chat.focus();e.preventDefault();return true;
    }
    if(e.code==='Escape'&&!e.repeat&&!by('display').open&&closeProgression()){e.preventDefault();return true;}
    if(e.code==='Escape'&&!replay&&!document.querySelector('dialog[open]')&&!by('display').open&&by('pause').hidden){
      clearInput();input();by('display').open=true;return true;
    }
    if(action(e.code)==='KeyH'&&!e.repeat&&activePhase(state)){
      if(!state.paused)command('talk',{body:'',help:true});
      return true;
    }
    if(!e.repeat&&!e.target.matches('select')&&selectProgressionKey(e.code)){e.preventDefault();return true;}
    if(action(e.code)==='KeyC'&&!e.repeat&&toggleRewards()){
      e.preventDefault();return true;
    }
    return false;
  }
  function receive(s,reset){
    if(reset){last=lastEvent=0;messages.textContent='';close();}
    const newest=s.messages?.at(-1);
    if(newest&&newest.seq>last){
      last=newest.seq;
      messages.textContent=s.messages.map(m=>{
        const actor=s.players.find(p=>p.id===m.actor);
        return (Scene.names[actor?.class]||'Игрок')+' №'+m.actor+' · '+(m.point?'Помогите!  '+m.point.join(', '):m.body);
      }).join('\n');
      messages.hidden=false;messages.scrollTop=messages.scrollHeight;
      clearTimeout(timer);timer=setTimeout(()=>{if(chat.hidden)messages.hidden=true;},6500);
      ping(newest.point?880:520);
    }
    // Snapshots overlap. Coalesce only their new events, alarms before revives.
    const events=s.events||[];
    let tone=0;
    for(let i=events.length-1;i>=0&&events[i].id>lastEvent;i--){
      const kind=events[i].kind;
      if(kind==='down'||kind==='telegraph'){tone=260;break;}
      if(kind==='revived')tone=760;
    }
    if(events.length)lastEvent=Math.max(lastEvent,events[events.length-1].id);
    if(tone)ping(tone);
  }
  const hints=s=>s.replace(/\b[WASDERQVXHC]\b/g,x=>layout['Key'+x]?.slice(3)||x);
  return {receive,action,keyboard,hints};
})();
