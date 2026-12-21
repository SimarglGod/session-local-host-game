'use strict';
// The frozen catalog is intentionally short. Expose the specific v2.1
// balance-rule exception anywhere this card is shown without rewriting it.
const talentEffect = card => card.id==='compiler.wave.051'
  ? card.effect+'. При бесконечной компиляции добавляет одну базовую единицу энергии.'
  : card.effect;

// A replay-only inspector. Never issues a gameplay command.
(() => {
  const panel=document.querySelector('#offers'), tabs=document.querySelector('#sources');
  const options=document.querySelector('#options'), detail=document.querySelector('#detail');
  const labels={wave:'Волна',boss:'Преподаватель',shop:'Магазин',project:'Проект'};
  const rarity={C:'Обычное',U:'Необычное',R:'Редкое',E:'Эпическое',L:'Легендарное'};
  const unit={hp:' HP',flat:'',percent:'%',level:' ур.'};
  function show({source,options:items,price,balance,remaining_seconds}){
    for(const tab of tabs.children)tab.setAttribute('aria-pressed',String(tab.dataset.key===source));
    document.querySelector('#offerTitle').textContent={
      wave:'Награда за волну',boss:'Легендарная награда',shop:'Покупка за '+price+'  ·  Баланс '+balance,
      project:'Голосование команды  ·  '+remaining_seconds+' с'}[source];
    detail.textContent='Выберите карточку для просмотра подробностей';
    options.replaceChildren(...items.map((item,i)=>{
      const button=document.createElement('button');
      button.dataset.rarity=item.rarity||'project';
      button.innerHTML='<small></small><strong></strong><span></span><b></b>';
      button.firstChild.textContent=(i+1)+'   /   '+(rarity[item.rarity]||'Технология');
      button.querySelector('strong').textContent=item.name;
      button.querySelector('span').textContent=talentEffect(item);
      button.lastChild.textContent=source==='project'?'Голосов • '+item.votes:
        item.before+' → '+item.after+unit[item.unit];
      button.title=talentEffect(item);
      button.onclick=()=>{
        for(const other of options.children)other.setAttribute('aria-pressed',String(button===other));
        detail.textContent=item.id+'   /   '+item.name+' — '+talentEffect(item);
      };
      return button;
    }));
  }
  document.querySelector('#preview').onclick=async()=>{
    const fixtures=await (await fetch('offers.json')).json();
    tabs.replaceChildren(...Object.entries(labels).map(([key,title])=>{
      const tab=document.createElement('button');
      tab.dataset.key=key;
      tab.textContent=title;
      tab.onclick=()=>show(fixtures[key]);
      return tab;
    }));
    show(fixtures.wave);
    panel.showModal();
  };
})();
