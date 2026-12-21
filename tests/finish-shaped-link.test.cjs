const assert=require('node:assert/strict');
const {test}=require('node:test');
const {once}=require('node:events');
const {createServer}=require('node:http');
const {shapedLink}=require('./finish-shaped-link.cjs');

test('only accepts local test origins',async()=>{
  for(const url of ['https://127.0.0.1:8080','http://0.0.0.0:8080','http://127.0.0.1']){
    await assert.rejects(shapedLink(url),/loopback HTTP endpoint/);
  }
  await assert.rejects(shapedLink('http://127.0.0.1:8080',{down:0}),/conditions/);
});

test('both directions preserve the ordered bytes and impose the configured load',async()=>{
  const body=Buffer.from(Array.from({length:12000},(_,i)=>(i*31+17)&255));
  const upstream=createServer(async(req,res)=>{
    const parts=[];
    for await(const p of req)parts.push(p);
    res.end(Buffer.concat(parts));
  });
  upstream.listen(0,'127.0.0.1');
  await once(upstream,'listening');
  try {
    const link=await shapedLink('http://127.0.0.1:'+upstream.address().port,
      {up:48000,down:48000,latency:25});
    try {
      const start=performance.now();
      const response=await fetch(link.url,{method:'POST',body});
      assert.equal(response.status,200);
      assert.deepEqual(Buffer.from(await response.arrayBuffer()),body);
      // The response is emitted only after the full request, so direction
      // delays must add; allow scheduler leeway but not instant forwarding.
      assert.ok(performance.now()-start>=525);
      assert.ok(link.stats.up.forwarded>=body.length);
      assert.ok(link.stats.down.forwarded>=body.length);
    } finally {await link.close();}
  } finally {await new Promise(resolve=>upstream.close(resolve));}
});
