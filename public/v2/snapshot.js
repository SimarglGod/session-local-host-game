'use strict';
// A full frame is also the recovery path after a skipped watch update.
function restoreSnapshot(base,patch,hz){
  if(patch.op==='full')return patch;
  if(!base || patch.session!==base.session || patch.base_id!==base.snapshot_id ||
     patch.tick<=base.tick || patch.tick-base.tick>4)return null;
  const {moving,gone,base_id,...next}=patch;
  const byId=new Map(base.enemies.map(e=>[e.id,e]));
  const enemies=[];
  for(const [id,x,y,hp,shield,immune_until] of moving){
    const enemy=byId.get(id);
    if(!enemy)return null;
    enemies.push({...enemy,x,y,hp,protection:{shield,immune_until}});
  }
  enemies.push(...patch.enemies);
  const removed=new Set(gone);
  const changed=new Map(patch.bullets.map(b=>[b.id,b]));
  const bullets=[];
  // Match Rust f32 addition for every elapsed tick. No hit or expiry decisions here.
  const f=Math.fround;
  for(const b of base.bullets){
    if(removed.has(b.id))continue;
    if(changed.has(b.id)){
      bullets.push(changed.get(b.id));
      changed.delete(b.id);
      continue;
    }
    let x=f(b.x),y=f(b.y);
    for(let i=base.tick;i<patch.tick;i++){
      x=f(x+f(f(b.vx)/hz));y=f(y+f(f(b.vy)/hz));
    }
    bullets.push({...b,x,y});
  }
  bullets.push(...changed.values());
  // The server appends stationary echoes. Their end tick is authoritative.
  const echoes=base.field.echoes.filter(e=>e.end>patch.tick).concat(patch.field.echoes);
  const events=base.events.filter(e=>patch.tick-e.tick<=hz/2).concat(patch.events);
  return {...base,...next,op:'full',field:{...patch.field,echoes},enemies,bullets,events};
}
if(typeof module!=='undefined')module.exports=restoreSnapshot;
