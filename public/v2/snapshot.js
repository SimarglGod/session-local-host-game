'use strict';
// Negotiated server-to-client LZ4 blocks. Offsets may refer to bytes
// produced in the same match, so a plain slice copy would lose repetitions.
function snapshotBytes(buffer){
  const src=buffer instanceof Uint8Array?buffer:new Uint8Array(buffer);
  if(src[0]!==4)return src;
  if(src.length<6)throw Error('short block');
  const size=new DataView(src.buffer,src.byteOffset,src.length).getUint32(1,true);
  if(!size||size>64*1024*1024)throw Error('bad block size');
  const dst=new Uint8Array(size);
  let i=5,j=0;
  function length(n){
    if(n===15){
      let extra;
      do{
        if(i>=src.length)throw Error('missing length');
        extra=src[i++]; n+=extra;
      }while(extra===255);
    }
    return n;
  }
  while(i<src.length){
    const token=src[i++],raw=length(token>>4);
    if(i+raw>src.length||j+raw>size)throw Error('bad literal');
    if(raw<32){for(let k=0;k<raw;k++)dst[j++]=src[i++];}
    else{dst.set(src.subarray(i,i+raw),j);i+=raw;j+=raw;}
    if(i===src.length)break;
    if(i+2>src.length)throw Error('missing offset');
    const off=src[i++]|(src[i++]<<8),n=length(token&15)+4;
    if(!off||off>j||j+n>size)throw Error('bad match');
    for(let k=0;k<n;k++){dst[j]=dst[j-off];j++;}
  }
  if(j!==size)throw Error('short output');
  return dst;
}
// A full frame is also the recovery path after a skipped watch update.
function restoreSnapshot(base,patch,hz){
  if(patch.op==='full')return patch;
  if(!base || patch.session!==base.session || patch.base_id!==base.snapshot_id ||
     patch.tick<=base.tick || patch.tick-base.tick>4)return null;
  const {moving,gone,base_id,growth,bursts,...next}=patch;
  const {front_table:table,...field}=patch.field;
  if(table){
    if(!Array.isArray(table.rows)||!Array.isArray(table.paths)||!Array.isArray(table.sizes)||
       !Array.isArray(field.fronts)||field.fronts.length)return null;
    const fronts=[];
    for(const row of table.rows){
      if(!Array.isArray(row)||row.length!==3||!row.every(Number.isSafeInteger))return null;
      const path=table.paths[row[0]], size=table.sizes[row[1]];
      if(!Array.isArray(path)||path.length!==5||!Array.isArray(path[3])||path[3].length!==2||
         !Array.isArray(size)||size.length!==2)return null;
      const [id,owner,circle,origin,angle]=path;
      fronts.push({start:row[2],circle,id,owner,origin,angle,d:size[0],width:size[1]});
    }
    field.fronts=fronts;
  }
  const byId=new Map(base.enemies.map(e=>[e.id,e]));
  const enemies=[];
  for(const [id,x,y,hp,shield,immune_until] of moving){
    const enemy=byId.get(id);
    if(!enemy)return null;
    enemies.push({...enemy,x,y,hp,protection:{shield,immune_until}});
  }
  enemies.push(...patch.enemies);
  if(growth?.length){
    const indexed=new Map(enemies.map(e=>[e.id,e]));
    for(const [id,max_hp,r] of growth){
      const e=indexed.get(id);
      if(!e)return null;
      e.max_hp=max_hp;e.r=r;
    }
  }
  const removed=new Set(gone);
  const changed=new Map(patch.bullets.map(b=>[b.id,b]));
  if(bursts){
    if(!Array.isArray(bursts)||changed.size)return null;
    for(const g of bursts){
      if(!g||!Array.isArray(g.shots)||!Number.isSafeInteger(g.owner)||typeof g.kind!=='string'||
         !Number.isSafeInteger(g.expires)||!Number.isFinite(g.r))return null;
      const {owner,kind,expires,r}=g;
      for(const row of g.shots){
        if(!Array.isArray(row)||row.length!==5||!Number.isSafeInteger(row[0])||
           !row.every(Number.isFinite)||changed.has(row[0]))return null;
        const [id,x,y,vx,vy]=row;
        changed.set(id,{id,owner,kind,expires,r,x,y,vx,vy});
      }
    }
  }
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
  for(const shot of changed.values())bullets.push(shot);
  // The server appends stationary echoes. Their end tick is authoritative.
  const echoes=base.field.echoes.filter(e=>e.end>patch.tick).concat(patch.field.echoes);
  const aftershocks=base.field.aftershocks.filter(a=>a.end>patch.tick).concat(patch.field.aftershocks);
  const events=base.events.filter(e=>patch.tick-e.tick<=hz/2).concat(patch.events);
  return {...base,...next,op:'full',field:{...field,echoes,aftershocks},enemies,bullets,events};
}
if(typeof module!=='undefined')module.exports=Object.assign(restoreSnapshot,{snapshotBytes});
