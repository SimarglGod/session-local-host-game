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
// Column order and offsets match stream::bursts. Decode after LZ4.
function decodeSnapshot(data,decoder){
  // Event rows are the exact authoritative journal tail, not inferred effects.
  if(data[0]===14){
    if(data.length<6)throw Error('short event header');
    const n=new DataView(data.buffer,data.byteOffset,data.byteLength).getUint32(1,true),
      codes=5+32*n,end=codes+n;
    if(n<32||end>=data.length||![11,12,13,10,7,9,8,6,5,123].includes(data[end]))
      throw Error('bad event count');
    const msg=decodeSnapshot(data.subarray(end),decoder),kinds=msg.event_kinds;
    if(!['full','delta'].includes(msg.op)||!Array.isArray(msg.events)||msg.events.length||
       !Array.isArray(kinds)||!kinds.length||kinds.length>256||kinds.some(k=>typeof k!=='string'||!k.length)||
       new Set(kinds).size!==kinds.length)throw Error('missing event table');
    const scratch=new DataView(new ArrayBuffer(4)),events=new Array(n);
    let previous=-1;
    for(let i=0;i<n;i++){
      const u=j=>{const p=5+4*j*n+i;return (data[p]|data[p+n]<<8|data[p+2*n]<<16|data[p+3*n]<<24)>>>0;};
      const f=j=>{scratch.setUint32(0,u(j),true);return scratch.getFloat32(0,true);};
      const id=u(0)+u(1)*4294967296,tick=u(2),actor=u(3),target=u(4),x=f(5),y=f(6),amount=f(7),kind=kinds[data[codes+i]];
      if(!Number.isSafeInteger(id)||id<=previous||kind===undefined||![x,y,amount].every(Number.isFinite))
        throw Error('bad event row');
      events[i]={id,tick,kind,actor,target,x,y,amount};previous=id;
    }
    msg.events=events;delete msg.event_kinds;return msg;
  }
  // Tag 11 is outermost and preserves every line's f32 geometry, exact
  // tick, kind and order. A missing/duplicate dictionary is invalid.
  if(data[0]===11){
    if(data.length<6)throw Error('short line header');
    const view=new DataView(data.buffer,data.byteOffset,data.byteLength);
    const count=view.getUint32(1,true),stride=4*count,kindStart=5+6*stride,end=kindStart+count;
    if(!count||end>=data.length||![12,13,10,7,9,8,6,5,123].includes(data[end]))throw Error('bad line count');
    const msg=decodeSnapshot(data.subarray(end),decoder),kinds=msg.field?.line_kinds;
    if(!['full','delta'].includes(msg.op)||!Array.isArray(msg.field?.lines)||msg.field.lines.length||
       !Array.isArray(kinds)||!kinds.length||kinds.length>256||kinds.some(k=>typeof k!=='string'||!k.length)||
       new Set(kinds).size!==kinds.length)throw Error('missing line table');
    const lines=new Array(count);
    for(let i=0;i<count;i++){
      const p=5+4*i,ax=view.getFloat32(p,true),ay=view.getFloat32(p+stride,true),
        bx=view.getFloat32(p+2*stride,true),by=view.getFloat32(p+3*stride,true),
        width=view.getFloat32(p+4*stride,true),until=view.getUint32(p+5*stride,true),
        kind=kinds[data[kindStart+i]];
      if(kind===undefined||![ax,ay,bx,by,width].every(Number.isFinite))throw Error('bad line row');
      lines[i]={start:[ax,ay],end:[bx,by],width,kind,until};
    }
    msg.field.lines=lines;delete msg.field.line_kinds;return msg;
  }
  // Tag 12 carries the complete public EnemyView, including spawn origin
  // and protection. No inferred positions, HP, flags or hidden profile data.
  if(data[0]===12){
    if(data.length<6)throw Error('short enemy header');
    const view=new DataView(data.buffer,data.byteOffset,data.byteLength),
      n=view.getUint32(1,true),stride=4*n,codes=5+11*stride,end=codes+2*n;
    if(!n||end>=data.length||![13,10,7,9,8,6,5,123].includes(data[end]))throw Error('bad enemy count');
    const msg=decodeSnapshot(data.subarray(end),decoder),arts=msg.enemy_arts;
    if(!['full','delta'].includes(msg.op)||!Array.isArray(msg.enemies)||msg.enemies.length||
       !Array.isArray(arts)||!arts.length||arts.length>256||arts.some(a=>typeof a!=='string'||!a.length)||
       new Set(arts).size!==arts.length)throw Error('missing enemy table');
    const enemies=new Array(n);let previous=-1;
    for(let i=0;i<n;i++){
      const p=5+4*i,f=j=>view.getFloat32(p+j*stride,true),u=j=>view.getUint32(p+j*stride,true),
        id=u(0),x=f(1),y=f(2),r=f(3),hp=f(4),max_hp=f(5),shield=f(6),immune_until=u(7),
        spawn_tick=u(8),spawn_pos=[f(9),f(10)],art=arts[data[codes+i]],flags=data[codes+n+i];
      if(id<=previous||art===undefined||flags>7||![x,y,r,hp,max_hp,shield,...spawn_pos].every(Number.isFinite))
        throw Error('bad enemy row');
      const enemy={id,x,y,r,hp,max_hp,protection:{shield,immune_until},boss:!!(flags&1),
        elite:!!(flags&2),art,spawn_tick,spawn_pos};
      if(flags&4)enemy.spectral=true;
      enemies[i]=enemy;previous=id;
    }
    msg.enemies=enemies;delete msg.enemy_arts;return msg;
  }
  // Tag 13 uses XOR at the exact acknowledged base, not prediction. The
  // byte planes are unpacked during restore only after base validation.
  if(data[0]===13){
    if(data.length<6)throw Error('short XOR header');
    const n=new DataView(data.buffer,data.byteOffset,data.byteLength).getUint32(1,true),end=5+24*n;
    if(!n||end>=data.length||![7,6,5,123].includes(data[end]))throw Error('bad XOR count');
    const msg=decodeSnapshot(data.subarray(end),decoder);
    if(msg.op!=='delta'||!Array.isArray(msg.moving)||msg.moving.length||msg.moving_xor!==undefined)
      throw Error('missing XOR moving field');
    msg.moving_xor={n,bytes:data.subarray(5,end)};
    return msg;
  }
  // Tag 10 is an exact little-endian moving enemy table followed by any
  // previously negotiated delta format. The nested JSON must not duplicate rows.
  if(data[0]===10){
    if(data.length<6)throw Error('short moving header');
    const view=new DataView(data.buffer,data.byteOffset,data.byteLength);
    const count=view.getUint32(1,true),stride=4*count,end=5+6*stride;
    if(!count||end>=data.length||![7,6,5,123].includes(data[end]))throw Error('bad moving count');
    const msg=decodeSnapshot(data.subarray(end),decoder);
    if(msg.op!=='delta'||!Array.isArray(msg.moving)||msg.moving.length)throw Error('missing moving field');
    const moving=new Array(count);let previous=-1;
    for(let i=0;i<count;i++){
      const p=5+4*i,id=view.getUint32(p,true),x=view.getFloat32(p+stride,true),
        y=view.getFloat32(p+2*stride,true),hp=view.getFloat32(p+3*stride,true),
        shield=view.getFloat32(p+4*stride,true),immune=view.getUint32(p+5*stride,true);
      if(id<=previous||![x,y,hp,shield].every(Number.isFinite))throw Error('bad moving row');
      moving[i]=[id,x,y,hp,shield,immune];previous=id;
    }
    msg.moving=moving;return msg;
  }
  // Tag 7 wraps four exact aftershock columns, then an ordinary full or
  // delta packet. Never infer lifetimes, IDs, positions or event order.
  if(data[0]===7){
    if(data.length<6)throw Error('short aftershock header');
    const view=new DataView(data.buffer,data.byteOffset,data.byteLength);
    const count=view.getUint32(1,true),stride=4*count,end=5+4*stride;
    if(!count||end>=data.length||![9,8,6,5,123].includes(data[end]))throw Error('bad aftershock count');
    const msg=decodeSnapshot(data.subarray(end),decoder);
    if(!['full','delta'].includes(msg.op)||!Array.isArray(msg.field?.aftershocks)||msg.field.aftershocks.length)
      throw Error('missing aftershock field');
    const fields=new Array(count);
    for(let i=0;i<count;i++){
      const p=5+4*i,x=view.getFloat32(p,true),y=view.getFloat32(p+stride,true);
      if(!Number.isFinite(x)||!Number.isFinite(y))throw Error('bad aftershock position');
      fields[i]={pos:[x,y],source:view.getUint32(p+2*stride,true),end:view.getUint32(p+3*stride,true)};
    }
    msg.field.aftershocks=fields;
    return msg;
  }
  // Tag 9 carries all visible front rows, never inherited or predicted.
  // Optional outer tag 7 and inner tag 8 have independently negotiated flags.
  if(data[0]===9){
    if(data.length<6)throw Error('short full front header');
    const view=new DataView(data.buffer,data.byteOffset,data.byteLength);
    const count=view.getUint32(1,true),stride=4*count,end=5+3*stride;
    if(!count||end>=data.length||(data[end]!==8&&data[end]!==123))throw Error('bad full front count');
    const msg=decodeSnapshot(data.subarray(end),decoder),table=msg.field?.front_table;
    if(msg.op!=='full'||!table||table.rows!==undefined||!Array.isArray(table.paths)||
       !Array.isArray(table.sizes)||!Array.isArray(msg.field.fronts)||msg.field.fronts.length)
      throw Error('missing full front table');
    const fronts=new Array(count);
    for(let i=0;i<count;i++){
      const p=5+4*i,path=table.paths[view.getUint32(p,true)],size=table.sizes[view.getUint32(p+stride,true)];
      if(!Array.isArray(path)||path.length!==5||!Array.isArray(path[3])||path[3].length!==2||
         !Array.isArray(size)||size.length!==2)throw Error('bad full front row');
      const [id,owner,circle,origin,angle]=path;
      fronts[i]={start:view.getUint32(p+2*stride,true),circle,id,owner,origin,angle,d:size[0],width:size[1]};
    }
    msg.field.fronts=fronts;delete msg.field.front_table;
    return msg;
  }
  const frontRows=data[0]===6,fullShots=data[0]===8;
  if(data[0]!==5&&!frontRows&&!fullShots)return JSON.parse(decoder.decode(data));
  const header=frontRows?9:5;
  if(data.length<=header)throw Error('short shot header');
  const view=new DataView(data.buffer,data.byteOffset,data.byteLength);
  const n=view.getUint32(1,true),stride=4*n,shotEnd=header+5*stride;
  const rows=frontRows?view.getUint32(5,true):0,rowStride=4*rows,end=shotEnd+3*rowStride;
  if((!frontRows&&!n)||(frontRows&&!rows)||end>=data.length)throw Error('bad shot count');
  const msg=JSON.parse(decoder.decode(data.subarray(end)));
  if(msg.op!==(fullShots?'full':'delta')||(n&&!Array.isArray(msg.bursts)))throw Error('missing shot groups');
  if(fullShots&&(!Array.isArray(msg.bullets)||msg.bullets.length))throw Error('unexpected full bullets');
  if(fullShots){
    // Full snapshots are authoritative. Reconstruct in append order,
    // with no extrapolation or inferred expiry, and discard transport metadata.
    const bullets=new Array(n);
    let at=0,previous=-1;
    for(const g of msg.bursts){
      if(!Number.isSafeInteger(g.count)||g.count<=0||at+g.count>n||
         !Number.isSafeInteger(g.owner)||typeof g.kind!=='string'||
         !Number.isSafeInteger(g.expires)||!Number.isFinite(g.r)||g.r<=0)throw Error('bad full shot group');
      const {owner,kind,expires,r}=g;
      for(let k=0;k<g.count;k++,at++){
        const p=header+4*at,id=view.getUint32(p,true),x=view.getFloat32(p+stride,true),
          y=view.getFloat32(p+2*stride,true),vx=view.getFloat32(p+3*stride,true),vy=view.getFloat32(p+4*stride,true);
        if(id<=previous||![x,y,vx,vy].every(Number.isFinite))throw Error('bad full shot');
        previous=id;
        bullets[at]={id,owner,kind,expires,r,x,y,vx,vy};
      }
    }
    if(at!==n)throw Error('incomplete shot groups');
    msg.bullets=bullets;delete msg.bursts;
    return msg;
  }
  let i=0;
  for(const g of msg.bursts||[]){
    if(!Number.isSafeInteger(g.count)||g.count<=0||i+g.count>n)throw Error('bad shot group');
    g.shots=new Array(g.count);
    for(let k=0;k<g.count;k++,i++){
      const p=header+4*i;
      g.shots[k]=[view.getUint32(p,true),view.getFloat32(p+stride,true),view.getFloat32(p+2*stride,true),
        view.getFloat32(p+3*stride,true),view.getFloat32(p+4*stride,true)];
    }
  }
  if(i!==n)throw Error('incomplete shot groups');
  if(frontRows){
    const table=msg.field?.front_table;
    if(!table||table.rows!==undefined||!Array.isArray(table.paths)||!Array.isArray(table.sizes))
      throw Error('missing binary front table');
    table.rows=new Array(rows);
    for(let j=0;j<rows;j++){
      const p=shotEnd+4*j,path=view.getUint32(p,true),size=view.getUint32(p+rowStride,true);
      if(path>=table.paths.length||size>=table.sizes.length)throw Error('bad front row');
      table.rows[j]=[path,size,view.getUint32(p+2*rowStride,true)];
    }
  }
  return msg;
}
// A full frame is also the recovery path after a skipped watch update.
function restoreSnapshot(base,patch,hz){
  if(patch.op==='full')return patch;
  if(!base || patch.session!==base.session || patch.base_id!==base.snapshot_id ||
     patch.tick<=base.tick || patch.tick-base.tick>4)return null;
  const {moving,moving_xor,gone,base_id,growth,bursts,spectral_ids,...next}=patch;
  const {front_table:table,shape_runs:runs,...field}=patch.field;
  if(runs){
    if(!Array.isArray(runs)||!Array.isArray(field.shapes)||field.shapes.length)return null;
    field.shapes=[];
    for(const {center,r,cancel,xy} of runs){
      if(!Array.isArray(xy)||xy.length%2||!(r>0)||
          (center!==null&&(!Array.isArray(center)||center.length!==2)))return null;
      const orb=center===null;
      for(let i=0;i<xy.length;i+=2){
        const b=[xy[i],xy[i+1]];
        field.shapes.push({a:orb?b:center,b,r,orb,cancel});
      }
    }
  }
  if(field.rings?.some(r=>r.group&&!r.others)){
    const frozen=new Map();
    for(const ring of base.field.rings||[]){
      if(ring.group&&ring.others)frozen.set(ring.group.join('/'),ring.others);
    }
    field.rings=field.rings.slice();
    for(let i=0;i<field.rings.length;i++){
      const ring=field.rings[i];
      if(!ring.group||ring.others)continue;
      const others=frozen.get(ring.group.join('/'));
      if(!others)return null;
      field.rings[i]={...ring,others};
    }
  }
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
  if(spectral_ids!==undefined&&(!Array.isArray(spectral_ids)||spectral_ids.some(id=>!Number.isSafeInteger(id))))return null;
  const spectral=spectral_ids===undefined?null:new Set(spectral_ids);
  const enemies=[];
  let rows=moving;
  if(moving_xor){
    const {n,bytes}=moving_xor;
    if(moving.length||!(bytes instanceof Uint8Array)||!Number.isSafeInteger(n)||n<=0||bytes.length!==24*n)return null;
    const bits=new DataView(new ArrayBuffer(4)),f=(value,xor)=>{
      bits.setFloat32(0,value,true);
      bits.setUint32(0,(bits.getUint32(0,true)^xor)>>>0,true);
      return bits.getFloat32(0,true);
    },word=(i,j)=>{
      const a=4*j*n+i;
      return (bytes[a]|bytes[a+n]<<8|bytes[a+2*n]<<16|bytes[a+3*n]<<24)>>>0;
    };
    rows=new Array(n);let previous=-1;
    for(let i=0;i<n;i++){
      const id=word(i,0),e=byId.get(id);
      if(!e||id<=previous)return null;
      const x=f(e.x,word(i,1)),y=f(e.y,word(i,2)),hp=f(e.hp,word(i,3)),
        shield=f(e.protection.shield,word(i,4)),immune_until=(e.protection.immune_until^word(i,5))>>>0;
      if(![x,y,hp,shield].every(Number.isFinite))return null;
      rows[i]=[id,x,y,hp,shield,immune_until];previous=id;
    }
  }
  for(const [id,x,y,hp,shield,immune_until] of rows){
    const enemy=byId.get(id);
    if(!enemy)return null;
    const row={...enemy,x,y,hp,protection:{shield,immune_until}};
    if(spectral){if(spectral.has(id))row.spectral=true;else delete row.spectral;}
    enemies.push(row);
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
  const restored={...base,...next,op:'full',field:{...field,echoes,aftershocks},enemies,bullets,events};
  // Risks describe the current frame, never an inherited announcement. An
  // omitted field means no overlapping warnings, including an old server.
  if(!Object.hasOwn(patch,'objective_risks'))delete restored.objective_risks;
  return restored;
}
if(typeof module!=='undefined')module.exports=Object.assign(restoreSnapshot,{snapshotBytes,decodeSnapshot});
