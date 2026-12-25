const assert=require('node:assert/strict');const Pacer=require('../public/v2/pacing.js');
for(const display of [30,60,75,120,144,240]){
 const pacer=new Pacer(),times=[];
 for(let i=0;i<display*10;i++){
  const t=1000*i/display+(i%6===2?.18:i%6===4?-.18:0);
  if(pacer.due(t,1000/60))times.push(t);
  assert.equal(pacer.due(t,1000/60),false,'no duplicate paints');
 }
 const target=10*Math.min(display,60);
 assert.ok(Math.abs(times.length-target)<=1,JSON.stringify({display,actual:times.length,target}));
 console.log(`PASS ${display} Hz display: ${times.length/10} FPS cap 60 on synthetic callbacks`);
}
const p=new Pacer();assert.ok(p.due(0,1000/60));assert.ok(!p.due(8,1000/60));assert.ok(p.due(16.5,1000/60));
assert.ok(p.due(5000,1000/60));assert.equal(p.due(5000.1,1000/60),false);
assert.ok(p.due(5001,1000/30));assert.ok(!p.due(5015,1000/30));p.reset();assert.ok(p.due(0,1000/30));
console.log('PASS stall, cap change and reset without draw backlog');
