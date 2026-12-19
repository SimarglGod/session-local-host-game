// Offline integration check. Node 22+, no packages, one local packaged server.
'use strict';
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const {resolve, join} = require('node:path');
const {writeFileSync} = require('node:fs');
const {setTimeout: delay} = require('node:timers/promises');
const folder = resolve(process.argv[2]);
const restore = require(join(folder, 'public/v2/snapshot.js'));
const server = spawn(join(folder, 'session-server.exe'), ['127.0.0.1:0'],
  {cwd: folder, windowsHide: true});
server.stderr.pipe(process.stderr);
const clients = [];
const records = [];
const counts = {full:0, delta:0, compressed:0};

async function until(test, context) {
  const end = performance.now() + 10000;
  do {
    if (test()) return;
    await delay(10);
  } while (performance.now() < end);
  throw Error('Timeout waiting for ' + context);
}

async function connect(url, old) {
  const ws = new WebSocket(url);
  const c = {ws, state:null};
  ws.binaryType = 'arraybuffer';
  ws.onmessage = ({data}) => {
    const bytes = restore.snapshotBytes(data);
    if (bytes.buffer !== data) counts.compressed++;
    const msg = JSON.parse(Buffer.from(bytes).toString('utf8'));
    if (msg.op === 'welcome') {
      c.hello = msg;
      return;
    }
    assert.ok(msg.op === 'full' || msg.op === 'delta', msg.code || msg.op);
    if (!c.state) assert.equal(msg.op, 'full');
    counts[msg.op]++;
    c.state = restore(c.state, msg, c.hello.hz);
    assert.ok(c.state, 'decodable frame');
  };
  await once(ws,'open');
  const send = msg => ws.send(Buffer.from(JSON.stringify(msg)));
  send({v:8,delta:true,lz4:true,front_tables:true,token:old?.hello.token});
  await until(() => c.hello && c.state, 'welcome and initial full frame');
  if (old) assert.equal(c.hello.id, old.hello.id);
  c.command = (op, args={}) => send({session:c.state.session,command:{op,...args}});
  return c;
}

async function run() {
  const [line] = await once(server.stdout,'data');
  const url = new URL('/ws',String(line).trim().split(' ').pop());
  url.protocol = 'ws:';
  for (let i=0;i<8;i++) {
    const c = await connect(url);
    clients.push(c);
    c.command('select',{class:c.hello.classes[i]});
    c.command('ready',{value:true});
  }
  const who = clients.map(c => c.hello.id);
  const players = c => c.state.players;
  const joined = (c,session) => c.state.session === session && c.state.phase === 'practice' &&
    c.state.host === who[0] && players(c).length === 8 &&
    who.every((id,i) => players(c).some(p => p.id===id && p.class===i && p.online));
  await until(() => clients.every(c => players(c).length===8 && players(c).every(p=>p.ready)), 'ready');
  clients[0].command('start');
  await until(() => clients.every(c=>joined(c,2)), 'first game');
  for (let round=0;round<12;round++) {
    const session = 3 + round;
    clients[0].command('restart',{confirm:true});
    await until(() => clients.every(c=>joined(c,session)), 'restart');
    const slots = Array.from({length:6}, (_,i)=>(i+round)%8);
    await Promise.all(slots.map(async i=>{
      const ws = clients[i].ws;
      const closed = once(ws,'close');
      ws.close();
      await closed;
    }));
    const live = clients.filter((_,i)=>!slots.includes(i));
    await until(() => live.every(c=>players(c).filter(p=>!p.online).length===6), 'six offline');
    await delay(1100);
    const start = performance.now();
    await Promise.all(slots.map(async i => { clients[i]=await connect(url,clients[i]); }));
    await until(() => clients.every(c=>joined(c,session)), 'all eight restored');
    const restored = performance.now();
    const seq = session * 100;
    for (const c of clients) c.command('input',{seq,dx:1,dy:0,angle:0,fire:true,reload:false});
    await until(() => clients.every(c=>joined(c,session) && players(c).every(p=>p.ack===seq)), 'all inputs acknowledged');
    const result = {session,slots,restored_ms:Math.round(restored-start),
      acknowledged_ms:Math.round(performance.now()-start),tick:clients[0].state.tick};
    records.push(result);
    console.log(JSON.stringify(result));
  }
  assert.ok(counts.delta > 0 && counts.compressed > 0);
  writeFileSync(process.argv[3],JSON.stringify({node:process.version,clients:8,
    offline_ms:1100,counts,records},null,2)+'\n');
}
run().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>{
  for (const c of clients) c.ws.close();
  server.kill();
});
