'use strict';
const Lab = (() => {
  let last;
  function setup(packet){
    const form=$('scenario'), f=form.elements;
    $('lab').querySelector('summary').textContent='Сценарий · '+(packet.build||'архив');
    f.enemy.replaceChildren(...packet.roster.map(e=>new Option(e.name+' · '+e.key,e.key)));
    f.map.replaceChildren(...Object.entries(packet.maps).map(([id,m])=>new Option(m.title,id)));
    f.enemy.onchange=()=>{
      const i=f.enemy.selectedIndex;
      const list=i===8?Array.from({length:20},(_,k)=>'Экзамен '+(k+1)):i<8?['Опасные зоны','Залп',['Антилев','Many и Much','TRACE MODE','Рекурсия','Короткое замыкание','INSERT','Вражеские сети','Администратор'][i]]:['Первый приём'];
      if(i===4)list.push('Умножение на j');
      f.attack.replaceChildren(new Option('Обычный бой',''),...list.map((s,k)=>new Option(s,k)));
      const oldPhase=f.phase.value;
      const phases=['I','II','III','IV','V','VI','VII','VIII'].slice(0,i===8?8:3);
      f.phase.replaceChildren(...phases.map((name,k)=>new Option(name,k)));
      f.phase.value=phases[Number(oldPhase)]?oldPhase:'0';
      f.count.max=i<9?9:4000;
      const note=$('enemyNote');
      note.textContent=({resistor:'Щит 13 из 26 · +8 в секунду в бою · сопротивление 25%. Мишень не восстанавливает щит.',inductor:'Поворачивает ваши снаряды на 0,2 радиана в радиусе 265.',acsource:'Веер из пяти снарядов движется по синусоиде.',capacitor:'После трёх секунд зарядки остановится и покажет область взрыва. Отойдите до кольцевого залпа.'})[f.enemy.value]||'';
      note.hidden=!note.textContent;
    };
    f.enemy.value='reptiloid';
    f.enemy.onchange();
    const run=data=>command('scenario',{case:data});
    form.onsubmit=e=>{
      e.preventDefault();
      const data=Object.fromEntries(new FormData(form));
      for(const key of ['count','wave','seed','difficulty','attack','phase','hp','armor','shield'])
        data[key]=data[key]===''?null:Number(data[key]);
      if((data.x==='')!==(data.y===''))return status('Укажите обе координаты или оставьте обе пустыми');
      data.point=data.x===''?null:[Number(data.x),Number(data.y)];
      delete data.x; delete data.y;
      data.trace=f.trace.checked;
      data.stationary=f.stationary.checked;
      last=data;
      $('repeatCase').disabled=false;
      run(data);
    };
    $('repeatCase').onclick=()=>run(last);
    $('emptyCase').onclick=()=>run({enemy:'reptiloid',wave:1,seed:211,count:0,difficulty:0,map:f.map.value});
    $('saveCase').onclick=()=>command('report');
    $('applyLevel').onclick=()=>{if($('level').reportValidity())command('level',{
      player:Number($('recipient').value),talent:$('talent').value,level:Number($('level').value),prepare:$('prepare').checked
    });};
  }
  function save(packet){
    const a=document.createElement('a');
    a.href=URL.createObjectURL(new Blob([JSON.stringify(packet,null,2)],{type:'application/json'}));
    a.download='session-'+packet.session+'-'+packet.tick+'.json';
    a.click(); setTimeout(()=>URL.revokeObjectURL(a.href),1000);
  }
  return {setup,save};
})();
