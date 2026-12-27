'use strict';
// Environment art is an atlas-batched, purely visual pass. All collision,
// spawn and objective coordinates are still the authoritative map geometry.
const WorldArt = (() => {
  const {atlas:A,render:R}=window.G;
  const palettes={
    campus:{floor:'#3d4853',base:'#202832',wall:'#384554',edge:'#56697b',light:'#75899b',trim:'#53697a',gate:'#d8a479'},
    complex:{floor:'#344a51',base:'#1d2930',wall:'#344950',edge:'#526b73',light:'#72929a',trim:'#4c6974',gate:'#d4a378'},
    twin:{floor:'#46434f',base:'#242630',wall:'#46414e',edge:'#625d71',light:'#8c8195',trim:'#676075',gate:'#d7a77d'},
  };
  const colors=id=>palettes[id]||palettes.campus;
  let prepared=false;
  function prepare(){
    if(prepared)return;prepared=true;
    // Neutral material texture tinted per map in the renderer. The 8×8
    // divisions match the existing 40-unit cell grid at the usual tile size.
    A.add('worldFloor',128,128,(c,w,h)=>{
      c.fillStyle='#b5b9be';c.fillRect(0,0,w,h);
      for(let j=0;j<4;j++)for(let i=0;i<4;i++){
        c.fillStyle=(i+j)%2?'#a9afb6':'#b9bdc3';c.fillRect(i*32,j*32,32,32);
        c.fillStyle='#9098a0';c.fillRect(i*32,j*32,32,1);c.fillRect(i*32,j*32,1,32);
        c.fillStyle='#cdd1d5';c.fillRect(i*32+1,j*32+1,30,1);
      }
      c.strokeStyle='#9ca3aa';c.lineWidth=.6;c.beginPath();
      for(let i=16;i<128;i+=32){c.moveTo(i,0);c.lineTo(i,128);c.moveTo(0,i);c.lineTo(128,i);}c.stroke();
      c.fillStyle='#939aa3';
      for(const [x,y] of [[10,12],[72,45],[113,90],[36,105],[53,22],[86,116]]){
        c.fillRect(x,y,4,1);c.fillRect(x+1,y+2,2,1);
      }
      c.strokeStyle='#d4d7da';c.lineWidth=1;
      for(const [x,y] of [[32,32],[96,96]]){c.beginPath();c.moveTo(x-3,y);c.lineTo(x+3,y);c.moveTo(x,y-3);c.lineTo(x,y+3);c.stroke();}
    });
    A.add('worldGate',96,96,c=>{
      c.translate(48,48);c.strokeStyle='#fff';c.fillStyle='#fff';c.lineWidth=2;
      // Directional threshold: open corners, stripes and inbound chevrons;
      // not a filled danger circle or an attack radius.
      const p=(pts)=>{c.beginPath();pts.forEach(([x,y],i)=>i?c.lineTo(x,y):c.moveTo(x,y));c.stroke();};
      for(const sx of [-1,1])for(const sy of [-1,1])
        p([[sx*25,sy*39],[sx*39,sy*39],[sx*39,sy*25]]);
      c.globalAlpha=.46;c.fillRect(-34,-34,68,68);
      c.globalCompositeOperation='destination-out';c.globalAlpha=1;c.fillRect(-29,-29,58,58);
      c.globalCompositeOperation='source-over';c.globalAlpha=.8;
      for(let x=-24;x<28;x+=12)p([[x,-31],[x+7,-24]]);
      c.globalAlpha=1;c.lineWidth=3;
      p([[-18,-8],[-2,0],[-18,8]]);p([[2,-8],[18,0],[2,8]]);
    });
    A.add('worldPing',64,64,c=>{
      c.translate(32,32);c.strokeStyle='#fff';c.fillStyle='#fff';c.lineWidth=3;
      // A pointed team marker, never a hostile-area ring.
      c.beginPath();c.moveTo(0,-29);c.lineTo(23,-6);c.lineTo(0,12);c.lineTo(-23,-6);c.closePath();c.stroke();
      c.globalAlpha=.24;c.fill();c.globalAlpha=1;
      c.beginPath();c.moveTo(0,12);c.lineTo(0,29);c.stroke();
      c.beginPath();c.moveTo(-7,22);c.lineTo(0,29);c.lineTo(7,22);c.stroke();
      c.beginPath();c.arc(0,-6,4,0,Math.PI*2);c.fill();
    });
    A.add('worldObjective',96,96,c=>{
      c.translate(48,48);c.strokeStyle='#fff';c.lineWidth=2.5;c.fillStyle='#fff';
      for(let i=0;i<4;i++){
        c.save();c.rotate(i*Math.PI/2);c.beginPath();c.moveTo(-30,-41);c.lineTo(30,-41);c.lineTo(41,-30);c.stroke();
        c.fillRect(-5,-46,10,5);c.restore();
      }
      c.lineWidth=1;c.setLineDash([4,7]);c.beginPath();c.arc(0,0,34,0,Math.PI*2);c.stroke();
    });
  }
  const rect=(x,y,w,h,color,a=1)=>{if(w>0&&h>0)R.rect(x,y,w,h,R.col(color),a);};
  function paint(map,id,camera,w,h,low){
    const p=colors(id),[x0,y0]=camera,x1=x0+w,y1=y0+h,k=map.cell;
    const visible=(x,y,r)=>x+r>=x0&&x-r<=x1&&y+r>=y0&&y-r<=y1;
    rect(0,0,map.w,map.h,p.base);
    if(!low){
      const size=320,firstX=Math.max(0,Math.floor(x0/size)*size),firstY=Math.max(0,Math.floor(y0/size)*size);
      for(let y=firstY;y<Math.min(map.h,y1);y+=size)for(let x=firstX;x<Math.min(map.w,x1);x+=size){
        const bw=Math.min(size,map.w-x),bh=Math.min(size,map.h-y);
        R.spr(A.sprites.worldFloor,x+bw/2,y+bh/2,bw,bh,0,R.col(p.floor),1,0);
      }
    }else{
      for(let x=Math.max(0,Math.floor(x0/k)*k);x<Math.min(map.w,x1);x+=k)rect(x,0,1,map.h,p.edge,.2);
      for(let y=Math.max(0,Math.floor(y0/k)*k);y<Math.min(map.h,y1);y+=k)rect(0,y,map.w,1,p.edge,.2);
    }
    const crit=(map.devs||[]).filter(o=>o[0]==='dev');
    for(const [i,[x,y]] of (map.esp||[]).entries()){
      if(!visible(x,y,90))continue;
      const goal=crit.reduce((a,b)=>!a||Math.hypot(x-b[1],y-b[2])<Math.hypot(x-a[1],y-a[2])?b:a,null);
      const angle=goal?Math.atan2(goal[2]-y,goal[1]-x):0;
      R.spr(A.sprites.worldGate,x,y,146,146,angle,R.col(p.gate),.43,0);
      R.number(String(i+1),x,y-49,20,R.col(p.gate),.72);
    }
    for(const [kind,x,y] of map.devs||[]){
      if(visible(x,y,118))R.spr(A.sprites.worldObjective,x,y,kind==='dev'?205:150,kind==='dev'?205:150,0,R.col(kind==='dev'?'#80b6d4':'#70ab9e'),.32,0);
    }
    // Draw walls after floor markings. Bounding geometry and dark sides
    // exactly match the map rects; no shadow can imply additional collision.
    for(const [a,b,c,d] of map.rects){
      const x=a*k,y=b*k,bw=c*k,bh=d*k;
      if(x>x1||x+bw<x0||y>y1||y+bh<y0)continue;
      rect(x,y,bw,bh,p.edge);
      rect(x+3,y+3,bw-6,bh-6,p.wall);
      rect(x+5,y+5,bw-10,3,p.light,.6);
      rect(x+5,y+bh-7,bw-10,4,'#18212a',.85);
      rect(x+bw-7,y+7,4,bh-14,'#18212a',.72);
      if(low)continue;
      const horizontal=bw>=bh;
      const length=horizontal?bw:bh;
      const lo=horizontal?x0-x:y0-y,hi=horizontal?x1-x:y1-y;
      const first=Math.max(12,Math.floor((Math.max(0,lo)-12)/80)*80+12);
      for(let i=first;i<Math.min(length-10,hi+80);i+=80){
        if(horizontal){
          rect(x+i,y+8,2,bh-16,'#18212a',.62);
          rect(x+i+5,y+10,9,3,p.trim,.9);
        }else{
          rect(x+8,y+i,bw-16,2,'#18212a',.62);
          rect(x+10,y+i+5,3,9,p.trim,.9);
        }
      }
    }
  }
  return {prepare,paint,colors};
})();
