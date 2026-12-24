'use strict';
// A single local animation clock. Arrival at the end of a bar is never a grant.
const Gauges=(()=>{
  const canvas=document.getElementById('gauges'),ctx=canvas.getContext('2d');
  const width=710,height=100;
  let receivedAt=0,stamp='',notice='',previous=0,direction='',lit=0,lastStock=0;
  const paper='#f4f6ff',muted='#a9b5ca',dark='#10141d',track='#303849',amber='#ffca76';
  const unit=x=>Math.min(1,Math.max(0,x));
  function box(x,y,w,h,ink,r=0){
    if(w<=0)return;
    ctx.fillStyle=ink;ctx.beginPath();ctx.roundRect(x,y,w,h,Math.min(w/2,r));ctx.fill();
  }
  function text(s,x,y,size=13,color=paper,align='left',max=440){
    ctx.fillStyle=color;ctx.font='600 '+size+'px "Segoe UI",sans-serif';
    ctx.textAlign=align;ctx.fillText(Comms.hints(String(s)),x,y,max);
  }
  function rail(x,y,w,h,f,color,n=1,r=3){
    box(x,y,w,h,track,r);box(x,y,w*unit(f),h,color,r);
    for(let i=1;i<Math.min(n,48);i++)box(x+w*i/Math.min(n,48),y,1.5,h,dark);
  }
  function arc(x,y,r,f,ink){
    ctx.lineWidth=4;
    for(const [a,c] of [[1,track],[unit(f),ink]]){
      ctx.beginPath();ctx.arc(x,y,r,-Math.PI/2,Math.PI*(2*a-0.5));ctx.strokeStyle=c;ctx.stroke();
    }
  }
  function observe(s,p){
    const id=[s.session,p.id,p.class].join('/');
    const stock=p.class===1?p.missiles:p.class===0||p.class===7?p.ammo:p.kit.stock;
    if(id!==stamp){previous=p.aura;lastStock=stock;lit=0;direction='Поле';stamp=id;}
    if(p.aura!==previous)direction=p.aura>previous?'Расширение':'Сжатие';
    previous=p.aura;receivedAt=performance.now();
    if(stock>lastStock)lit=receivedAt+250;
    lastStock=stock;
  }
  function paint(time,s,p,hz,online){
    const g=p?.gauges;
    canvas.hidden=!g||s.phase!=='practice'||p.hp<=0;
    if(canvas.hidden)return;
    const c=p.class,k=p.kit,ink=Scene.colors[c],bars=g.bars;
    const now=s.tick+(s.paused||!online?0:Math.min(0.12,Math.max(0,time-receivedAt)/1000)*hz);
    const progress=([a,b])=>b>a?Math.min(.997,unit((now-a)/(b-a))):1;
    const secs=t=>(Math.max(.1,(t-now)/hz)).toFixed(1)+' с';
    const ratio=Math.min(2,Math.max(1,devicePixelRatio));
    if(canvas.width!==Math.round(width*ratio)||canvas.height!==Math.round(height*ratio)){
      canvas.width=Math.round(width*ratio);canvas.height=Math.round(height*ratio);
    }
    ctx.setTransform(ratio,0,0,ratio,0,0);ctx.clearRect(0,0,width,height);
    box(0,0,width,height,'#0e121bef',16);
    box(112,6,486,88,'#1b2230',10);
    box(135,5,440,2,time<lit?paper:ink,1);
    function ability(x,title,pair,active,stock,reserves,loaded=false){
      const on=active>s.tick,waiting=pair[1]>s.tick;
      // A reserve may be ready while another charge is recovering.
      const ready=loaded||(stock?stock[0]>0:!waiting);
      const color=on?amber:ready?ink:muted;
      arc(x,39,23,progress(pair),color);
      text(stock?title+' '+stock.join('/'):title,x,44,13,paper,'center');
      // One small bar per physically independent charge, not a shared clock.
      // Ready bars remain filled while later charges continue recovering.
      if(stock&&Array.isArray(reserves)){
        const n=Math.max(stock[1],reserves.length),w=64/n;
        for(let i=0;i<n;i++){
          const charge=reserves[i-stock[0]],v=i<stock[0]?1:charge?progress(charge):0;
          rail(x-32+i*w,63,w-2,4,v,i<stock[0]?ink:amber,1,1);
        }
      }
      if(loaded){
        // Recharge restores a future spray charge; it never disables
        // physical rounds already in the hand.
        text('✓ Заряжена',x,73,12,'#72ddff','center');
        text(on?'Эффект '+secs(active):waiting?'Заряд '+secs(pair[1]):'Готово',x,90,10,muted,'center');
      }else if(ready&&waiting&&!on){
        text('✓ Готово',x,73,13,ink,'center');
        text('+1 '+secs(pair[1]),x,90,11,muted,'center');
      }else text(on?'● '+secs(active):waiting?secs(pair[1]):'✓ Готово',x,83,13,color,'center');
    }
    ability(56,'ПКМ',g.alt,c===2?g.aux:c===6?s.field.pull?.end:k.active,g.alt_stock,g.alt_bars,
      c===7&&g.experiment?.[0]>0);
    ability(654,'Shift',g.shift,p.boost_until,g.shift_stock,g.shift_bars);
    const badge=(title,number)=>{text(title,132,28,14,ink,'left',302);text(number,578,28,15,paper,'right',145);};
    let foot='',cells=0;
    const loading=bars.length?secs(bars[0][1]):'';
    const stock=()=>k.stock+' / '+(k.stock+bars.length);
    if(c===0||c===7){
      if(c===0){
        badge('R   •   Лента патронов',p.ammo+' / '+g.cap);
        const n=Math.max(1,g.slots),ready=Math.max(0,n-bars.length),count=Math.min(4,n);
        const h=32/count;
        for(let i=0;i<count;i++){
          const y=36+i*h,active=ready>0&&i===0;
          const bar=bars[i-(ready>0?1:0)];
          const f=active?p.ammo/g.cap:bar?progress(bar):1;
          rail(132,y,376,h-2,f,active?ink:bar?amber:'#77c6ac',active?g.cap:1);
          text(active?'▶':bar?secs(bar[1]):'✓',578,y+h*.77,Math.min(13,h),active?ink:paper,'right');
        }
        foot='Магазинов '+n+'   •   готово '+ready+'   •   в работе '+bars.length+(loading?'   •   ближайший '+loading:'');
      }else{
        // Two clearly separated magazines. Cyan denotes the experimental
        // physical rounds, green ordinary rounds. Highlight only the mode
        // selected by the real input (both buttons => RMB).
        const [special,specialCap]=g.experiment||[0,30],alt=g.experiment_held===true;
        const cyan='#72ddff',normal=alt?muted:ink,chosen=alt?cyan:ink;
        box(127,10,286,56,alt?'#171f2b':'#24394a',7);
        box(420,10,162,56,alt?'#184254':'#171f2b',7);
        box(alt?420:127,10,alt?162:286,3,chosen,2);
        text('ЛКМ · Обычные',134,26,13,normal,'left',179);
        text(p.ammo+' / '+g.cap,406,26,14,paper,'right',85);
        text('ПКМ · Мутаген',427,26,13,cyan,'left',145);
        text(special+' / '+specialCap,575,40,16,paper,'right',145);
        if(g.slots>1){
          const loaded=p.ammo>0&&bars.length<g.slots;
          for(let i=0;i<2;i++){
            const active=loaded&&i===0,bar=bars[i-(loaded?1:0)],y=32+i*15;
            rail(134,y,218,11,active?p.ammo/g.cap:bar?progress(bar):1,
              active?ink:bar?amber:'#77c6ac',active?g.cap:1);
            text(active?'▶':bar?secs(bar[1]):'✓',406,y+10,11,active?ink:paper,'right',49);
          }
        }else rail(134,35,272,21,bars.length?progress(bars[0]):p.ammo/g.cap,bars.length?amber:ink,bars.length?1:g.cap,5);
        rail(427,45,148,13,special/Math.max(1,specialCap),cyan,specialCap,4);
        const [factor,doubled,extra]=k.formula||[1,1,0];
        const mode=alt?(special?'ПКМ · Эксперимент':'ПКМ · Ожидание обоймы'):'ЛКМ · Обычные';
        const waitText=g.slots>1?(p.ammo===0&&loading):loading;
        text(mode,132,78,13,chosen,'left',278);
        const risk=p.levels?.['patcher.wave.103']?'⚠ ЛКМ ранит своих':'ПКМ безопасен';
        text(risk,578,78,11,p.levels?.['patcher.wave.103']?amber:cyan,'right',180);
        text((waitText?'R · '+waitText:'Q · Доза ×'+(extra===100?doubled:factor))+' · Лечение '+k.hits+'/5',132,92,11,muted,'left',330);
        for(let i=0;i<5;i++)box(479+19*i,85,13,7,i<k.hits?ink:track,3);
      }
    }else if(c===2){
      const over=g.aux>s.tick;
      arc(165,50,31,p.aura/540,ink);arc(165,50,24,progress(g.primary),paper);
      text(Math.round(p.aura),165,55,14,ink,'center');
      text(over?'Перегрузка':g.primary[1]===0?'Поле готово':direction,217,33,16,ink);
      rail(217,44,358,13,progress(g.primary),ink,6);
      const shapes=s.field.shapes||[],orbs=shapes.filter(shape=>shape.orb).length;
      text('Радиус '+Math.round(p.aura)+'   •   '+(g.primary[1]?secs(g.primary[1]):'ЛКМ')+'   •   ● '+orbs+'    ▬ '+(shapes.length-orbs),217,78,12,muted,'left',350);
    }else if(c===4){
      const infinite=g.limit==null,alt=k.active>s.tick;
      const preparing=!alt&&g.channel>0&&g.channel<g.aux;
      const f=preparing?Math.min(.997,(g.channel-1+now-s.tick)/Math.max(1,g.aux-1)):
        infinite?k.power/(1+k.power):k.power/Math.max(1,g.limit);
      badge(alt?'Мощный луч':preparing?'Подготовка':!g.channel?(k.power?'Запас энергии':'Ожидание'):f>=1?'Полная мощность':'Разгон луча',
        preparing?Math.floor(f*100)+'%':Math.round(k.power*100)+'%');
      for(let i=0;i<36;i++)rail(132+i*12.45,57-i*.55,10,8+i*.55,f*36-i,preparing?amber:ink);
      foot=(p.boost_until>s.tick?'Свободный ход':alt?'ПКМ '+secs(k.active):'Канал '+(g.channel/hz).toFixed(1)+' с')+'   •   Предел '+(infinite?'∞':Math.round(g.limit*100)+'%');
    }else{
      const ready=c===1?p.missiles:k.stock;
      cells=Math.min(12,ready+bars.length);
      const n=ready+bars.length,w=446/Math.max(1,cells);
      for(let i=0;i<cells;i++){
        const pair=bars[i],x=132+i*w;
        const f=pair?progress(pair):1;
        if(c===1){
          const h=26;
          box(x,36,w-4,h,track,6);box(x,36+h*(1-f),w-4,h*f,pair?'#365f9a':ink,6);
          text(pair?secs(pair[1]):'◆',x+(w-4)/2,54,13,paper,'center',w-9);
        }else if(c===6){
          for(let j=0;j<7;j++)box(x+j*(w-5)/7,45+5*Math.cos(j),Math.max(2,(w-5)/7-2),14,j<7*f?ink:track,2);
        }else{
          rail(x,38,w-6,23,f,pair?amber:ink,c===5?4:1,c===5?1:10);
          const label=pair?secs(pair[1]):'✓';
          text(label,x+(w-6)/2,54,12,paper,'center',w-8);
          ctx.save();
          ctx.beginPath();ctx.rect(x,38,(w-6)*unit(f),23);ctx.clip();
          text(label,x+(w-6)/2,54,12,dark,'center',w-8);
          ctx.restore();
        }
      }
      if(c===1){
        badge('Ракетные ячейки',ready+' / '+n);
        const directions=1+(p.levels?.['autocomplete.wave.001']||0)+3*(p.levels?.['autocomplete.wave.003']||0)+(p.levels?.['autocomplete.wave.011']||0);
        foot='↗ '+directions+'   •   Дроны '+s.field.drones.length+(p.levels?.['autocomplete.wave.009']?'   •   Буфер '+(g.aux>s.tick?secs(g.aux):'✓'):'')+'   •   '+(loading||'Заряжено');
      }else if(c===6){
        const biggest=s.field.rifts.reduce((a,r)=>!a||r.size>a.size?r:a,null),size=biggest?.size||0,cap=s.field.critical||64;
        const pending=size>=cap && biggest?.danger_at>s.tick;
        badge('Волны   •   Резонанс '+(k.threshold||8),stock());
        foot=(p.boost_until>s.tick?'Инерция':'Разрыв')+'   •   '+(pending?'⚠ Урон через '+secs(biggest.danger_at):size>=cap?'⚠ Критический':size>=36?'⚠ Опасность':'Площадь')+' '+Math.round(100*size/cap)+'%   •   '+(loading||'Готово');
      }else{
        const units=s.field.units.filter(u=>u.owner===p.id),fixed=units.filter(u=>!u.until);
        const count=fixed.length,limit=k.slots||(c===3?5:8);
        badge(c===3?profiles[k.profile]+'   •   '+orders[k.order]:k.moving?'Перенос':structures[k.profile],'Заряды '+stock());
        foot='Места '+count+'/'+limit+(count>=limit?' · Замена':'')+(c===3?'   •   Временные '+(units.length-count):'   •   Сервер '+(fixed.some(u=>u.profile===8)?'✓':'—'));
        if(c===3&&k.order===2){
          const targets=[...new Set(fixed.map(u=>u.escort).filter(Boolean))];
          foot+='   •   Цель '+(targets.length?'№'+targets.join(', '):'—');
        }
        if(c===5&&k.offline>s.tick){foot='⚠ Сеть отключена   '+secs(k.offline);rail(367,75,211,8,(k.offline-now)/(30*hz),'#ff665c');}
        else if(k.progress)foot+='   •   Работа '+Math.floor(100*k.progress/(3*hz))+'%';
        else if(loading)foot+='   •   '+loading;
      }
    }
    if(foot)text(foot,132,84,12,foot.includes('⚠')?amber:muted);
    canvas.setAttribute('aria-label',notice);
  }
  function setNotice(msg){notice=Comms.hints(msg);}
  // Single-frame callers and deterministic gauge fixtures can still supply
  // both a snapshot and its notice together. Live networking separates them.
  return {observe,setNotice,sync:(s,p,msg)=>{observe(s,p);setNotice(msg);},paint};
})();
