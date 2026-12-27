'use strict';
const Scene = (() => {
  const {atlas:A,render:R} = window.G;
  const colors = ['#fa6469','#5c9aff','#c490fe','#f8db62','#ff934b','#ff88be','#52dbc7','#66df8d'];
  const names = ['Спамер','Автокомплит','Контекст','Оркестратор','Компилятор','Деплойер','Пушер','Патчер'];
  const monsters = [];
  const enemyArt = new Map();
  const familyInk=['#82dd9a','#ffbf86','#a2b5ff','#d5a3ff','#f9e27a','#8dccff','#6ee9f3','#ffae77','#ff9db0'];
  const phaseInk=['#e3e9f7','#ffd38e','#ff9fb5','#ffecaa'];
  const gateRoles=['swarm','ranged','special','elite','siege','support','boss','child'];
  const heavyGateRoles=new Set(['elite','siege','support','special']);
  // Only adjacent authoritative snapshots can produce a movement trail.
  // Reconnects, new sessions, replay seeks and teleports never invent one.
  let priorEnemyFrame=null, enemyMotion=new Map();
  function trackMotion(s,hz){
    if(priorEnemyFrame?.source===s)return;
    const previous=priorEnemyFrame;
    const dt=previous&&s.session===previous.session?s.tick-previous.tick:0;
    const usable=dt>0&&dt<=hz*.35;
    const positions=new Map(), motion=new Map();
    for(const e of s.enemies){
      positions.set(e.id,e);
      if(!usable)continue;
      const old=previous.positions.get(e.id);
      if(!old)continue;
      const dx=e.x-old.x,dy=e.y-old.y,d=Math.hypot(dx,dy),speed=d*hz/dt;
      // Do not stretch a trail between teleported / newly corrected bodies.
      if(speed>=80&&speed<=900&&d<=Math.max(24,e.r*1.8))
        motion.set(e.id,{angle:Math.atan2(dy,dx),dx:dx/d,dy:dy/d,speed});
    }
    priorEnemyFrame={source:s,positions,session:s.session,tick:s.tick};enemyMotion=motion;
  }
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
  let miniBase=null,miniMap=null,miniFrame=null;
  function overview(map,s,me,w,h,feedback,hz){
    const mw=mini.canvas.width,mh=mini.canvas.height;
    // Every visible map primitive is a function of the authoritative
    // snapshot and the camera dimensions. Between network arrivals neither
    // the enemies nor the pulsing help marker advance. Do not repaint an
    // identical map at 60 FPS when the room publishes at 16–32 Hz.
    if(miniFrame?.source===s&&miniFrame.tick===s.tick&&miniFrame.map===map&&
      miniFrame.id===me.id&&miniFrame.x===me.x&&miniFrame.y===me.y&&
      miniFrame.w===w&&miniFrame.h===h&&miniFrame.mw===mw&&miniFrame.mh===mh)return;
    const k=Math.min((mw-16)/map.w,(mh-16)/map.h),ox=(mw-map.w*k)/2,oy=(mh-map.h*k)/2;
    // Cache immutable geometry and exact entrance markers. Dynamic bodies
    // and danger are painted on each new authoritative frame or view change.
    if(miniMap!==map||miniBase?.width!==mw||miniBase?.height!==mh){
      miniBase=document.createElement('canvas');miniBase.width=mw;miniBase.height=mh;
      miniMap=map;
      const c=miniBase.getContext('2d');c.translate(ox,oy);
      c.fillStyle='#455666';c.fillRect(0,0,map.w*k,map.h*k);
      const tile=map.cell*k;c.fillStyle='#182533';
      for(const [x,y,w,h] of map.rects)c.fillRect(x*tile,y*tile,w*tile,h*tile);
      c.strokeStyle='#6c8193';c.lineWidth=1;c.strokeRect(0,0,map.w*k,map.h*k);
      for(const [x,y] of map.esp||[]){
        c.fillStyle='#d4a272';c.beginPath();c.moveTo(x*k,y*k-4);c.lineTo(x*k+4,y*k);c.lineTo(x*k,y*k+4);c.lineTo(x*k-4,y*k);c.closePath();c.fill();
      }
    }
    mini.clearRect(0,0,mw,mh);mini.drawImage(miniBase,0,0);
    mini.save();mini.translate(ox,oy);
    function dot(obj,r,color){
      mini.fillStyle=color;mini.beginPath();mini.arc(obj.x*k,obj.y*k,r,0,Math.PI*2);mini.fill();
    }
    // Batch ordinary blips. At very high density, small squares keep all
    // occupied map locations visible without thousands of per-dot paths.
    mini.fillStyle='#ff746f';
    if(s.enemies.length>400){
      for(const e of s.enemies)if(!e.boss)mini.fillRect(e.x*k-1.5,e.y*k-1.5,3,3);
    }else{
      mini.beginPath();
      for(const e of s.enemies)if(!e.boss){
        const x=e.x*k,y=e.y*k;mini.moveTo(x+3.4,y);mini.arc(x,y,3.4,0,Math.PI*2);
      }
      mini.fill();
    }
    // Authoritative danger areas are in the map too; warning is outlined,
    // active harm is filled. The arena retains every full-size cue.
    for(const t of s.threats||[]){
      if(s.tick>=t.fade)continue;
      mini.beginPath();mini.arc(t.x*k,t.y*k,Math.max(2,t.r*k),0,Math.PI*2);
      if(s.tick<t.active){mini.strokeStyle='#ffcc77';mini.lineWidth=1.1;mini.stroke();}
      else{mini.fillStyle='#ff40547a';mini.fill();}
    }
    // Boss diamonds are visible above the red crowd even at map-scale.
    mini.fillStyle='#ffcb86';mini.strokeStyle='#fff4d0';mini.lineWidth=1.5;
    for(const e of s.enemies)if(e.boss){
      const x=e.x*k,y=e.y*k,r=8;mini.beginPath();
      mini.moveTo(x,y-r);mini.lineTo(x+r,y);mini.lineTo(x,y+r);mini.lineTo(x-r,y);mini.closePath();
      mini.fill();mini.stroke();
    }
    for(const o of s.objectives){
      const r=o.critical?8:5;dot(o,r+2,'#15212e');dot(o,r,o.hp<=0?'#444b56':o.critical?'#89d8ff':'#8cddcb');
      if(o.critical&&o.hp>0&&o.hp<o.max_hp){mini.strokeStyle='#f3d091';mini.lineWidth=1.5;mini.beginPath();mini.arc(o.x*k,o.y*k,r+4,-Math.PI/2,-Math.PI/2+Math.PI*2*o.hp/o.max_hp);mini.stroke();}
      const risk=(s.objective_risks||[]).find(w=>w.target===o.id&&w.at>s.tick);
      if(risk){
        mini.strokeStyle='#ffd166';mini.lineWidth=2;mini.setLineDash([4,3]);mini.beginPath();
        mini.arc(o.x*k,o.y*k,r+10,0,Math.PI*2);mini.stroke();mini.setLineDash([]);
      }
      const impact=feedback.objectives.get(o.id);
      if(impact){
        const x=o.x*k,y=o.y*k;
        if(impact.hostile>0){mini.strokeStyle='#ff846d';mini.lineWidth=2;mini.strokeRect(x-r-6,y-r-6,2*r+12,2*r+12);}
        if(impact.friendly>0){mini.strokeStyle='#f9a2ef';mini.lineWidth=2;mini.beginPath();mini.moveTo(x,y-r-8);mini.lineTo(x+r+8,y);mini.lineTo(x,y+r+8);mini.lineTo(x-r-8,y);mini.closePath();mini.stroke();}
      }
    }
    if(s.run.solo_lane&&s.phase==='practice'){
      const point=s.run.solo_lane.point;
      const target=point?{x:point[0],y:point[1]}:s.objectives.filter(o=>o.critical)[s.run.solo_lane.side];
      if(target){
        mini.strokeStyle='#ffb34e';mini.lineWidth=3;
        mini.beginPath();mini.arc(target.x*k,target.y*k,14,0,Math.PI*2);mini.stroke();
      }
    }
    for(const p of s.players)dot(p,p.id===me.id?7:5,p.hp<=0?'#ffbf56':p.id===me.id?'#fff':colors[p.class]);
    // Tactical pings have a cyan diamond, distinct from copper entrances,
    // gold teachers and red danger. Label the real sending slot.
    for(const p of Object.values(s.pings||{})){
      if(p.until<=s.tick)continue;
      const x=p.point[0]*k,y=p.point[1]*k;
      mini.strokeStyle='#83eefb';mini.lineWidth=2;mini.beginPath();
      mini.moveTo(x,y-8);mini.lineTo(x+8,y);mini.lineTo(x,y+8);mini.lineTo(x-8,y);mini.closePath();mini.stroke();
      mini.fillStyle='#adf5ff';mini.font='700 12px Segoe UI,sans-serif';mini.textAlign='center';mini.fillText(String(p.actor),x,y-12);
    }
    mini.strokeStyle='#ffffff99';mini.lineWidth=2;
    mini.strokeRect((me.x-w/2)*k,(me.y-h/2)*k,w*k,h*k);
    if(s.map_id==='twin'){
      mini.font='bold 20px sans-serif';mini.textAlign='center';mini.textBaseline='middle';
      mini.lineWidth=4;mini.strokeStyle='#172333';mini.fillStyle='#ddf2ff';
      for(const o of s.objectives)if(o.critical){
        const label=o.id===1?'А':'Б',x=o.x*k,y=o.y*k-23;
        mini.strokeText(label,x,y);mini.fillText(label,x,y);
      }
    }
    for(const m of s.messages||[]){
      if(!m.point||s.tick-m.tick>hz*6)continue;
      const [x,y]=m.point;
      mini.lineWidth=3;mini.strokeStyle='#94ffca';
      mini.beginPath();mini.arc(x*k,y*k,14+Math.sin(s.tick/8)*2,0,Math.PI*2);mini.stroke();
    }
    mini.restore();
    miniFrame={source:s,tick:s.tick,map,id:me.id,x:me.x,y:me.y,w,h,mw,mh};
  }
  let loaded = false, art, camera, scale;
  function preset(){
    localStorage.setItem('v2.quality',quality.value);
    localStorage.setItem('v2.sceneScale',sceneScale.value);
    localStorage.setItem('v2.fpsLimit',fpsLimit.value);
    frameInterval=Number(fpsLimit.value)?1000/Number(fpsLimit.value):quality.value==='low'?32:15;
    R.renderScale = Number(sceneScale.value)||{high:1,medium:0.9,low:0.7}[quality.value];
    R.resize();
  }
  // These class silhouettes are deliberately not just rescaled copies of
  // the yellow assault circle. They work with either renderer and even
  // if an optional SVG cannot be loaded.
  function agentBadge(name,kind){
    A.add(name,96,96,(ctx)=>{
      ctx.translate(48,48);
      const poly=(points,fill,stroke,width=4)=>{
        ctx.beginPath();points.forEach(([x,y],i)=>i?ctx.lineTo(x,y):ctx.moveTo(x,y));
        ctx.closePath();ctx.fillStyle=fill;ctx.fill();
        ctx.lineWidth=width;ctx.lineJoin='round';ctx.strokeStyle=stroke;ctx.stroke();
      };
      if(kind==='legend'){
        // Amethyst eight-pointed hull and an ivory crown.
        const pts=Array.from({length:16},(_,i)=>{
          const a=i*Math.PI/8,r=i%2?25:44;return [Math.cos(a)*r,Math.sin(a)*r];
        });
        poly(pts,'#542c88','#e1b4ff',5);
        poly([[-21,12],[-25,-15],[-10,-5],[0,-23],[10,-5],[25,-15],[21,12]],'#fff4c2','#f8db62',4);
        poly([[-16,18],[16,18],[16,12],[-16,12]],'#fbe57f','#fff4d5',2);
      }else if(kind==='scaled'){
        // Scaling (RMB): blue angular drone with long fins and cyan eye.
        poly([[-39,-34],[2,-29],[42,0],[2,29],[-39,34],[-22,0]],'#123656','#a0f4ff',5);
        poly([[-20,-29],[-31,-8],[-15,-8],[9,-19]],'#1b6d9d','#4bc9ff',3);
        poly([[-20,29],[-31,8],[-15,8],[9,19]],'#1b6d9d','#4bc9ff',3);
        poly([[-16,-12],[21,0],[-16,12],[-5,0]],'#e5fdff','#5fe8ff',4);
      }else if(kind==='elite'){
        poly([[0,-41],[42,0],[0,41],[-42,0]],'#6b441b','#ffc375',5);
        poly([[0,-23],[25,0],[0,23],[-25,0]],'#f4ad42','#fff2bc',4);
        poly([[-13,-11],[13,0],[-13,11]],'#fff5d5','#fff5d5',2);
      }else{
        poly([[-34,-31],[32,-31],[35,14],[0,43],[-35,14]],'#164d43','#a4ffe2',5);
        poly([[-14,-8],[-4,-8],[-4,-18],[4,-18],[4,-8],[14,-8],[14,1],[4,1],[4,12],[-4,12],[-4,1],[-14,1]],'#e0ffec','#e0ffec',2);
      }
    });
  }
  // Monochrome role marks are baked once into the same sprite atlas.
  // Spawn rings and faint chassis marks use shape as well as family color:
  // they remain differentiable when color isn't, and require no DOM particles.
  function roleGlyph(role){
    A.add('enemyGate_'+role,64,64,c=>{
      c.translate(32,32);c.strokeStyle='#fff';c.fillStyle='#fff';
      c.lineWidth=3.5;c.lineJoin='round';c.lineCap='round';
      const path=(pts,close=false)=>{
        c.beginPath();pts.forEach(([x,y],i)=>i?c.lineTo(x,y):c.moveTo(x,y));
        if(close)c.closePath();c.stroke();
      };
      const repeat=(n,fn)=>{
        for(let i=0;i<n;i++){c.save();c.rotate(i*2*Math.PI/n);fn();c.restore();}
      };
      if(role==='swarm'){
        // Three inward chevrons, like a fast-moving pack.
        repeat(3,()=>path([[-10,-26],[0,-16],[10,-26]]));
      }else if(role==='ranged'){
        repeat(4,()=>{path([[-8,-27],[8,-27]]);path([[0,-24],[0,-17]]);});
      }else if(role==='support'){
        // Four plus signs, distinct from a crosshair.
        repeat(4,()=>{path([[-6,-23],[6,-23]]);path([[0,-29],[0,-17]]);});
      }else if(role==='elite'){
        path([[0,-30],[30,0],[0,30],[-30,0]],true);
        repeat(4,()=>path([[-6,-22],[0,-26],[6,-22]]));
      }else if(role==='siege'){
        repeat(4,()=>{path([[-15,-27],[-27,-27],[-27,-15]]);path([[-20,-20],[-14,-14]]);});
      }else if(role==='special'){
        repeat(4,()=>{c.beginPath();c.arc(0,0,26,-Math.PI*.62,-Math.PI*.38);c.stroke();
          path([[0,-27],[6,-21],[0,-17]]);});
      }else if(role==='boss'){
        repeat(8,()=>path([[-7,-24],[0,-31],[7,-24]]));
      }else{
        repeat(4,()=>path([[-5,-24],[5,-24]]));
      }
    });
  }
  const enemyProfile=e=>enemyArt.get(e.art)||{index:0,role:e.boss?'boss':'child',ink:familyInk[0],family:0};
  function inView(x,y,margin,w,h){
    return x+margin>=camera[0]&&x-margin<=camera[0]+w&&y+margin>=camera[1]&&y-margin<=camera[1]+h;
  }
  // Bearing markers describe directions, not collision geometry. The
  // former fixed screen margin put both Twin goals behind the squad and
  // replay/shop panels. Pull only off-arena indicators along the same ray
  // until their entire small badge fits in the unobstructed arena.
  let bearingRects=[],bearingDirty=true,bearingMeasured=0,bearingWatch,bearingReady=false,bearingWidth=0,bearingHeight=0;
  const bearingPanelSelector='header,#squad-status,#timing,#boss-bars,#progress-tools,#break,#player,#gauges,#minimap,#hint,#rescue,#controls,#replay,#battle-announcement,#sandbox,#chat,#messages,#stats,#status,#result';
  function watchBearingPanels(){
    if(!window.ResizeObserver)return;
    bearingWatch=new ResizeObserver(()=>{bearingDirty=true;});
    for(const node of document.querySelectorAll(bearingPanelSelector))bearingWatch.observe(node);
    window.addEventListener('resize',()=>{bearingDirty=true;});
  }
  function bearingPoint(dx,dy,edge,margin){
    const vx=dx/edge*scale,vy=dy/edge*scale,cx=innerWidth/2,cy=innerHeight/2;
    if(!bearingReady){
      bearingReady=true;
      const now=performance.now();
      // ResizeObserver handles drawers/rows changing dimensions. In
      // addition, update at most ten times per second for position-only CSS
      // changes; many concurrent arrows share the same geometry.
      if(bearingDirty||bearingWidth!==innerWidth||bearingHeight!==innerHeight||now-bearingMeasured>=100){
        bearingRects=[...document.querySelectorAll(bearingPanelSelector)].map(n=>n.getBoundingClientRect())
          .filter(r=>r.width>0&&r.height>0);
        bearingDirty=false;bearingMeasured=now;bearingWidth=innerWidth;bearingHeight=innerHeight;
      }
    }
    let at=1;
    const inset=2/Math.max(1,Math.hypot(vx,vy));
    // Work back toward the viewer through possibly overlapping panels.
    // The usual case is a single intersection; avoid per-arrow dictionaries
    // and allocate no intermediary arrays even in very dense rooms.
    for(let i=0;i<bearingRects.length;i++){
      const px=cx+vx*at,py=cy+vy*at;
      let earlier=at;
      for(const r of bearingRects){
        const l=r.left-margin,t=r.top-margin,rgt=r.right+margin,b=r.bottom+margin;
        if(px<l||px>rgt||py<t||py>b)continue;
        const enterX=vx>0?(l-cx)/vx:vx<0?(rgt-cx)/vx:-Infinity;
        const enterY=vy>0?(t-cy)/vy:vy<0?(b-cy)/vy:-Infinity;
        earlier=Math.min(earlier,Math.max(enterX,enterY)-inset);
      }
      if(earlier===at)break;
      at=earlier;
    }
    // A user-opened central modal may cover the whole ray. Keep the
    // original bearing rather than piling markers on the player's body.
    if(at<=.05)at=1;
    return [camera[0]+(cx+vx*at)/scale,camera[1]+(cy+vy*at)/scale];
  }
  function spawnCue(e,s,hz,w,h,dense,low,clusters){
    if(!Number.isFinite(e.spawn_tick))return;
    const lifetime=hz*(e.boss?1.45:0.78);
    const age=(s.tick-e.spawn_tick)/lifetime;
    if(age<0||age>=1)return;
    const [x,y]=e.spawn_pos||[e.x,e.y],r=e.r;
    if(!inView(x,y,r*3+32,w,h))return;
    const profile=enemyProfile(e),ink=e.boss?regalia[profile.family]:profile.ink;
    // Many simultaneous arrivals share a marked gate. Blend their
    // decoration down without dropping a single real body or arrival.
    const group=!e.boss&&clusters?clusters.get(Math.floor(x/96)+'/'+Math.floor(y/96))||1:1;
    const fade=(1-age)/Math.sqrt(group);
    const gateRadius=r*(1.3+1.2*age)+9;
    // This is an arrival signature, not a danger radius: open geometric
    // glyphs, soft family-colored bloom, and no hostile-area fill.
    if(!dense&&!low||e.boss)sprite('glow',x,y,gateRadius*2.4,ink,0.5*fade);
    sprite('enemyGate_'+profile.role,x,y,gateRadius*2,ink,0.88*fade,age*.55);
    if(e.boss||!dense&&!low)sprite('auraEdge',x,y,gateRadius*2.18,ink,0.63*fade);
  }
  // Every visible authoritative circle remains submitted at its actual
  // center/radius. Conservative AABB tile overlap bounds the cumulative
  // fill alpha, preventing hundreds of warnings from painting the room
  // opaque. Tile overestimation is intentional, never undercounts a pixel.
  let dangerCache=null;
  function dangerDensity(s,x0,y0,w,h){
    if(dangerCache?.s===s&&dangerCache.x0===x0&&dangerCache.y0===y0&&dangerCache.w===w&&dangerCache.h===h)return dangerCache;
    const list=s.threats.filter(t=>t.x+t.r+45>=x0&&t.x-t.r-45<=x0+w&&t.y+t.r+45>=y0&&t.y-t.r-45<=y0+h);
    const dense=list.length>12,map=new Map(),bearings=new Uint16Array(24);
    if(dense){
      const cell=96,cols=Math.max(1,Math.ceil(w/cell)),rows=Math.max(1,Math.ceil(h/cell));
      const counts=[new Uint32Array(cols*rows),new Uint32Array(cols*rows),new Uint32Array(cols*rows)];
      const total=new Uint32Array(cols*rows),clamp=(n,max)=>Math.max(0,Math.min(max,n));
      const entries=list.map(t=>{
        const kind=s.tick<t.active?0:s.tick<t.fade?1:2;
        // Include texture/raster margin in the bound.
        const r=t.r+5;
        return {t,kind,a:clamp(Math.floor((t.x-r-x0)/cell),cols-1),b:clamp(Math.floor((t.x+r-x0)/cell),cols-1),
          c:clamp(Math.floor((t.y-r-y0)/cell),rows-1),d:clamp(Math.floor((t.y+r-y0)/cell),rows-1)};
      });
      for(const e of entries)for(let y=e.c;y<=e.d;y++)for(let x=e.a;x<=e.b;x++){
        const i=y*cols+x;counts[e.kind][i]++;total[i]++;
      }
      for(const e of entries){
        let n=1,all=1;
        for(let y=e.c;y<=e.d;y++)for(let x=e.a;x<=e.b;x++){
          const i=y*cols+x;n=Math.max(n,counts[e.kind][i]);all=Math.max(all,total[i]);
        }
        map.set(e.t.id,{n,all});
      }
    }
    for(const t of s.threats)if(s.tick<t.fade){
      const angle=Math.atan2(t.y-(y0+h/2),t.x-(x0+w/2));
      bearings[Math.min(23,Math.floor((angle+Math.PI)/Math.PI*12))]++;
    }
    return dangerCache={s,x0,y0,w,h,list,dense,map,bearings};
  }
  // Red hostile bodies remain distinct at all distances. In an actual
  // late mixed wave there can be >5000 projectiles and >200 packed into
  // local 3×3 cells, where white halos form a wall of glare. Temper only
  // the far crowded decoration; do not merge, hide, resize or predict any
  // projectile. Near the player and large shots always keep full contrast.
  let projectileStyleCache=null;
  function projectileCrowd(s,me){
    let cache=projectileStyleCache;
    const bullets=s.bullets;
    if(cache?.source!==s){
      cache=projectileStyleCache={source:s,base:null,alpha:null};
      if(bullets.length<96)return null;
      const buckets=new Map(),cell=48,stride=65536,keys=new Int32Array(bullets.length);
      let count=0;
      for(let i=0;i<bullets.length;i++){
        const b=bullets[i];if(b.kind!=='hostile')continue;
        // These small signed world-cell indices have disjoint x/y ranges on
        // every real map, including the border. No rounding of coordinates
        // is used for painting or collision — only for visual density.
        const key=Math.floor(b.x/cell)+Math.floor(b.y/cell)*stride;
        keys[i]=key;buckets.set(key,(buckets.get(key)||0)+1);count++;
      }
      if(count<96)return null;
      const styles=new Map();
      for(const key of buckets.keys()){
        let local=0;
        for(let y=-1;y<=1;y++)for(let x=-1;x<=1;x++)local+=buckets.get(key+x+y*stride)||0;
        styles.set(key,local>12?Math.max(.42,Math.sqrt(12/local)):1);
      }
      cache.base=new Float32Array(bullets.length);
      for(let i=0;i<bullets.length;i++)cache.base[i]=bullets[i].kind==='hostile'?(styles.get(keys[i])??1):1;
    }
    if(!cache.base)return null;
    // The local safety priority is also immutable between authoritative
    // receipts. A changed observer must recompute from real positions.
    if(cache.alpha&&cache.viewer===me.id&&cache.x===me.x&&cache.y===me.y)return cache.alpha;
    const alpha=new Float32Array(bullets.length);
    for(let i=0;i<bullets.length;i++){
      const b=bullets[i];
      alpha[i]=b.kind!=='hostile'||b.r>=14||(b.x-me.x)**2+(b.y-me.y)**2<=(180+b.r)**2?1:cache.base[i];
    }
    cache.viewer=me.id;cache.x=me.x;cache.y=me.y;cache.alpha=alpha;
    return alpha;
  }
  function teacherPhaseCue(e,boss,s,hz,accent){
    const phase=Math.min(4,Math.max(1,boss?.phase||1));
    // Phase pips are not tied to HP estimates or a private client clock.
    // The actual phase is serialized alongside each teacher's current HP.
    if(boss){
      for(let i=0;i<phase;i++){
        const a=-Math.PI/2+(i-(phase-1)/2)*.18,r=e.r*1.52;
        R.spr(A.sprites.white,e.x+Math.cos(a)*r,e.y+Math.sin(a)*r,
          12+e.r*.035,5,a+Math.PI/2,R.col(phaseInk[phase-1]),0.98,0);
      }
    }
    if(!Number.isFinite(boss?.phase_tick)||phase===1)return;
    const progress=(s.tick-boss.phase_tick)/(hz*1.12);
    if(progress<0||progress>=1)return;
    const f=1-progress,ink=phaseInk[phase-1];
    sprite('glow',e.x,e.y,e.r*4.1,accent,0.38*f);
    sprite('enemyGate_boss',e.x,e.y,e.r*(2.65+1.75*progress),ink,0.94*f,progress);
    sprite('ring',e.x,e.y,e.r*(2.6+2.4*progress),ink,0.85*f);
  }
  async function init(config){
    if (art) return art;
    A.init();
    WorldArt.prepare();
    // Thin source-radius outlines for overlapping hazards. Unlike the
    // decorative thick ring their width remains small at large radii.
    for(const [key,dashed] of [['dangerThin',false],['dangerDash',true]])A.add(key,128,128,(ctx)=>{
      ctx.strokeStyle='#fff';ctx.lineWidth=2;ctx.lineCap='round';
      if(dashed)ctx.setLineDash([10,6]);
      ctx.beginPath();ctx.arc(64,64,60,0,Math.PI*2);ctx.stroke();
    });
    // A personal locator remains visible over dense projectile/effect
    // stacks. Only the four corners are painted; the actual body, incoming
    // shots, and targeting area inside stay untouched.
    A.add('selfFocus',128,128,c=>{
      c.lineCap='round';c.lineJoin='round';
      const corners=[[1,1],[-1,1],[-1,-1],[1,-1]];
      for(const [color,width] of [['#101923',9],['#fff7dd',4]]){
        c.strokeStyle=color;c.lineWidth=width;
        for(const [sx,sy] of corners){
          c.beginPath();c.moveTo(64+sx*29,64+sy*48);c.lineTo(64+sx*48,64+sy*48);
          c.lineTo(64+sx*48,64+sy*29);c.stroke();
        }
      }
    });
    const combatNumbers=document.getElementById('combatNumbers');
    if(combatNumbers){
      const saved=localStorage.getItem('v2.combatNumbers');
      combatNumbers.value=['own','all','off'].includes(saved)?saved:'own';
      combatNumbers.addEventListener('change',()=>localStorage.setItem('v2.combatNumbers',combatNumbers.value));
    }
    R.init(document.querySelector('canvas'),new URLSearchParams(location.search).has('canvas'));
    watchBearingPanels();
    // Canvas2D already clips native drawing efficiently; the measured
    // extra JavaScript checks regressed its software-rendered median.
    R.cullSprites=R.mode==='webgl2';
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
    agentBadge('superAgent','legend');agentBadge('scaledAgent','scaled');
    agentBadge('eliteAgent','elite');agentBadge('guardAgent','guard');
    config.classes.forEach((key,i)=>A.pl(i,names[i],colors[i]));
    gateRoles.forEach(roleGlyph);
    config.roster.forEach(({key,fam,role,boss},i)=>{
      monsters.push(key);enemyArt.set(key,{index:i,role,ink:familyInk[fam%familyInk.length],family:fam});
      A.et(i,key,fam,role,boss);
    });
    A.pk(0,'missile','#8bd2ff','');
    A.pk(1,'syringe','#74f5a8','');
    for(const key of config.children||[]){
      if(enemyArt.has(key))continue;
      enemyArt.set(key,{index:monsters.length,role:'child',ink:familyInk[0],family:0});
      A.et(monsters.length,key,0,'child',false);monsters.push(key);
    }
    art=A.loadArt({cls:config.classes.map(key=>[key]),et:monsters.map((key,i)=>[i,key]),pk:[['missile',0,0,'#8bd2ff'],['syringe',0,0,'#74f5a8']]})
      .then(()=>{loaded=true});
    return art;
  }
  const rect=(x,y,w,h,c,a=1)=>R.rect(x,y,w,h,R.col(c),a);
  const sprite=(key,x,y,size,color,alpha=1,angle=0)=>
    R.spr(A.sprites[key],x,y,size,size,angle,color?R.col(color):R.WHITE,alpha,0);
  const agentArt=kind=>kind===1?'superAgent':kind===4?'eliteAgent':kind===5?'scaledAgent':'guardAgent';
  const agentInk=kind=>kind===1?'#dca2ff':kind===4?'#ffc375':kind===5?'#68eaff':'#94f4d0';
  function agentRescueFraction(player){
    return Math.max(0,Math.min(1,(player.agent_rescue?.medical_ticks??0)/(3*config.hz)));
  }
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
    // Draw the weaker full rings first, using their own thin
    // lavender-blue edge. Their simultaneous radius used to hide the
    // actual aimed arc (same color, thick stroke, drawn on top).
    for(const wave of f.fronts){
      if(!wave.circle||wave.start>s.tick)continue;
      const {origin:[x,y],d}=wave;
      if(d>0&&Math.abs(Math.hypot(x-me.x,y-me.y)-d)<=reach+d*0.04+12)
        sprite('auraEdge',x,y,d*128/63,'#9cc9ff',0.62);
    }
    for(const wave of f.fronts){
      if(wave.circle||wave.start>s.tick)continue;
      // The leading crest is the real swept arc used by body/shot contacts.
      // Stronger bow, visible bright core, and a fading wake communicate
      // movement rather than a straight beam or a second full circle.
      const {origin:[x,y],angle:a,d,width:w}=wave;
      const c=Math.cos(a),sn=Math.sin(a),sag=Math.min(w*0.65,d);
      if(!(sag>0) || Math.hypot(x+c*d-me.x,y+sn*d-me.y)>reach+w+sag+24)continue;
      const r=(w*w+sag*sag)/(2*sag),half=Math.asin(Math.min(1,w/r));
      const n=Math.max(8,Math.min(low?16:32,Math.ceil(Math.sqrt(sag*scale)*2.5)));
      let px,py;
      for(let j=0;j<=n;j++){
        const t=-half+2*half*j/n;
        const along=d-r+r*Math.cos(t),across=r*Math.sin(t);
        const u=x+c*along-sn*across,v=y+sn*along+c*across;
        if(j){
          // A restrained aqua wake and strong white-aqua crest. No opaque
          // area fill, so enemy shots remain legible through the effect.
          // The soft line tile overlaps adjoining chords by two world
          // pixels, preventing the glow from resembling separate bricks.
          const mx=(px+u)/2,my=(py+v)/2;
          const len=Math.hypot(u-px,v-py)+2,rot=Math.atan2(v-py,u-px);
          R.spr(A.sprites.line,mx-c*15,my-sn*15,len,18,rot,R.col('#35d6bc'),0.45,0);
          R.spr(A.sprites.line,mx,my,len,28,rot,R.col('#4efbe1'),0.95,0);
          segment(px,py,u,v,4,'#e3fff8');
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
        const kind=unit.agent_kind||0,scaled=kind===5,guard=kind===2||kind===3;
        const body=kind?agentArt(kind):A.sprites.agent?'agent':'ag4';
        const ink=agentInk(kind);
        if(kind){
          sprite('glow',x,y,87,ink,0.55);
          // Not another large yellow circle: three luminous, directional
          // markers around each special hull remain readable when zoomed out.
          for(let i=0;i<3;i++){
            const a=s.tick/hz*1.6+i*Math.PI*2/3;
            const px=x+Math.cos(a)*32,py=y+Math.sin(a)*32;
            R.spr(A.sprites.white,px,py,12,4,a+Math.PI/2,R.col(ink),0.92,0);
          }
        }
        // Special bodies need not be bigger than an ordinary heavy agent.
        sprite(body,x,y,kind?49:unit.profile===1?50:41,null,1,kind===1||guard?0:angle);
        if(unit.profile)sprite(unit.profile===1?'ag8':unit.profile===2?'ag16':'ag256',
          kind?x+17:x,kind?y+14:y,kind?21:36,null,1,kind?0:angle);
        if(until)sprite('ring',x,y,55,scaled?'#7cefff':'#ffd264',0.68);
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
    const overdrive=[];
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
      if(l.kind==='overdrive'){
        // Keep the hard 58 px (or upgraded) footprint aligned with the
        // server. Batch soft bloom after all normal segments to avoid two
        // GPU flushes per ray when a late build has many emitters.
        segment(...l.start,...l.end,l.width,color,0.32);
        overdrive.push(l);
      }else{
        segment(...l.start,...l.end,aim?2:l.width,color,l.kind==='roll'?0.24:aim?0.48:l.kind==='thermal'?0.18:0.87);
        if(beam){
          segment(...l.start,...l.end,5,'#fff6ca');
          sprite('glow',...l.end,76,color,0.8);
        }
      }
    }
    if(overdrive.length){
      const pulse=0.5+0.5*Math.sin(s.tick*0.48);
      R.blend(true);
      for(const l of overdrive){
        const [x,y]=l.start,[ex,ey]=l.end,dx=ex-x,dy=ey-y;
        const length=Math.hypot(dx,dy),angle=Math.atan2(dy,dx);
        const mx=(x+ex)/2,my=(y+ey)/2;
        R.spr(A.sprites.line,mx,my,length,l.width*(2.5+0.3*pulse),angle,R.col('#ff5a37'),0.70,0);
        R.spr(A.sprites.line,mx,my,length,l.width*1.36,angle,R.col('#ffd477'),0.97,0);
        R.spr(A.sprites.line,mx,my,length,l.width*0.64,angle,R.col('#fffbea'),1,0);
        sprite('glow',x,y,l.width*2.35,'#ffd16a',0.58);
        sprite('glow',ex,ey,l.width*(2.5+0.35*pulse),'#ffc36b',0.78);
      }
      R.blend(false);
      for(const l of overdrive){
        const [ex,ey]=l.end,angle=Math.atan2(ey-l.start[1],ex-l.start[0]);
        sprite('ring',ex,ey,l.width*(0.78+0.22*pulse),'#fff4c2',0.92);
        for(let i=0;i<4;i++){
          const a=angle+i*Math.PI/2+s.tick*0.035,r=l.width*0.5;
          segment(ex+Math.cos(a)*r,ey+Math.sin(a)*r,ex+Math.cos(a)*(r+11),
            ey+Math.sin(a)*(r+11),3,'#ffe9b2',0.85);
        }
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
      if(n.experimental){
        // Experimental syringe has its own cyan energy shell, diamond
        // silhouette and luminous trace, not just a tinted ordinary sprite.
        const nx=Math.cos(n.angle),ny=Math.sin(n.angle),x=n.x,y=n.y;
        const cyan='#62deff';
        sprite('glow',x,y,48,cyan,0.9);
        segment(x-nx*37,y-ny*37,x,y,6,cyan,0.8);
        segment(x-nx*29,y-ny*29,x,y,2,'#efffff');
        sprite('pk1',x,y,30,'#a8eeff',1,n.angle);
        const diamond=[[x+nx*16,y+ny*16],[x-ny*10,y+nx*10],
          [x-nx*16,y-ny*16],[x+ny*10,y-nx*10]];
        for(let i=0;i<4;i++)segment(...diamond[i],...diamond[(i+1)%4],2.5,cyan);
      }else{
        if(n.hostile)sprite('glow',n.x,n.y,39,'#ff424d',0.95);
        sprite('pk1',n.x,n.y,28,n.hostile?'#ff737d':null,1,n.angle);
      }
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
    const map=config.map,hz=config.hz;
    trackMotion(s,hz);
    scale=Math.min(innerWidth/1050,innerHeight/860)*0.94*zoom;
    const w=innerWidth/scale,h=innerHeight/scale;
    const feedback=CombatFeedback.frame(s,me,hz);
    overview(map,s,me,w,h,feedback,hz);
    camera=[me.x-w/2,me.y-h/2];bearingReady=false;
    const [x0,y0]=camera;
    R.begin(x0,y0,w,h);
    WorldArt.paint(map,s.map_id,camera,w,h,low);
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
    for(const p of Object.values(s.pings||{})){
      if(p.until<=s.tick)continue;
      const [x,y]=p.point,dx=x-me.x,dy=y-me.y;
      const verticalMargin=dy<0?Math.min(innerHeight*.33,180):Math.min(innerHeight*.38,214);
      const edge=Math.max(Math.abs(dx)/Math.max(30,w/2-42/scale),Math.abs(dy)/Math.max(30,h/2-verticalMargin/scale));
      const fade=Math.min(1,(p.until-s.tick)/hz),ink='#8af1ff';
      const [px,py]=edge>1?bearingPoint(dx,dy,edge,28):[x,y];
      if(edge>1){
        // Small bearing cue, away from header, boss bar and lower gauges.
        sprite('arrow',px,py,29/scale,ink,fade,Math.atan2(dy,dx));
        R.number(String(p.actor),px,py+20/scale,15/scale,R.col('#c9faff'),fade);
      }else{
        sprite('worldPing',px,py-12/scale,52/scale,ink,.82*fade,0);
        R.number(String(p.actor),px,py-41/scale,16/scale,R.col('#c9faff'),fade);
      }
    }
    for(const m of s.messages||[]){
      if(!m.point||s.tick-m.tick>config.hz*6)continue;
      const [x,y]=m.point;
      sprite('ring',x,y,88+Math.sin(s.tick/8)*9,'#94ffca');
      R.number(String(m.actor),x,y-54,22,R.col('#94ffca'),1);
    }
    for(const area of s.sweeps){
      const {x,y,length,half_width,angle}=area;
      const start=area.start??area.end-10;
      const age=Math.max(0,Math.min(1,(s.tick-start)/Math.max(1,area.end-start)));
      const fade=Math.pow(1-age,0.65);
      const half=Math.asin(Math.min(1,half_width/length));
      // Instant damage, persistent fading visual trace. The broad boundary
      // is the exact authoritative cast footprint; the traveling arc is
      // only a flash within the already resolved area.
      R.sector(x,y,length,angle,2*half,R.col('#ff5f55'),0.12+0.38*fade);
      const n=low?12:24;
      const stroke=(radius,width,ink,alpha)=>{
        for(let i=0;i<n;i++){
          const a=angle-half+2*half*i/n,b=angle-half+2*half*(i+1)/n;
          segment(x+radius*Math.cos(a),y+radius*Math.sin(a),
            x+radius*Math.cos(b),y+radius*Math.sin(b),width,ink,alpha);
        }
      };
      const progress=Math.min(1,age/0.55),front=length*(0.17+0.83*progress);
      if(progress<1){
        R.sector(x,y,front,angle,2*half,R.col('#ffb097'),0.24*fade);
        stroke(front,10,'#ff765c',0.75*fade);stroke(front,4,'#fff0c8',fade);
      }
      stroke(length,7,'#ff765c',0.82*fade);
      stroke(length,3,'#fff3da',fade);
      for(const a of [angle-half,angle+half])
        segment(x,y,x+length*Math.cos(a),y+length*Math.sin(a),4,'#ffb29c',0.86*fade);
    }
    // Render all on-screen bodies and critical cues, even with thousands
    // of active enemies. Off-screen chassis/status quads do not enter the
    // WebGL batch (nor Canvas2D); the minimap still marks their positions.
    const visible=s.enemies.filter(e=>inView(e.x,e.y,e.r*(e.boss?3.4:1.85)+64,w,h));
    const dense=visible.length>160;
    const bossState=new Map((s.bosses||[]).map(b=>[b.id,b]));
    const birthClusters=dense?new Map():null;
    if(birthClusters)for(const e of s.enemies){
      if(e.boss||!Number.isFinite(e.spawn_tick)||s.tick-e.spawn_tick>=hz*.78||s.tick<e.spawn_tick)continue;
      const [x,y]=e.spawn_pos||[e.x,e.y];
      if(!inView(x,y,e.r*3+32,w,h))continue;
      const cell=Math.floor(x/96)+'/'+Math.floor(y/96);
      birthClusters.set(cell,(birthClusters.get(cell)||0)+1);
    }
    for(const e of s.enemies)spawnCue(e,s,hz,w,h,dense,low,birthClusters);
    for(const e of visible){
      const profile=enemyProfile(e),motion=enemyMotion.get(e.id);
      if(!e.boss){
        // Fine role silhouette behind the actual body; no rotating or
        // scaling the collision footprint. Keep the cheap shape at low
        // settings, and reserve continuous flourishes for readable crowds.
        const alpha=dense ? .26 : profile.role==='swarm' ? .29 : .43;
        // In a packed wave, preserve distinctive heavy/support frames but
        // let the authored ordinary body glyphs speak for themselves.
        // Every fresh arrival still gets its role-specific gate.
        if(!dense||heavyGateRoles.has(profile.role))
          sprite('enemyGate_'+profile.role,e.x,e.y,e.r*2.6+5,profile.ink,alpha);
        if(motion&&!dense&&!low){
          const len=Math.min(e.r*.85+12,8+motion.speed*.045);
          R.spr(A.sprites.line,e.x-motion.dx*(e.r+len*.3),e.y-motion.dy*(e.r+len*.3),
            len,Math.max(6,e.r*.5),motion.angle,R.col(profile.ink),0.38,0);
        }
      }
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
        const school=profile.family,accent=regalia[school];
        const teacher=bossState.get(e.id);teacherPhaseCue(e,teacher,s,hz,accent);
        const cue=TeacherCues.active(teacher,s.tick,hz)[0];
        const identicalWarning=cue&&s.threats.some(t=>t.source===e.id&&t.active===cue.at&&t.fade===t.active);
        if(cue&&cue.at-s.tick<=hz&&!identicalWarning){
          // A narrow, non-hazard source marker; never draw an invented
          // targeting cone, circle, or collision boundary.
          const y=e.y-e.r*1.9-10,x=e.x;
          const width=Math.min(48,e.r*.8+10);
          R.spr(A.sprites.white,x,y,width,5,0,R.col('#20232c'),.95,0);
          const advance=1-(cue.at-s.tick)/hz;
          R.spr(A.sprites.white,x-width*(1-advance)/2,y,width*advance,4,0,R.col(cue.color),.98,0);
          R.number(cue.seconds,x,y-10,18,R.col(cue.color),.98);
        }
        const orbit=preparing?1.31+Math.sin(s.tick*0.15)*0.08:1.23;
        const count=[3,8,4,6,12,5,10,24,9][school];
        const spin=s.tick/hz*(preparing?1.9:0.65)*(school%2?-1:1);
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
      sprite('et'+profile.index,e.x,e.y,e.r*2.25,e.spectral?'#e1bee7':undefined,e.spectral?0.68:1);
      // At swarm density, a full red bar repeated under every undamaged
      // body adds no information and hides the bodies behind it. Keep
      // every injured bar, boss bar, and independent shield/heat marker.
      if(!dense||boss||e.hp<e.max_hp){
        rect(e.x-e.r,e.y+e.r+12,e.r*2,4,'#191a1f');
        rect(e.x-e.r,e.y+e.r+12,e.r*2*e.hp/e.max_hp,4,boss?'#cfabff':'#fa787c');
      }
      if(e.protection.shield>0){
        sprite('ring',e.x,e.y,e.r*2.7,'#76e3ff',0.85);
        rect(e.x-e.r,e.y+e.r+6,e.r*2*Math.min(1,e.protection.shield/(e.art==='resistor'?26:60)),4,'#76e3ff');
      }
      const stack=s.field.resonance[e.id]?.[0];
      if(stack)R.number(String(stack),e.x,e.y-e.r-18,22,R.col('#54e4df'),1);
      if(heat)rect(e.x-e.r,e.y+e.r+18,e.r*2*Math.min(heat,100)/100,4,'#ff9134');
      if(s.field.weakened[e.id])sprite('ring',e.x,e.y,e.r*2.35,'#93ff80',0.65);
    }
    const closeWarnings=(s.threats||[]).filter(t=>s.tick<t.active&&Math.hypot(t.x-me.x,t.y-me.y)-t.r<220)
      .sort((a,b)=>a.active-b.active).slice(0,4);
    const timedWarnings=new Set(closeWarnings.map(t=>t.id));
    const density=dangerDensity(s,R.camX,R.camY,R.vw,R.vh);
    const focused=[];
    for(const t of s.threats){
      const warn=s.tick<t.active,live=!warn && s.tick<t.fade;
      const color=warn?'#ffb34e':live?'#ff4054':'#c6ccd6';
      const diameter=t.r*2,focus=timedWarnings.has(t.id);
      if(warn||live){
        const dx=t.x-me.x,dy=t.y-me.y,angle=Math.atan2(dy,dx);
        const edge=Math.max(Math.abs(dx)/(w/2-30/scale),Math.abs(dy)/(h/2-92/scale));
        const bearing=Math.min(23,Math.floor((angle+Math.PI)/Math.PI*12));
        if(edge>1){
          const [px,py]=bearingPoint(dx,dy,edge,22);
          sprite('arrow',px,py,32/scale,color,focus||live?1:Math.min(1,1.3/Math.sqrt(Math.max(1,density.bearings[bearing]))),angle);
        }
      }
      if(!inView(t.x,t.y,t.r+45,w,h))continue;
      const overlap=density.map.get(t.id);
      if(density.dense&&overlap){
        const fill=warn?Math.min(.12,.23/overlap.n):live?Math.min(.5,.42/overlap.n):Math.min(.05,.08/overlap.n);
        const outline=warn?Math.min(.8,.85/Math.sqrt(overlap.all)):live?Math.min(1,.92/Math.sqrt(overlap.n)):.28/Math.sqrt(overlap.all);
        sprite('disc',t.x,t.y,diameter*128/124,color,fill);
        sprite(warn?'dangerDash':'dangerThin',t.x,t.y,diameter*64/61,color,outline);
        if(warn)sprite('warn',t.x,t.y-44,24,color,Math.min(.9,1.2/Math.sqrt(overlap.all)));
        if(focus||live)focused.push({t,color,warn,live,focus});
      }else{
        sprite('disc',t.x,t.y,diameter*128/124,color,warn?0.12:live?0.5:0.05);
        sprite('ring',t.x,t.y,diameter*64/61,color,warn||live?1:0.22);
        if(warn){
          for(let i=0;i<12;i++){
            const a=i*Math.PI/6;
            R.spr(A.sprites.white,t.x+Math.cos(a)*(t.r-9),t.y+Math.sin(a)*(t.r-9),
              15,3,a,R.col(color),1,0);
          }
          sprite('warn',t.x,t.y-44,32,color);
          if(focus)focused.push({t,color,warn,live,focus});
        }
      }
    }
    // Draw imminent and actually active shapes after the full normalized
    // batch so overlapping distant warnings cannot obscure urgency.
    for(const {t,color,warn,live,focus} of focused){
      if(density.dense){
        sprite(warn?'dangerDash':'dangerThin',t.x,t.y,t.r*2*64/61,color,.96);
        if(warn)sprite('warn',t.x,t.y-44,32,color,1);
      }
      if(warn&&focus){
        const seconds=(Math.max(1,Math.ceil((t.active-s.tick)*10/hz))/10).toFixed(1);
        R.number(seconds,t.x,t.y-70,24,R.col('#fff1d3'),1);
      }
    }
    for(const p of s.players){
      const fade=p.hp<=0?0.28:p.online?1:0.55;
      if(p.protection.shield>0||p.protection.immune_until>s.tick)sprite('ring',p.x,p.y,62,'#89e0ff',0.85);
      if(p.stats?.marked_until>s.tick)sprite('ring',p.x,p.y,78,'#ffb360',0.8);
      if(p.stats?.vulnerable_until>s.tick)sprite('warn',p.x,p.y-40,25,'#ff827d',0.86);
      if(p.dash_ticks)sprite('glow',p.x,p.y,89,colors[p.class],0.7);
      if(p.class===4&&p.hp>0&&p.kit.active>s.tick){
        // Active compiler corona is visible even if the ray is blocked
        // before it can form a segment.
        sprite('glow',p.x,p.y,108,'#ffaf55',0.75);
        sprite('ring',p.x,p.y,82+5*Math.sin(s.tick*0.48),'#ffc96b',0.92);
        for(let i=0;i<3;i++){
          const a=p.angle+s.tick*0.045+i*2*Math.PI/3;
          R.spr(A.sprites.white,p.x+Math.cos(a)*42,p.y+Math.sin(a)*42,15,4,a,R.col('#fff3bc'),0.95,0);
        }
      }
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
        if(p.agent_rescue?.medical_ticks!=null){
          rect(p.x-25,p.y+41,50,4,'#283645');
          rect(p.x-25,p.y+41,50*agentRescueFraction(p),4,'#91d9ff');
        }
        if(p.agent_rescue?.manual_at!=null&&p.agent_rescue.manual_at<=s.tick)
          sprite('ring',p.x,p.y,74,'#dbc3ff',.85);
      }
    }
    // A personal agent naturally escorts its owner within 30–68 px and
    // can overlap the player silhouette. Preserve the true body position
    // (and collision geometry), but put a compact tethered badge above
    // that overlapping agent after player paint. Only one badge per kind
    // and overlapped player, so mass creation does not flood the screen.
    const overlapped=new Set();
    for(const unit of s.field.units){
      const kind=unit.agent_kind;
      if(unit.turret||!kind||unit.hp<=0)continue;
      const player=s.players.find(p=>p.hp>0&&Math.hypot(unit.x-p.x,unit.y-p.y)<46);
      if(!player)continue;
      const key=player.id+':'+kind;
      if(overlapped.has(key))continue;
      overlapped.add(key);
      const ox=kind===1?-20:kind===5?20:kind===4?0:-35,oy=kind===4?-69:-53;
      const x=player.x+ox,y=player.y+oy,ink=agentInk(kind);
      segment(unit.x,unit.y-8,x,y+12,1.8,ink,0.65);
      sprite('disc',x,y,34,'#172337',0.95);
      sprite(agentArt(kind),x,y,31,null,1,0);
    }
    let localHostile=0;
    const bulletStyles=projectileCrowd(s,me);
    for(let i=0;i<s.bullets.length;i++){
      const b=s.bullets[i];
      if(b.kind==='hostile'){
        if(!dense&&localHostile<12&&(b.x-me.x)**2+(b.y-me.y)**2<90**2)localHostile++;
        const halo=bulletStyles?.[i]??1;
        // White outer glints are the main source of stacked glare; retain
        // a strong red core plus the same visible edge for each shot.
        const body=halo===1?1:.82+.18*halo;
        sprite('disc',b.x,b.y,b.r*2,'#ff365a',body);sprite('ring',b.x,b.y,b.r*2.6,'#fff0ee',halo);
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
      if(ev.kind==='teacher_defeat'){
        // Gold shards and two rings signal a real defeat distinct from a
        // harmful blast. Coordinates and event tick are authoritative.
        const age=(s.tick-ev.tick)/(hz*.5);
        if(age>=0&&age<1&&inView(ev.x,ev.y,220,w,h)){
          const f=1-age,r=55+age*145;
          sprite('glow',ev.x,ev.y,r*2.7,'#ffe1a0',0.62*f);
          sprite('enemyGate_boss',ev.x,ev.y,r*2,'#fff0bd',0.8*f,age);
          sprite('ring',ev.x,ev.y,r*2,'#fff4ca',0.9*f);
        }
        continue;
      }
      const progress=(s.tick-ev.tick)/(config.hz*0.45);
      if(progress<0.7 && ev.kind==='blast'){
        sprite('ring',ev.x,ev.y,ev.amount*128/61,'#ffb375',0.7-progress);
        sprite('disc',ev.x,ev.y,ev.amount*128/62,'#ff9742',(0.7-progress)*0.27);
      }
    }
    // A near-continuous beam deals many genuine ticks of damage. Show the
    // sum within the same recent server-event window, not dozens of
    // colliding digits; teammate/NPC damage remains visible as a soft rim.
    const numberMode=CombatFeedback.mode();
    const ink={own:'#ffedb0',other:'#b6c7de',player:'#ff796f',friendlyPlayer:'#f9a2ef',
      ally:'#d99cf7',objective:'#ff8b6f',friendlyObjective:'#f9a2ef',heal:'#93f5ad',unit:'#ffb58e'};
    for(const g of feedback.hits){
      const age=(s.tick-g.tick)/(hz*.45),fade=1-age;
      const isObjective=g.kind==='objective'||g.kind==='friendlyObjective';
      if(!inView(g.x,g.y,isObjective?180:100,w,h))continue;
      const color=ink[g.kind],own=g.kind==='own',other=g.kind==='other';
      const personal=(g.kind==='player'||g.kind==='friendlyPlayer')&&g.id===me.id;
      const strong=own||personal||isObjective;
      if(!other||!feedback.mixed.has(g.id)){
        const radius=isObjective?62+age*42:own?24+age*30:personal?37+age*35:20+age*24;
        sprite('ring',g.x,g.y,radius*2,color,(strong?.72:other?.24:.43)*fade);
        if(strong&&!low)sprite('glow',g.x,g.y,radius*2.3,color,.16*fade);
      }
      // One precise number per source group. Other players' numbers are
      // optional; receipt, healing, and damage to objectives stay visible
      // in the default personal mode. Zero/blocked attacks never display.
      if(numberMode!=='off'&&(numberMode==='all'||!other)){
        const delta=(g.kind==='other'&&feedback.mixed.has(g.id)?30:0);
        const y=g.y-(isObjective?82:own?27:39)-delta-age*23;
        const size=strong?21:17;
        R.number(CombatFeedback.amount(g.amount),g.x,y,color===ink.other?16:size,R.col(color),fade);
      }
    }
    for(const k of feedback.kills){
      const age=(s.tick-k.tick)/(hz*.45),fade=1-age;
      if(!inView(k.x,k.y,90,w,h))continue;
      // A small four-point collapse rather than another explosion. Boss
      // defeats have their own regalia and are explicitly excluded.
      const radius=12+age*25,color=k.mine?'#fff0b4':'#b8c6db';
      const alpha=(k.mine?.94:.55)*fade;
      for(let i=0;i<4;i++){
        const a=Math.PI/4+i*Math.PI/2,x=Math.cos(a),y=Math.sin(a);
        segment(k.x+x*radius,k.y+y*radius,k.x+x*(radius+9),k.y+y*(radius+9),2.5,color,alpha);
      }
      if(k.mine&&!low)sprite('glow',k.x,k.y,45,color,.3*fade);
    }
    // Already-visible warning coverage, separate from actual damage.
    // The marker does not claim that a moving or interruptible zone will hit.
    for(const risk of s.objective_risks||[]){
      if(risk.at<=s.tick)continue;
      const o=s.objectives.find(o=>o.id===risk.target&&o.critical&&o.hp>0);if(!o)continue;
      const dx=o.x-me.x,dy=o.y-me.y;
      const edge=Math.max(Math.abs(dx)/Math.max(32,w/2-62/scale),Math.abs(dy)/Math.max(32,h/2-160/scale));
      const [x,y]=edge>1?bearingPoint(dx,dy,edge,feedback.objectives.has(o.id)?65:49):[o.x,o.y];
      const color='#ffd166',r=edge>1?23/scale:o.r+25;
      const seconds=(Math.ceil((risk.at-s.tick)*10/hz)/10).toFixed(1);
      const triangle=(cx,cy,radius)=>{
        for(let i=0;i<3;i++){
          const a=-Math.PI/2+i*Math.PI*2/3,b=a+Math.PI*2/3;
          segment(cx+radius*Math.cos(a),cy+radius*Math.sin(a),cx+radius*Math.cos(b),cy+radius*Math.sin(b),2.5/scale,color,.95);
        }
      };
      if(edge>1){
        triangle(x,y,r);
        R.number(seconds,x,y-r-16/scale,15/scale,R.col(color),1);
        sprite('arrow',x,y,20/scale,color,.95,Math.atan2(dy,dx));
      }else{
        // Three perimeter ticks never cross the objective silhouette. The
        // badge sits to its side, avoiding the centered zone countdown.
        for(let i=0;i<3;i++){
          const a=Math.PI/2+i*Math.PI*2/3,px=x+r*Math.cos(a),py=y+r*Math.sin(a);
          const tx=10/scale*Math.sin(a),ty=-10/scale*Math.cos(a);
          segment(px-tx,py-ty,px+tx,py+ty,3/scale,color,.95);
        }
        const bx=x+r*.85,by=y-r*.85;
        triangle(bx,by,9/scale);
        R.number(seconds,bx+27/scale,by,15/scale,R.col(color),1);
      }
    }
    // Recent critical objective damage has an unmistakable bearing cue,
    // even when the team is fighting in another room. A square is hostile
    // pressure; a violet diamond is friendly damage, not a new hazard.
    for(const o of s.objectives){
      const hit=feedback.objectives.get(o.id);if(!hit||!o.critical)continue;
      const dx=o.x-me.x,dy=o.y-me.y,fade=1-(s.tick-hit.tick)/(hz*.45);
      const edge=Math.max(Math.abs(dx)/Math.max(32,w/2-48/scale),Math.abs(dy)/Math.max(32,h/2-150/scale));
      const [x,y]=edge>1?bearingPoint(dx,dy,edge,30):[o.x,o.y];
      for(const [active,color,rotation] of [[hit.hostile>0,'#ff846d',0],[hit.friendly>0,'#f9a2ef',Math.PI/4]]){
        if(!active)continue;
        const r=edge>1?17/scale:o.r+21;
        for(let i=0;i<4;i++){
          const a=rotation+Math.PI/4+i*Math.PI/2,b=a+Math.PI/2;
          segment(x+r*Math.SQRT2*Math.cos(a),y+r*Math.SQRT2*Math.sin(a),x+r*Math.SQRT2*Math.cos(b),y+r*Math.SQRT2*Math.sin(b),3/scale,color,.92*fade);
        }
        if(edge>1)sprite('arrow',x,y,25/scale,color,fade,Math.atan2(dy,dx));
      }
    }
    if(me.hp>0&&(dense||localHostile>=12))
      sprite('selfFocus',me.x,me.y,Math.max(72/scale,72),null,.98);
    R.flush();
  }
  return {init,paint,names,colors,rescueFraction,agentRescueFraction,get frameInterval(){return frameInterval;},get zoom(){return zoom;},get scale(){return scale||1;}};
})();
