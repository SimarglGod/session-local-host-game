'use strict';
const Scene = (() => {
  const {atlas:A,render:R} = window.G;
  const colors = ['#fa6469','#5c9aff','#c490fe','#f8db62','#ff934b','#ff88be','#52dbc7','#66df8d'];
  const names = ['Спамер','Автокомплит','Контекст','Оркестратор','Компилятор','Деплойер','Пушер','Патчер'];
  const monsters = [];
  const randomCues={random_spread:['#ffd17f',1],random_aimed:['#ff8b79',2],
    random_ring:['#cab1ff',3],random_burst:['#ff9cde',4]};
  const regalia=['#7bdfdc','#ffba7d','#93b3ff','#ce9dfa','#f7e15e','#ff8aaf','#51deff','#ff934b','#f4e3ca'];
  const quality = document.querySelector('#quality');
  const sceneScale = document.querySelector('#sceneScale');
  const fpsLimit = document.querySelector('#fpsLimit');
  let frameInterval=15;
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
    for(const e of s.enemies)dot(e,e.boss?7:4,'#ff746f');
    for(const o of s.objectives)dot(o,o.critical?10:7,o.hp<=0?'#222':o.critical?'#6cbaff':'#8cddcb');
    if(s.run.solo_lane&&s.phase==='practice'){
      const point=s.run.solo_lane.point;
      const target=point?{x:point[0],y:point[1]}:s.objectives.filter(o=>o.critical)[s.run.solo_lane.side];
      if(target){
        mini.strokeStyle='#ffb34e';mini.lineWidth=3;
        mini.beginPath();mini.arc(target.x*k,target.y*k,14,0,Math.PI*2);mini.stroke();
      }
    }
    for(const p of s.players)dot(p,p.id===me.id?7:5,p.hp<=0?'#ffbf56':p.id===me.id?'#fff':colors[p.class]);
    mini.strokeStyle='#ffffff99';mini.lineWidth=2;
    mini.strokeRect((me.x-w/2)*k,(me.y-h/2)*k,w*k,h*k);
    mini.restore();
  }
  let loaded = false, art, camera, scale;
  function preset(){
    localStorage.setItem('v2.quality',quality.value);
    localStorage.setItem('v2.sceneScale',sceneScale.value);
    localStorage.setItem('v2.fpsLimit',fpsLimit.value);
    frameInterval=Number(fpsLimit.value)?1000/Number(fpsLimit.value)-0.25:quality.value==='low'?32:15;
    R.renderScale = Number(sceneScale.value)||{high:1,medium:0.9,low:0.7}[quality.value];
    R.resize();
  }
  async function init(config){
    if (art) return art;
    A.init();
    R.init(document.querySelector('canvas'),new URLSearchParams(location.search).has('canvas'));
    quality.value = localStorage.getItem('v2.quality') || 'high';
    if (!quality.value) quality.value='high';
    for(const field of [sceneScale,fpsLimit]){
      field.value=localStorage.getItem('v2.'+field.id)||'0';
      if(!field.value)field.value='0';
    }
    preset();
    quality.onchange=sceneScale.onchange=fpsLimit.onchange=preset;
    const display=document.getElementById('display');
    document.addEventListener('pointerdown',e=>{if(!display.contains(e.target))display.open=false;});
    window.addEventListener('resize',()=>R.resize());
    A.dev(); A.st(8,'#ff88be'); A.barrel(0,'#ff88be');
    ['#ff88be','#fdab76','#d7adff','#71eabc','#81cbff','#ffdb71','#70efff','#bfccdb'].forEach((color,i)=>A.st(i,color));
    A.ag(4,'А','#ffe392');A.ag(8,'Т','#ffd462');A.ag(16,'С','#ffe392');
    A.ag(256,'Д','#ffd462');
    config.classes.forEach((key,i)=>A.pl(i,names[i],colors[i]));
    config.roster.forEach(({key,fam,role,boss},i)=>{monsters.push(key);A.et(i,key,fam,role,boss)});
    A.pk(0,'missile','#8bd2ff','');
    A.pk(1,'syringe','#74f5a8','');
    for(const key of config.children||[]){A.et(monsters.length,key,0,'child',false);monsters.push(key);}
    art=A.loadArt({cls:config.classes.map(key=>[key]),et:monsters.map((key,i)=>[i,key]),pk:[['missile',0,0,'#8bd2ff'],['syringe',0,0,'#74f5a8']]})
      .then(()=>{loaded=true});
    return art;
  }
  const rect=(x,y,w,h,c,a=1)=>R.rect(x,y,w,h,R.col(c),a);
  const sprite=(key,x,y,size,color,alpha=1,angle=0)=>
    R.spr(A.sprites[key],x,y,size,size,angle,color?R.col(color):R.WHITE,alpha,0);
  function rescueFraction(player){
    return Math.max(0,Math.min(1,player.rescue_progress??(player.rescue/config.revive)));
  }
  function segment(x,y,x2,y2,width,color,alpha=1){
    const dx=x2-x,dy=y2-y;
    R.spr(A.sprites.white,(x+x2)/2,(y+y2)/2,Math.hypot(dx,dy),width,Math.atan2(dy,dx),R.col(color),alpha,0);
  }
  function rings(field,me,reach){
    for(const wave of field.rings){
      const count=wave.count||1,dr=wave.returning?37.5:-37.5;
      const maxRadius=wave.r+Math.max(0,dr*(count-1));
      const draw=(x,y,n)=>{
        const d=Math.hypot(x-me.x,y-me.y);
        if(d>reach+maxRadius*1.04)return;
        const alpha=n?1-Math.pow(0.28,n):0.72;
        for(let i=0;i<count;i++){
          const r=wave.r+i*dr;
          if(r>0&&d<=reach+r*1.04&&r*0.83<=d+reach)sprite('ring',x,y,r*2.08,wave.returning?'#ff9bde':'#b0a7ff',alpha);
        }
      };
      draw(...wave.pos,wave.repeats);
      if(wave.others)for(const [x,y,n] of wave.others)draw(x,y,n);
    }
  }
  function fullCoverage(shapes,me,reach){
    // One Context per game. Its evenly spaced radial strips share their
    // centre, width, reach and tint. If every screen pixel falls under at
    // least 24 fills, their combined alpha is indistinguishable from 1
    // at 8 bits per channel. Contacts still use every original strip.
    if(shapes.length>=96){
      let strips=0,last;
      for(const s of shapes)if(!s.orb){strips++;last=s;}
      if(last){
        const [x,y]=last.a;
        const far=Math.hypot(me.x-x,me.y-y)+reach;
        const half=Math.asin(Math.min(1,(last.r-1)/far));
        if(far+1<Math.hypot(last.b[0]-x,last.b[1]-y)&&strips*half/Math.PI>=28){
          return last.cancel?'#72ffd7':'#bd9cff';
        }
      }
    }
  }
  function radialField(shapes,me,reach){
    for(const shape of shapes){
      const color=shape.cancel?'#72ffd7':'#bd9cff';
      if(shape.orb){
        const d=Math.hypot(shape.a[0]-me.x,shape.a[1]-me.y);
        if(d>reach+shape.r*(shape.r<reach?2:1.04))continue;
        if(shape.r<reach)sprite('glow',...shape.a,shape.r*4,color,0.42);
        sprite('disc',...shape.a,shape.r*2,color,0.62);
        sprite('ring',...shape.a,shape.r*2.08,color);
      }else{
        segment(...shape.a,...shape.b,shape.r*2,color,0.28);
        segment(...shape.a,...shape.b,2,color,0.95);
      }
    }
  }
  function drawField(s,me,low,hz){
    const f=s.field;
    for(const zone of f.rifts){
      const pending=zone.danger_at!=null && s.tick<zone.danger_at;
      const edge=zone.size>=(f.critical||64)?'#ff5367':zone.size>=36?'#ffd36a':'#48dccf';
      for(const d of zone.parts)sprite('disc',d.x,d.y,d.r*128/62,'#191a28',1);
      for(const d of zone.parts){
        const n=low?32:64;
        for(let i=0;i<n;i++){
          const a=i*2*Math.PI/n;
          const x=d.x+Math.cos(a)*d.r,y=d.y+Math.sin(a)*d.r;
          if(zone.parts.some(p=>p!==d && Math.hypot(x-p.x,y-p.y)<p.r))continue;
          // Dashed red announces harm; solid red means the grace has elapsed.
          if(!pending || i%4<2)R.spr(A.sprites.white,x,y,Math.PI*2*d.r/n+1,3,a+Math.PI/2,R.col(edge),1,0);
          if(i%(n/4)===0)segment(d.x,d.y,x,y,1.8,edge,0.42);
        }
      }
    }
    if(f.pull){
      const {x,y,r}=f.pull;
      sprite('disc',x,y,r*128/62,'#185d5d',0.17);
      sprite('ring',x,y,r*128/61,'#60fff0',0.37);
      sprite('disc',x,y,35,'#0e2227');
      for(let i=0;i<8;i++){
        const a=i*Math.PI/4+s.tick/60,d=r*(1-(s.tick%48)/48);
        sprite('arrow',x+d*Math.cos(a),y+d*Math.sin(a),20,'#9bfff2',0.8,a+Math.PI);
      }
    }
    for(const field of f.aftershocks)sprite('ring',...field.pos,160,'#71e6ef',0.5);
    const reach=Math.hypot(me.x-camera[0],me.y-camera[1]);
    for(const wave of f.fronts){
      if(wave.start>s.tick)continue;
      const {origin:[x,y],angle:a,d,width:w}=wave;
      if(wave.circle){
        if(Math.abs(Math.hypot(x-me.x,y-me.y)-d)<=reach+d*0.04+12)
          sprite('ring',x,y,d*2.08,'#5bfadd');
        continue;
      }
      // Circular bow: projected half-width and height are the same
      // quantities used for server-side swept body/shot contacts.
      const c=Math.cos(a),sn=Math.sin(a),sag=Math.min(w*0.30,d);
      if(!(sag>0) || Math.hypot(x+c*d-me.x,y+sn*d-me.y)>reach+w+sag+12)continue;
      const r=(w*w+sag*sag)/(2*sag),half=Math.asin(Math.min(1,w/r));
      const n=Math.max(6,Math.min(low?12:24,Math.ceil(Math.sqrt(sag*scale)*2)));
      // Two nested arcs rather than a solid beam: preserve visibility
      // of hostile projectiles underneath the wave. Cull only offscreen
      // drawing; every physical contact remains on the server.
      let px,py;
      for(let j=0;j<=n;j++){
        const t=-half+2*half*j/n;
        const along=d-r+r*Math.cos(t),across=r*Math.sin(t);
        const u=x+c*along-sn*across,v=y+sn*along+c*across;
        if(j){
          segment(px-c*6,py-sn*6,u-c*6,v-sn*6,3,'#5bfadd',0.48);
          segment(px,py,u,v,5,'#5bfadd');
        }
        px=u;py=v;
      }
    }
    for(const [x,y,profile,level] of f.blueprints||[]){
      sprite('ring',x,y,62,'#66cfff',0.85);
      sprite(A.sprites['st'+profile]?'st'+profile:'st0',x,y,48,null,0.46);
      R.number(String(level),x+21,y-20,14,R.col('#8fd6ff'),1);
    }
    for(const unit of f.units){
      const {x,y,turret,angle,until,level,hp,max_hp:max}=unit;
      if(turret){
        const icon='st'+unit.profile;
        sprite(A.sprites[icon]?icon:'st0',x,y,unit.profile===8?62:52,null,unit.disabled?0.35:1);
        if(unit.profile===8)sprite('ring',x,y,65,'#82f8ff',0.95);
        if(unit.disabled)segment(x-16,y-16,x+16,y+16,4,'#ff746f');
        for(let i=0;unit.profile===0&&i<unit.barrels;i++){
          const offset=(i-(unit.barrels-1)/2)*4,axis=unit.barrel_angles?.[i]??angle;
          R.spr(A.sprites.barrel0,x-Math.sin(axis)*offset,y+Math.cos(axis)*offset,52,unit.barrels===1?52:18,axis,R.WHITE,1,0);
        }
        for(let i=0;i<level;i++)rect(x-13+i*7,y+28,5,4,'#ffb4db');
      }else{
        const kind=unit.agent_kind||0,superAgent=kind===1||kind===4,guard=kind===2||kind===3;
        const body=superAgent&&A.sprites.superAgent?'superAgent':A.sprites.agent?'agent':'ag4';
        // Crown silhouette from the original super-agent SVG, and three
        // bright orbit markers remain recognizable even without that asset.
        if(superAgent){
          sprite('glow',x,y,88,'#ffdb64',0.6);
          for(let i=0;i<3;i++){
            const a=s.tick/hz*1.6+i*Math.PI*2/3;
            sprite('disc',x+Math.cos(a)*33,y+Math.sin(a)*33,8,'#ffe182',0.95);
          }
        }
        sprite(body,x,y,superAgent?60:unit.profile===1?50:41,null,1,angle);
        if(unit.profile)sprite(unit.profile===1?'ag8':unit.profile===2?'ag16':'ag256',x,y,36,null,1,angle);
        if(guard){
          const ink=kind===2?'#8fdfff':'#9aecc9';
          sprite('ring',x,y,56,ink,0.92);
          sprite('disc',x,y-30,9,ink);
        }
        if(until)sprite('ring',x,y,49,'#ffd264',0.7);
      }
      rect(x-18,y+21,36,3,'#151921');
      rect(x-18,y+21,36*hp/max,3,turret?'#ffabdf':'#ffdd71');
    }
    const blanket=fullCoverage(f.shapes,me,reach);
    if(blanket){
      // A fully opaque friendly field obscures the map and every ring
      // beneath it. Use a translucent layer and mark both pulse directions.
      rect(camera[0],camera[1],2*(me.x-camera[0]),2*(me.y-camera[1]),blanket,0.17);
      const owner=s.players.find(p=>p.aura>0&&p.hp>0);
      if(owner){
        for(const returning of [false,true]){
          const pulse=f.rings.find(p=>p.returning===returning);
          if(!pulse)continue;
          const phase=(s.tick-pulse.start)%64/64;
          sprite('ring',owner.x,owner.y,90+200*(returning?1-phase:phase),returning?'#ff9bde':'#b0a7ff',0.72);
        }
      }
    }else rings(f,me,reach);
    for(const echo of f.echoes)if(Math.hypot(me.x-echo.pos[0],me.y-echo.pos[1])+reach>=echo.r*0.83)sprite('ring',...echo.pos,echo.r*2.08,'#a18df4',0.32);
    for(const c of f.clouds||[])sprite('ring',...c.pos,c.radius*2,'#65ffc4',0.32);
    for(const patch of f.dough||[]){
      sprite('disc',...patch.pos,patch.r*2,'#c38d51',0.22);
      sprite('ring',...patch.pos,patch.r*128/61,'#edc28b',0.53);
    }

    for(const zone of f.electric)sprite('ring',...zone.pos,140,'#80dfff',0.4);
    for(const fire of f.flames){
      sprite('disc',fire.x,fire.y,fire.r*2,'#ff7b32',0.16);
      sprite('ring',fire.x,fire.y,fire.r*2,'#ffae46',0.52);
    }
    if(!blanket)radialField(f.shapes,me,reach);
    for(const a of f.strikes||[])sprite('ring',...a.pos,a.radius*2,'#ffabe4',0.85);
    // Coincident friendly lightning must not hide terrain and telegraphs.
    // Normalize the alpha of dense fans, keeping every visible segment.
    const arcs=f.lines.length>128?f.lines.reduce((n,l)=>n+(l.kind==='arc'),0):0;
    for(const l of f.lines){
      if(l.kind==='homework_pulse'){
        const [x,y]=l.start,fade=Math.max(0,Math.min(1,2*(l.until-s.tick)/hz));
        if(fade>0&&Math.hypot(me.x-x,me.y-y)<=reach+l.width){
          const radius=l.width*(0.72+0.28*(1-fade));
          sprite('ring',x,y,radius*128/61,'#bf9df9',0.66*fade);
        }
        continue;
      }
      if(l.kind==='homework_link'){
        const fade=Math.max(0,Math.min(1,4*(l.until-s.tick)/hz));
        if(fade>0)segment(...l.start,...l.end,l.width,'#ecd7ff',0.74*fade);
        continue;
      }
      if(l.kind==='ramus_warning'||l.kind==='ramus_link'){
        const active=l.kind==='ramus_link',ink=active?'#ff785f':'#ecca87';
        segment(...l.start,...l.end,2*l.width,ink,active?0.31:0.18);
        segment(...l.start,...l.end,active?4:2,ink,active?0.92:0.68);
        if(!active)sprite('ring',(l.start[0]+l.end[0])/2,(l.start[1]+l.end[1])/2,200,ink,0.44);
        continue;
      }
      if(l.kind==='foreign_key_warning'||l.kind==='foreign_key_link'){
        const active=l.kind==='foreign_key_link',ink=active?'#ff785f':'#ecca87';
        segment(...l.start,...l.end,2*l.width,ink,active?0.34:0.18);
        segment(...l.start,...l.end,active?5:3,ink,active?0.92:0.6);
        continue;
      }
      if(l.kind==='electric_link_warning'||l.kind==='electric_link'){
        const active=l.kind==='electric_link',ink=active?'#ff8bdf':'#c3a6ff';
        segment(...l.start,...l.end,2*l.width,ink,active?0.31:0.18);
        segment(...l.start,...l.end,active?3:2,ink,active?0.92:0.65);
        continue;
      }
      if(l.kind==='graph_warning'||l.kind==='graph_link'){
        const active=l.kind==='graph_link',ink=active?'#ff536e':'#ffb275';
        segment(...l.start,...l.end,2*l.width,ink,active?0.28:0.18);
        segment(...l.start,...l.end,active?4:2,ink,active?0.9:0.7);
        if(!active)sprite('ring',(l.start[0]+l.end[0])/2,(l.start[1]+l.end[1])/2,220,ink,0.42);
        continue;
      }
      if(l.kind==='teacher_j_before'||l.kind==='teacher_j_after'){
        const exit=l.kind==='teacher_j_after', ink=exit?'#b9a2ff':'#83d8ff';
        segment(...l.start,...l.end,l.width,ink,exit?0.86:0.55);
        if(exit)sprite('ring',...l.start,29,ink,0.84);
        continue;
      }
      if(l.kind==='pgadmin_grid'){
        const [x,y]=l.start, dx=l.end[0]-x, dy=l.end[1]-y;
        const n=Math.max(2,Math.round(Math.hypot(dx,dy)));
        const ux=dx/n,uy=dy/n, extent=l.width*(n-1)/2;
        if(Math.hypot(x-me.x,y-me.y)>reach+extent*2)continue;
        for(let i=0;i<n;i++){
          const shift=i*l.width-extent;
          segment(x-uy*shift-ux*extent,y+ux*shift-uy*extent,
            x-uy*shift+ux*extent,y+ux*shift+uy*extent,3,'#ecb4ff',0.79);
          segment(x+ux*shift+uy*extent,y+uy*shift-ux*extent,
            x+ux*shift-uy*extent,y+uy*shift+ux*extent,3,'#ffd3a0',0.79);
        }
        continue;
      }
      if(l.kind==='dsp_observer_ray'){
        segment(...l.start,...l.end,l.width,'#e0a458',0.32);
        segment(...l.start,...l.end,4,'#ffe0a6',0.95);
        continue;
      }
      if(l.kind==='dsp_observer_attention'){
        const [x,y]=l.start;
        if(Math.hypot(x-me.x,y-me.y)<=reach+l.width) sprite('ring',x,y,l.width*128/61,'#e0a458',0.62);
        continue;
      }
      if(l.kind==='techz_attached'){
        segment(...l.start,...l.end,4,'#ffb74d',0.85);
        sprite('ring',...l.start,52,'#ffb74d',0.72);
        continue;
      }
      if(l.kind==='singularity_pull'||l.kind==='singularity_boom'){
        const [x,y]=l.start,boom=l.kind==='singularity_boom';
        if(Math.hypot(x-me.x,y-me.y)<=reach+l.width){
          sprite('ring',x,y,l.width*128/61,boom?'#ff8bdf':'#b294ff',0.72);
          if(!boom) sprite('ring',x,y,l.width*0.55*128/61,'#b294ff',0.42);
        }
        continue;
      }
      if(l.kind==='dsp_amplifier_link'||l.kind==='dsp_parasite'||l.kind==='scheduler_link'){
        segment(...l.start,...l.end,l.width,l.kind==='dsp_parasite'?'#ff8ed4':l.kind==='scheduler_link'?'#ffb74d':'#ffc66d',0.75);
        continue;
      }
      if(l.kind==='dsp_filter'||l.kind==='dsp_relay'||l.kind==='dsp_amplifier'){
        const [x,y]=l.start;
        if(Math.hypot(x-me.x,y-me.y)<=reach+l.width)
          sprite('ring',x,y,l.width*128/61,l.kind==='dsp_filter'?'#86b6de':l.kind==='dsp_amplifier'?'#ffc66d':'#9be7ff',0.64);
        continue;
      }
      if(l.kind==='network_router'||l.kind==='network_firewall'||l.kind==='network_dhcp'){
        const [x,y]=l.start,router=l.kind==='network_router';
        if(Math.hypot(x-me.x,y-me.y)<=reach+l.width)
          sprite('ring',x,y,l.width*128/61,router?'#ba68c8':l.kind==='network_dhcp'?'#81c784':'#ef8766',0.58);
        continue;
      }
      if(l.kind==='matrix_shell'){
        const [x,y]=l.start;
        if(Math.hypot(x-me.x,y-me.y)<=reach+l.width)
          sprite('ring',x,y,l.width*128/61,'#94dccc',0.66);
        continue;
      }
      const cue=randomCues[l.kind];
      if(cue){
        const [x,y]=l.start;
        const alpha=0.35+0.5*Math.min(1,Math.max(0,(l.until-s.tick)/(hz*.9)));
        sprite('ring',x,y,l.width*128/61,cue[0],alpha);
        R.number(String(cue[1]),x,y-l.width*.62,18,R.col(cue[0]),alpha);
        continue;
      }
      if(l.kind==='series_division'||l.kind==='integral_charge'||l.kind==='ancient_charge'){
        const ancient=l.kind==='ancient_charge',charge=l.kind==='integral_charge'||ancient;
        if(ancient&&!s.enemies.some(e=>e.art==='ancient'&&Math.hypot(e.x-l.start[0],e.y-l.start[1])<=e.r))continue;
        const elapsed=Math.max(0,Math.min(1,1-(l.until-s.tick)/(hz/(charge?4:2))));
        if(elapsed<1)sprite('ring',...l.start,l.width*(0.6+0.4*elapsed)*128/61,ancient?'#8feac8':charge?'#ffd18d':'#bf9afa',0.85*(1-elapsed));
        continue;
      }
      if(l.kind==='arc'&&arcs>128){
        const [x,y]=l.start,dx=l.end[0]-x,dy=l.end[1]-y;
        const u=Math.max(0,Math.min(1,((me.x-x)*dx+(me.y-y)*dy)/(dx*dx+dy*dy||1)));
        if(Math.hypot(x+dx*u-me.x,y+dy*u-me.y)>reach+l.width)continue;
        segment(x,y,...l.end,l.width,'#86d8ff',Math.min(0.87,96/arcs));
        continue;
      }
      const aim=l.kind==='aim',beam=l.kind==='beam'||l.kind==='overdrive';
      const color=l.kind==='roll'?'#ffaf55':l.kind==='link'?'#65b4dc':l.kind==='wall'?'#79859f':l.kind.startsWith('laser_')?'#ff8bdf':l.kind==='arc'?'#86d8ff':l.kind==='turret'?'#ffabdf':l.kind==='agent'?'#ffe177':l.kind==='overdrive'?'#ff471f':'#ff9b46';
      segment(...l.start,...l.end,aim?2:l.width,color,l.kind==='roll'?0.24:aim?0.48:l.kind==='thermal'?0.18:0.87);
      if(beam){
        if(l.kind==='overdrive'){
          segment(...l.start,...l.end,l.width*1.3,'#ff662e',0.26);
          segment(...l.start,...l.end,l.width*0.55,'#ffb34e',0.85);
        }
        segment(...l.start,...l.end,l.kind==='overdrive'?Math.max(5,l.width*0.22):5,'#fff6ca');
        sprite('glow',...l.end,l.kind==='overdrive'?l.width*2.2:76,color,0.8);
      }
    }
    for(const d of f.drones)sprite('autoDrone',d.x,d.y,35,null,1,d.angle);
    for(const shot of f.agent_shots||[]){
      const [x,y]=shot.pos,len=shot.profile===2?24:12;
      const color=shot.layers?'#71f2ff':shot.profile===3?'#d8a4ff':'#ffe177';
      segment(x-len*Math.cos(shot.angle),y-len*Math.sin(shot.angle),x,y,shot.r*1.6,color,0.9);
      sprite('glow',x,y,shot.r*5,color,0.85);
    }
    for(const n of f.needles){
      if(n.experimental)sprite('glow',n.x,n.y,36,'#b6ff44',0.9);
      if(n.hostile)sprite('glow',n.x,n.y,39,'#ff424d',0.95);
      sprite('pk1',n.x,n.y,28,n.hostile?'#ff737d':null,1,n.angle);
    }
    if(me.kit.preview && me.hp>0){
      const [x,y,ok]=me.kit.preview,ink=ok?'#73f2b3':'#ff737d';
      const selected=f.units.filter(u=>u.owner===me.id && !u.until && Math.hypot(u.x-x,u.y-y)<=48)
        .sort((a,b)=>Math.hypot(a.x-x,a.y-y)-Math.hypot(b.x-x,b.y-y))[0];
      if(selected){
        sprite('ring',selected.x,selected.y,63,'#ffe5a0',0.85);
      }else{
        sprite('ring',x,y,48,ink,0.9);
        sprite(me.class===5?'st'+me.kit.profile:'agent',x,y,38,null,0.4);
        if(!ok){segment(x-16,y-16,x+16,y+16,3,ink);segment(x-16,y+16,x+16,y-16,3,ink);}
      }
    }
    if(me.kit.anchor && me.shift_until<=s.tick){
      sprite('ring',...me.kit.anchor,44,'#70e497',0.5);
      sprite('pl7',...me.kit.anchor,39,null,0.3);
    }
  }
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
      if(o.critical&&o.hp>0){
        const installed=s.run.projects.slice(-9);
        installed.forEach((key,i)=>{
          const a=Math.PI*(1.16+i*0.085),r=o.r*1.82;
          const tint=['#71edc6','#ff9678','#ffdd75','#78dafa','#9bb9ff'][key%5];
          sprite('disc',o.x+r*Math.cos(a),o.y+r*Math.sin(a),11,tint);
        });
      }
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
      if(p.levels['context.wave.001'])sprite('ring',p.x,p.y,90*128/61,colors[p.class],0.7);
      sprite('disc',p.x,p.y,p.aura*128/62,colors[p.class],0.085);
      if(Math.hypot(me.x-p.x,me.y-p.y)+Math.hypot(w,h)/2>=p.aura*0.83)sprite('ring',p.x,p.y,p.aura*128/61,colors[p.class],0.22);
    }
    drawField(s,me,low,config.hz);
    for(const m of s.messages||[]){
      if(!m.point||s.tick-m.tick>config.hz*6)continue;
      const [x,y]=m.point;
      sprite('ring',x,y,88+Math.sin(s.tick/8)*9,'#94ffca');
      R.number(String(m.actor),x,y-54,22,R.col('#94ffca'),1);
    }
    for(const area of s.sweeps){
      const {x,y,length,half_width,angle}=area;
      const half=Math.asin(Math.min(1,half_width/length));
      R.sector(x,y,length,angle,2*half,R.col('#ff5f55'),0.30);
      const n=low?12:24;
      for(let i=0;i<n;i++){
        const a=angle-half+2*half*i/n,b=angle-half+2*half*(i+1)/n;
        segment(x+length*Math.cos(a),y+length*Math.sin(a),x+length*Math.cos(b),y+length*Math.sin(b),4,'#ffaba3');
      }
      for(const a of [angle-half,angle+half])segment(x,y,x+length*Math.cos(a),y+length*Math.sin(a),2,'#ffaba3',0.8);
    }
    for(const e of s.enemies){
      if(s.field.controlled[e.id])sprite('ring',e.x,e.y,e.r*2.7,'#4eafff');
      const plasma=s.field.plasma?.[e.id];
      if(plasma)R.number(String(plasma),e.x-e.r-14,e.y-8,20,R.col('#80eaff'),1);
      const infections=s.field.infections[e.id];
      if(infections)R.number(String(infections),e.x+e.r+12,e.y-8,20,R.col('#caff68'),1);
      const heat=s.field.heat[e.id];
      if(heat) sprite('glow',e.x,e.y,e.r*3.4,'#ff7625',0.15+heat*0.006);
      const boss=e.boss;
      if(boss){
        const preparing=s.threats.some(t=>t.source===e.id && s.tick<t.active);
        const casting=s.threats.some(t=>t.source===e.id && s.tick>=t.active && s.tick<t.fade);
        if(preparing||casting)sprite('glow',e.x,e.y,e.r*3.1,casting?'#ff4054':'#ffb34e',0.55);
        const school=monsters.indexOf(e.art),accent=regalia[school];
        const orbit=preparing?1.31+Math.sin(s.tick*0.15)*0.08:1.23;
        const count=[3,8,4,6,12,5,10,24,9][school];
        const spin=s.tick/config.hz*(preparing?1.9:0.65)*(school%2?-1:1);
        sprite('ring',e.x,e.y,e.r*2.36,accent);
        const point=i=>{
          const a=spin+i*Math.PI*2/count;
          const radius=e.r*orbit*(school===4&&i%2?1.25:1);
          return [e.x+Math.cos(a)*radius,e.y+Math.sin(a)*radius*(school===0?0.68:1),a];
        };
        for(let j=0;j<count;j++){
          const [x,y,a]=point(j),[vx,vy]=point(j+1);
          if([0,2,4,6,8].includes(school))segment(x,y,vx,vy,2,accent,0.65);
          if([0,1,5,6].includes(school))sprite(school===5?'ring':'disc',x,y,school===5?18:10,accent);
          if([2,3,7].includes(school))R.spr(A.sprites.white,x,y,school===7?16:21,6,a+(school===2?Math.PI/4:0),R.col(accent),1,0);
          if(school===8)segment(x,y,...point(j+4).slice(0,2),1.6,accent,0.4);
        }
      }
      if(e.spectral)sprite('ring',e.x,e.y,e.r*2.9,'#c7a6ff',0.82);
      sprite('et'+monsters.indexOf(e.art),e.x,e.y,e.r*2.25,e.spectral?'#e1bee7':undefined,e.spectral?0.68:1);
      rect(e.x-e.r,e.y+e.r+12,e.r*2,4,'#191a1f');
      rect(e.x-e.r,e.y+e.r+12,e.r*2*e.hp/e.max_hp,4,boss?'#cfabff':'#fa787c');
      if(e.protection.shield>0){
        sprite('ring',e.x,e.y,e.r*2.7,'#76e3ff',0.85);
        rect(e.x-e.r,e.y+e.r+6,e.r*2*Math.min(1,e.protection.shield/(e.art==='resistor'?26:60)),4,'#76e3ff');
      }
      const stack=s.field.resonance[e.id]?.[0];
      if(stack)R.number(String(stack),e.x,e.y-e.r-18,22,R.col('#54e4df'),1);
      if(heat)rect(e.x-e.r,e.y+e.r+18,e.r*2*Math.min(heat,100)/100,4,'#ff9134');
      if(s.field.weakened[e.id])sprite('ring',e.x,e.y,e.r*2.35,'#93ff80',0.65);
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
      if(p.stats?.marked_until>s.tick)sprite('ring',p.x,p.y,78,'#ffb360',0.8);
      if(p.stats?.vulnerable_until>s.tick)sprite('warn',p.x,p.y-40,25,'#ff827d',0.86);
      if(p.dash_ticks)sprite('glow',p.x,p.y,89,colors[p.class],0.7);
      if(p.id===me.id) sprite('ring',p.x,p.y,49,'#ffffff',0.95);
      sprite('pl'+p.class,p.x,p.y,40,null,fade);
      if([0,1,4,6,7].includes(p.class) && A.sprites['wp'+p.class]){
        const [count,spread]=p.kit.volley||[1,0];
        for(let i=0;i<count;i++){
          const a=p.angle+(count>1?spread*(i/(count-1)-0.5):0);
          R.spr(A.sprites['wp'+p.class],p.x+Math.cos(a)*17,p.y+Math.sin(a)*17,32,count>1?17:32,a,R.WHITE,fade,0);
        }
      }
      if(p.downed_until){
        sprite('ring',p.x,p.y,60,'#ffbb64');
        rect(p.x-10,p.y-3,20,6,'#ffe9b2');rect(p.x-3,p.y-10,6,20,'#ffe9b2');
        rect(p.x-25,p.y+33,50,5,'#333844');rect(p.x-25,p.y+33,50*rescueFraction(p),5,'#7aeac0');
      }
    }
    for(const b of s.bullets){
      if(b.kind==='hostile'){
        sprite('disc',b.x,b.y,b.r*2,'#ff365a');sprite('ring',b.x,b.y,b.r*2.6,'#fff0ee');
      }else if(b.kind==='shard'||b.kind==='drone'){
        const ink=b.kind==='shard'?'#ffc894':'#77ddff';
        segment(b.x,b.y,b.x-b.vx/65,b.y-b.vy/65,3,ink);
        sprite('disc',b.x,b.y,b.r*2.2,ink);
      }else if(['missile','echo_missile','auto_missile','barrage'].includes(b.kind)){
        sprite('pk0',b.x,b.y,b.r*3,null,1,Math.atan2(b.vy,b.vx));
      }else{
        if(high) sprite('glow',b.x,b.y,23,'#ffd57d');
        sprite('disc',b.x,b.y,b.r*2,'#ffecab');
      }
    }
    for(const ev of s.events){
      const progress=(s.tick-ev.tick)/(config.hz*0.45);
      if(progress<0.7 && ev.kind==='blast'){
        sprite('ring',ev.x,ev.y,ev.amount*128/61,'#ffb375',0.7-progress);
        sprite('disc',ev.x,ev.y,ev.amount*128/62,'#ff9742',(0.7-progress)*0.27);
      }
      if(progress>=1 || !['enemy_hit','ally_hit','player_hit','heal','rewind'].includes(ev.kind))continue;
      const color=['heal','rewind'].includes(ev.kind)?'#6af1a0':['player_hit','ally_hit'].includes(ev.kind)?'#ff8b89':'#fff0c8';
      sprite('ring',ev.x,ev.y,34+progress*35,color,0.65*(1-progress));
      if(!low)R.number(String(Math.ceil(ev.amount)),ev.x,ev.y-25-progress*40,18,R.col(color),1-progress);
    }
    R.flush();
  }
  return {init,paint,names,colors,rescueFraction,get frameInterval(){return frameInterval;},get zoom(){return zoom;},get scale(){return scale||1;}};
})();
