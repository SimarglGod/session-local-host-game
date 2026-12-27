'use strict';
const Comms=(()=>{
  const by=id=>document.getElementById(id);
  const fields={KeyW:'Вверх',KeyA:'Влево',KeyS:'Вниз',KeyD:'Вправо',KeyE:'Спасение',KeyR:'Перезарядка',KeyQ:'Класс',KeyV:'Профиль / перенос',KeyX:'Демонтаж',KeyH:'Помощь',KeyC:'Награда',KeyG:'Тактическая метка'};
  const chat=by('chat'),messages=by('messages');
  const layout=Object.fromEntries(Object.keys(fields).map(k=>[k,k]));
  let timer,last=0,waiting=null;
  try{
    const saved=JSON.parse(localStorage.getItem('v2.bindings'));
    const original=Object.keys(layout).filter(k=>k!=='KeyG');
    if(saved&&original.every(k=>/^Key[A-Z]$/.test(saved[k]))&&new Set(original.map(k=>saved[k])).size===original.length){
      for(const k of original)layout[k]=saved[k];
      const used=new Set(original.map(k=>layout[k]));
      layout.KeyG=(/^Key[A-Z]$/.test(saved.KeyG)&&!used.has(saved.KeyG))?saved.KeyG:
        ['KeyG','KeyT',...Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ',c=>'Key'+c)].find(k=>!used.has(k));
    }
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
    if(action(e.code)==='KeyG'&&!e.repeat&&activePhase(state)){
      pingAtCursor();e.preventDefault();return true;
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
    if(reset){last=0;messages.textContent='';close();}
    const newest=s.messages?.at(-1);
    if(newest&&newest.seq>last){
      last=newest.seq;
      messages.textContent=s.messages.map(m=>{
        const actor=s.players.find(p=>p.id===m.actor);
        return (Scene.names[actor?.class]||'Игрок')+' №'+m.actor+' · '+(m.point?'Помогите!  '+m.point.join(', '):m.body);
      }).join('\n');
      messages.hidden=false;messages.scrollTop=messages.scrollHeight;
      clearTimeout(timer);timer=setTimeout(()=>{if(chat.hidden)messages.hidden=true;},6500);
    }
    BattleAudio.receive(s,me,config.hz||64,reset,replay);
  }
  const hints=s=>s.replace(/\b[WASDERQVXHCG]\b/g,x=>layout['Key'+x]?.slice(3)||x);
  return {receive,action,keyboard,hints};
})();
