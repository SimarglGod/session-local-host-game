// Actual network protocol, ordinary easy campaign, no lab/grants/HP edits.
// This is a deterministic client controller witness, not a human playtest.
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { resolve, dirname } = require('node:path');
const fs = require('node:fs');
const {createHash} = require('node:crypto');
const assert = require('node:assert/strict');
const restoreSnapshot = require('../public/v2/snapshot.js');
const { snapshotBytes, decodeSnapshot } = restoreSnapshot;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const out = process.env.SESSION_QA_OUTPUT || 'tests/_browser/beta4-economy-live.json';
const exe = resolve(process.argv[2]);
const cwd = process.argv[3] || process.cwd();

(async()=>{
  const server = spawn(exe, ['127.0.0.1:0'], {cwd, windowsHide:true});
  let socket, state, config, seq=0;
  const errors=[], income=[], breaks=[];
  const me=()=>state.players.find(p=>p.id===config.id);
  const until=async (test, timeout=15000, note='state')=>{
    const deadline=Date.now()+timeout;
    while(Date.now()<deadline) {
      if (state && config && test()) return;
      if(errors.length) throw Error(JSON.stringify(errors));
      await sleep(15);
    }
    throw Error(note+' timeout: '+JSON.stringify({wave:state?.wave,phase:state?.phase,tick:state?.tick,
      remaining:state?.run?.remaining,player:state?.players?.[0],enemies:state?.enemies?.slice(0,3)}));
  };
  const send=(op, data={}, session=state.session)=>socket.send(Buffer.from(JSON.stringify({session,command:{op,...data}})));
  const input=(dx=0,dy=0,angle=0,cursor=0,fire=false,secondary=false,shift=false)=>send('input',{
    seq:++seq,dx,dy,angle,cursor,fire,reload:false,interact:false,secondary,shift
  });
  const open=async (url, token=null)=>{
    socket=new WebSocket(new URL('/ws',url).href.replace('http:','ws:'));
    socket.binaryType='arraybuffer';
    let welcome=false;
    socket.onmessage=ev=>{
      try{
        const p=decodeSnapshot(snapshotBytes(ev.data),new TextDecoder());
        if(p.op==='welcome'){config=p;welcome=true;return;}
        if(p.op==='error'){errors.push(p.code);return;}
        if(!['full','delta'].includes(p.op))return;
        const next=restoreSnapshot(state,p,config.hz);
        if(!next)throw Error('snapshot mismatch');
        const old=state;
        state=next;
        if(state.phase==='practice' && old?.session===state.session && old.wave===state.wave
          && state.run.credited>old.run.credited){
          income.push({wave:state.wave,tick:state.tick,credited:state.run.credited,
            wallet:me().wallet,remaining:state.run.remaining});
        }
      }catch(err){errors.push(err.message);}
    };
    await once(socket,'open');
    socket.send(Buffer.from(JSON.stringify({v:8,delta:true,lz4:true,
      front_tables:true,shot_tables:true,shape_runs:true,binary_shots:true,
      binary_front_rows:true,binary_aftershocks:true,binary_full_shots:true,binary_full_fronts:true,
      binary_moving:true,...(token?{token}:{})})));
    await until(()=>welcome&&state?.players?.some(p=>p.id===config.id&&p.online));
  };
  try {
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    await open(url);
    send('configure',{map:'campus',mode:'campaign'});
    await until(()=>state.mode==='campaign');
    send('difficulty',{value:0});
    send('select',{class:'context'});
    await until(()=>me().class===2);
    send('ready',{value:true});
    await until(()=>me().ready);
    send('start');
    await until(()=>state.phase==='practice'&&state.tick>0);
    const map=config.maps.campus, step=40, cols=Math.floor(map.w/step),rows=Math.floor(map.h/step),size=cols*rows;
    function free(x,y,r=25){
      return x>=r&&y>=r&&x<=map.w-r&&y<=map.h-r&&map.rects.every(([a,b,w,h])=>
        Math.hypot(x-Math.max(a*map.cell,Math.min(x,(a+w)*map.cell)),
          y-Math.max(b*map.cell,Math.min(y,(b+h)*map.cell)))>=r);
    }
    const cells=Uint8Array.from({length:size},(_,i)=>Number(free(i%cols*step,Math.floor(i/cols)*step)));
    function closest(x,y){
      let best=-1,d=Infinity;
      const c=Math.round(x/step),r=Math.round(y/step);
      for(let j=r-2;j<=r+2;j++)for(let i=c-2;i<=c+2;i++){
        if(i<0||j<0||i>=cols||j>=rows)continue;
        const index=j*cols+i,n=(x-i*step)**2+(y-j*step)**2;
        if(cells[index]&&n<d){best=index;d=n}
      }
      return best;
    }
    function route(p,target){
      const start=closest(p.x,p.y),goal=closest(target.x,target.y);
      if(start<0||goal<0)return [0,0];
      const parent=new Int32Array(size);parent.fill(-1);parent[start]=start;
      const q=new Int32Array(size);q[0]=start;let head=0,tail=1;
      while(head<tail&&parent[goal]===-1){
        const at=q[head++];
        for(const next of [at-1,at+1,at-cols,at+cols]){
          if(next<0||next>=size||!cells[next]||parent[next]!==-1)continue;
          if(Math.abs(next%cols-at%cols)>1)continue;
          parent[next]=at;q[tail++]=next;
        }
      }
      if(parent[goal]===-1)return [0,0];
      let next=goal;
      while(parent[next]!==start&&next!==start)next=parent[next];
      return next===start?[target.x-p.x,target.y-p.y]:
        [next%cols*step-p.x,Math.floor(next/cols)*step-p.y];
    }
    async function drive(wave){
      const deadline=Date.now()+135000;
      while(Date.now()<deadline&&state.phase==='practice'&&state.wave===wave){
        if(errors.length)throw Error(JSON.stringify(errors));
        const p=me(),dist=e=>Math.hypot(e.x-p.x,e.y-p.y);
        const target=state.enemies.filter(e=>e.hp>0).sort((a,b)=>dist(a)-dist(b))[0];
        const danger=state.threats.filter(t=>state.tick<t.fade&&t.active-state.tick<64&&dist(t)<t.r+75)
          .sort((a,b)=>dist(a)-dist(b))[0];
        let dx=0,dy=0;
        if(danger){
          let value=-Infinity;
          for(let i=0;i<8;i++){
            const a=i*Math.PI/4,x=p.x+Math.cos(a)*100,y=p.y+Math.sin(a)*100;
            if(!free(x,y,16))continue;
            const d=Math.hypot(x-danger.x,y-danger.y);
            if(d>value){value=d;dx=x-p.x;dy=y-p.y;}
          }
        }else if(target&&dist(target)>Math.min(170,Math.max(120,p.aura-30))){
          [dx,dy]=route(p,target);
        }
        const d=Math.hypot(dx,dy);
        input(d<8?0:dx/d,d<8?0:dy/d,target?Math.atan2(target.y-p.y,target.x-p.x):0,
          target?dist(target):0,true,!!target&&dist(target)<550&&p.secondary_until<=state.tick,
          !!danger&&p.shift_until<=state.tick);
        await sleep(100);
      }
      assert.equal(state.phase,'shop',JSON.stringify({wave,actual:state.wave,remaining:state.run.remaining,hp:me().hp}));
      input();
    }

    let bought=null;
    for(let wave=1;wave<=3;wave++){
      await drive(wave);
      await until(()=>state.phase==='shop'&&me().offer);
      // No hostile spawn or completion credit while in the break.
      const before={tick:state.tick,x:me().x,y:me().y,wallet:me().wallet,credited:state.run.credited};
      const directions=[[1,0],[-1,0],[0,1],[0,-1]];
      const dir=directions.find(([x,y])=>free(me().x+x*85,me().y+y*85,16))||
        directions.find(([x,y])=>free(me().x+x*35,me().y+y*35,16));
      assert.ok(dir,'safe direction during break');
      const [dx,dy]=dir;
      await until(()=>me().primary_until<=state.tick,12000,'LMB recharge in shop');
      const t=state.tick;
      input(dx,dy,0,0,true);
      await until(()=>state.phase==='shop'&&state.tick>t+8&&me().primary_until>t&&
        Math.hypot(me().x-before.x,me().y-before.y)>5,3000,'live intermission movement/LMB');
      input();
      assert.equal(state.run.credited,before.credited);
      assert.equal(me().wallet,before.wallet);
      assert.equal(state.run.remaining,0);
      assert.equal(state.enemies.length,0);
      breaks.push({wave,before,after:{tick:state.tick,x:me().x,y:me().y,wallet:me().wallet,
        primary_until:me().primary_until}});
      console.log('PASS Easy campaign wave '+wave+' live shop: '+before.wallet+' kill-earned currency');
      const reward=me().offer;
      send('choose',{offer:reward.id,talent:reward.choices[0]});
      await until(()=>!me().offer);
      if(me().wallet>=150){
        const wallet=me().wallet;
        send('buy',{wave,tx:me().last_tx+1,price:150,focus:'any'});
        await until(()=>me().offer?.source==='shop');
        bought={wave,id:me().offer.id,choices:me().offer.choices,walletBefore:wallet,walletAfter:me().wallet};
        assert.equal(bought.walletAfter,wallet-150);
        assert.equal(me().offer.expires_at,undefined);
        send('continue',{wave});
        await until(()=>state.phase==='countdown');
        assert.equal(me().offer.id,bought.id);
        const breakTick=state.tick;
        input(dx,dy,0);
        await until(()=>state.tick>breakTick+6&&state.phase==='countdown',3000,'live countdown');
        input();
        await until(()=>state.phase==='practice'&&state.wave===wave+1);
        assert.equal(me().offer.id,bought.id);
        assert.deepEqual(me().offer.choices,bought.choices);
        assert.ok(me().wallet>=bought.walletAfter);
        send('choose',{offer:bought.id,talent:bought.choices[0]});
        await until(()=>!me().offer&&me().levels[bought.choices[0]]>0);
        bought.chosen={wave:state.wave,tick:state.tick,wallet:me().wallet,level:me().levels[bought.choices[0]]};
        break;
      }
      send('continue',{wave});
      await until(()=>state.phase==='practice'&&state.wave===wave+1);
    }
    assert.ok(income.length>0,'actual combat kill payouts');
    assert.ok(bought,'could not afford base package by third wave');
    assert.deepEqual(errors,[]);
    fs.mkdirSync(dirname(out),{recursive:true});
    fs.writeFileSync(out,JSON.stringify({build:config.build,serverSha256:createHash('sha256').update(fs.readFileSync(exe)).digest('hex'),
      map:'campus',mode:'campaign',difficulty:0,party:1,class:'context',income,breaks,bought},null,2)+'\n');
    console.log('PASS actual Easy campaign network commands: kill currency, live break input and cooldowns, paid offer through countdown and next fight');
  }finally{
    socket?.close();
    server.kill();
  }
})().catch(e=>{console.error(e);process.exitCode=1;});
