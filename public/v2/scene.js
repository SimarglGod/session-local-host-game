'use strict';
const Scene = (() => {
  const {atlas:A,render:R} = window.G;
  const colors = ['#fa6469','#5c9aff','#c490fe','#f8db62','#ff934b','#ff88be','#52dbc7','#66df8d'];
  const names = ['Спамер','Автокомплит','Контекст','Оркестратор','Компилятор','Деплойер','Пушер','Патчер'];
  const monsters = ['shizik','reptiloid','ufo','antilev'];
  const quality = document.querySelector('#quality');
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
    art=A.loadArt({cls:config.classes.map(key=>[key]),et:monsters.map((key,i)=>[i,key]),pk:[]})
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
    scale=Math.min(innerWidth/1050,innerHeight/730)*0.94;
    const w=innerWidth/scale,h=innerHeight/scale;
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
    const [,cx,cy]=map.devs[0];
    if(!low) sprite('glow',cx,cy,high?280:180,'#469aff',0.36);
    sprite('ring',cx,cy,123,'#57bfff',0.55);
    sprite('dev',cx,cy,111);
    for(const e of s.enemies){
      const boss=e.art==='shizik';
      if(boss){
        sprite('ring',e.x,e.y,e.r*2.35,'#b495fb');
        sprite('ring',e.x,e.y,e.r*2.64,'#b495fb',0.4);
        for(let i=0;i<3;i++){
          const a=s.tick/config.hz+i*Math.PI*2/3;
          sprite('disc',e.x+Math.cos(a)*e.r*1.23,e.y+Math.sin(a)*e.r*1.23,9,'#dac8ff');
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
      if(p.id===me.id) sprite('ring',p.x,p.y,49,'#ffffff',0.95);
      sprite('pl'+p.class,p.x,p.y,40,null,fade);
      if(p.class===0 && A.sprites.wp0) sprite('wp0',p.x+Math.cos(p.angle)*17,p.y+Math.sin(p.angle)*17,32,null,fade,p.angle);
    }
    for(const b of s.bullets){
      if(high) sprite('glow',b.x,b.y,23,'#ffd57d');
      sprite('disc',b.x,b.y,6,'#ffecab');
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
  return {init,paint,names,colors};
})();
