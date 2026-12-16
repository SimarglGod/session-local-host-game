'use strict';
const Scene = (() => {
  const {atlas:A,render:R} = window.G;
  const colors = ['#fa6469','#5c9aff','#c490fe','#f8db62','#ff934b','#ff88be','#52dbc7','#66df8d'];
  const names = ['Спамер','Автокомплит','Контекст','Оркестратор','Компилятор','Деплойер','Пушер','Патчер'];
  const monsters = ['shizik','reptiloid','ufo','antilev'];
  const quality = document.querySelector('#quality');
  const mini=document.querySelector('#minimap').getContext('2d');
  const modules={power:'aux1',compute:'aux3',service:'aux2',storage:'aux4'};
  let zoom=1;
  window.addEventListener('wheel',e=>{
    if(e.target!==R.canvas || e.ctrlKey)return;
    e.preventDefault();
    zoom=Math.min(1.55,Math.max(0.55,zoom*Math.exp(-0.001*e.deltaY)));
  },{passive:false});
  function overview(map,s,me,w,h){
    const k=Math.min(348/map.w,238/map.h);
    mini.clearRect(0,0,360,250);
    mini.save();
    mini.translate((360-map.w*k)/2,(250-map.h*k)/2);
    mini.fillStyle='#575e68';mini.fillRect(0,0,map.w*k,map.h*k);
    const tile=map.cell*k;
    mini.fillStyle='#24282f';
    for(const [x,y,w,h] of map.rects)mini.fillRect(x*tile,y*tile,w*tile,h*tile);
    function dot(obj,r,color){
      mini.fillStyle=color;mini.beginPath();mini.arc(obj.x*k,obj.y*k,r,0,Math.PI*2);mini.fill();
    }
    for(const e of s.enemies)dot(e,e.art==='shizik'?7:4,'#ff746f');
    for(const o of s.objectives)dot(o,o.critical?10:7,o.hp<=0?'#222':o.critical?'#6cbaff':'#8cddcb');
    for(const p of s.players)dot(p,p.id===me.id?7:5,p.hp<=0?'#ffbf56':p.id===me.id?'#fff':colors[p.class]);
    mini.strokeStyle='#ffffff99';mini.lineWidth=2;
    mini.strokeRect((me.x-w/2)*k,(me.y-h/2)*k,w*k,h*k);
    mini.restore();
  }
  let loaded = false, art, camera, scale;
  function preset(){
    localStorage.setItem('v2.quality',quality.value);
    R.renderScale = {high:1,medium:0.9,low:0.7}[quality.value];
    R.resize();
  }
  async function init(config){
    if (art) return art;
    A.init();
    R.init(document.querySelector('canvas'),new URLSearchParams(location.search).has('canvas'));
    quality.value = localStorage.getItem('v2.quality') || 'high';
    if (!quality.value) quality.value='high';
    preset();
    quality.onchange=preset;
    window.addEventListener('resize',()=>R.resize());
    A.dev();
    config.classes.forEach((key,i)=>A.pl(i,names[i],colors[i]));
    monsters.forEach((key,i)=>A.et(i,key,0,'swarm',!i));
    A.pk(0,'missile','#8bd2ff','');
    art=A.loadArt({cls:config.classes.map(key=>[key]),et:monsters.map((key,i)=>[i,key]),pk:[['missile',0,0,'#8bd2ff']]})
      .then(()=>{loaded=true});
    return art;
  }
  const rect=(x,y,w,h,c,a=1)=>R.rect(x,y,w,h,R.col(c),a);
  const sprite=(key,x,y,size,color,alpha=1,angle=0)=>
    R.spr(A.sprites[key],x,y,size,size,angle,color?R.col(color):R.WHITE,alpha,0);
  function paint(config,s,me){
    if (!loaded || !me) return;
    const low=quality.value==='low',high=quality.value==='high';
    const map=config.map;
    scale=Math.min(innerWidth/1050,innerHeight/860)*0.94*zoom;
    const w=innerWidth/scale,h=innerHeight/scale;
    overview(map,s,me,w,h);
    camera=[me.x-w/2,me.y-h/2];
    const [x0,y0]=camera;
    R.begin(x0,y0,w,h);
    rect(0,0,map.w,map.h,'#292d33');
    const k=map.cell;
    for(let x=Math.floor(x0/k)*k;x<x0+w;x+=k)
      rect(x,0,1,map.h,'#404650',0.45);
    for(let y=Math.floor(y0/k)*k;y<y0+h;y+=k)
      rect(0,y,map.w,1,'#404650',0.45);
    if(!low) for(let x=Math.floor(x0/160)*160;x<x0+w;x+=160)
      for(let y=Math.floor(y0/160)*160;y<y0+h;y+=160){
        rect(x-4,y,9,1,'#626b77');rect(x,y-4,1,9,'#626b77');
      }
    for(const [a,b,c,d] of map.rects){
      const x=a*k,y=b*k,bw=c*k,bh=d*k;
      rect(x,y,bw,bh,'#626b77');rect(x+2,y+2,bw-4,bh-4,'#464c55');
      rect(x+7,y+7,bw-14,bh-14,'#343940');
      if(!low) for(let i=12;i<bw-14;i+=40) rect(x+i,y+10,9,3,'#626b77');
    }
    for(const o of s.objectives){
      if(o.protection.shield>0)sprite('ring',o.x,o.y,o.r*3.25,'#a8e8ff');
      if(!low && o.hp>0) sprite('glow',o.x,o.y,high?280:180,'#469aff',0.36);
      sprite('ring',o.x,o.y,o.r*2.9,o.critical?'#57bfff':'#82e1c4',0.55);
      sprite(o.critical?'dev':modules[o.kind],o.x,o.y,o.r*2.65,null,o.hp>0?1:0.22);
      if(o.hp<o.max_hp){
        rect(o.x-o.r,o.y+o.r+19,2*o.r,4,'#151921');
        rect(o.x-o.r,o.y+o.r+19,2*o.r*o.hp/o.max_hp,4,'#68bafa');
      }
    }
    for(const p of s.players)if(p.aura>0 && p.hp>0){
      sprite('disc',p.x,p.y,p.aura*128/62,colors[p.class],0.085);
      sprite('ring',p.x,p.y,p.aura*128/61,colors[p.class],0.22);
    }
    for(const area of s.sweeps){
      const {x,y,length,half_width,angle}=area;
      const mx=x+length/2*Math.cos(angle),my=y+length/2*Math.sin(angle);
      R.spr(A.sprites.white,mx,my,length,half_width*2,angle,R.col('#ff5f55'),0.3,0);
      R.spr(A.sprites.white,x+length*Math.cos(angle),y+length*Math.sin(angle),4,half_width*2,angle,R.col('#ffaba3'),1,0);
    }
    for(const e of s.enemies){
      const boss=e.art==='shizik';
      if(boss){
        const preparing=s.threats.some(t=>s.tick<t.active);
        const casting=s.threats.some(t=>s.tick>=t.active && s.tick<t.fade);
        if(preparing||casting)sprite('glow',e.x,e.y,e.r*3.1,casting?'#ff4054':'#ffb34e',0.55);
        const orbit=preparing?1.31+Math.sin(s.tick*0.15)*0.08:1.23;
        sprite('ring',e.x,e.y,e.r*2.35,'#b495fb');
        sprite('ring',e.x,e.y,e.r*2.64,'#b495fb',0.4);
        for(let i=0;i<3;i++){
          const a=s.tick/config.hz+i*Math.PI*2/3;
          sprite('disc',e.x+Math.cos(a)*e.r*orbit,e.y+Math.sin(a)*e.r*orbit,9,'#dac8ff');
        }
      }
      sprite('et'+monsters.indexOf(e.art),e.x,e.y,e.r*2.25);
      rect(e.x-e.r,e.y+e.r+12,e.r*2,4,'#191a1f');
      rect(e.x-e.r,e.y+e.r+12,e.r*2*e.hp/e.max_hp,4,boss?'#cfabff':'#fa787c');
    }
    for(const t of s.threats){
      const warn=s.tick<t.active,live=!warn && s.tick<t.fade;
      const color=warn?'#ffb34e':live?'#ff4054':'#c6ccd6';
      const diameter=t.r*2;
      if(warn||live){
        const dx=t.x-me.x,dy=t.y-me.y;
        const edge=Math.max(Math.abs(dx)/(w/2-30/scale),Math.abs(dy)/(h/2-92/scale));
        if(edge>1)sprite('arrow',me.x+dx/edge,me.y+dy/edge,32/scale,color,1,Math.atan2(dy,dx));
      }
      sprite('disc',t.x,t.y,diameter*128/124,color,warn?0.12:live?0.5:0.05);
      // The outer edge of the source ring is at pixel 61 of 64.
      sprite('ring',t.x,t.y,diameter*64/61,color,warn||live?1:0.22);
      if(warn){
        for(let i=0;i<12;i++){
          const a=i*Math.PI/6;
          R.spr(A.sprites.white,t.x+Math.cos(a)*(t.r-9),t.y+Math.sin(a)*(t.r-9),
            15,3,a,R.col(color),1,0);
        }
        sprite('warn',t.x,t.y-44,32,color);
      }
    }
    for(const p of s.players){
      const fade=p.hp<=0?0.28:p.online?1:0.55;
      if(p.protection.shield>0||p.protection.immune_until>s.tick)sprite('ring',p.x,p.y,62,'#89e0ff',0.85);
      if(p.dash_ticks)sprite('glow',p.x,p.y,89,colors[p.class],0.7);
      if(p.id===me.id) sprite('ring',p.x,p.y,49,'#ffffff',0.95);
      sprite('pl'+p.class,p.x,p.y,40,null,fade);
      if(p.class<2 && A.sprites['wp'+p.class])sprite('wp'+p.class,p.x+Math.cos(p.angle)*17,p.y+Math.sin(p.angle)*17,32,null,fade,p.angle);
      if(p.downed_until){
        sprite('ring',p.x,p.y,60,'#ffbb64');
        rect(p.x-10,p.y-3,20,6,'#ffe9b2');rect(p.x-3,p.y-10,6,20,'#ffe9b2');
        rect(p.x-25,p.y+33,50,5,'#333844');rect(p.x-25,p.y+33,50*p.rescue/config.revive,5,'#7aeac0');
      }
    }
    for(const b of s.bullets){
      if(b.kind==='hostile'){
        sprite('disc',b.x,b.y,b.r*2,'#ff365a');sprite('ring',b.x,b.y,b.r*2.6,'#fff0ee');
      }else if(b.kind==='missile'){
        sprite('pk0',b.x,b.y,b.r*3,null,1,Math.atan2(b.vy,b.vx));
      }else{
        if(high) sprite('glow',b.x,b.y,23,'#ffd57d');
        sprite('disc',b.x,b.y,b.r*2,'#ffecab');
      }
    }
    for(const ev of s.events){
      const progress=(s.tick-ev.tick)/(config.hz*0.45);
      if(progress>=1 || !['enemy_hit','player_hit'].includes(ev.kind))continue;
      const color=ev.kind==='player_hit'?'#ff8b89':'#fff0c8';
      sprite('ring',ev.x,ev.y,34+progress*35,color,0.65*(1-progress));
      if(!low)R.number(String(Math.ceil(ev.amount)),ev.x,ev.y-25-progress*40,18,R.col(color),1-progress);
    }
    R.flush();
  }
  return {init,paint,names,colors,get zoom(){return zoom;}};
})();
