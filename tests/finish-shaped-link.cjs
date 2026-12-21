// Transparent, loopback-only bandwidth/latency fixture for our own browser test.
const {createConnection,createServer}=require('node:net');
const {once}=require('node:events');
const backlog=128*1024;

function direction(source,destination,bytesPerSecond,latency,stats){
  let pending=[],cursor=0,bytes=0,available=0,timer=null,ended=false,writing=true,stopped=false;
  function pump(){
    if(stopped||timer||!writing)return;
    const frame=pending[cursor];
    if(!frame){
      pending=[];cursor=0;
      if(ended)destination.end();
      return;
    }
    const wait=frame.due-performance.now();
    if(wait>0){timer=setTimeout(()=>{timer=null;pump();},Math.ceil(wait));return;}
    pending[cursor++]=null;
    bytes-=frame.data.length;
    stats.forwarded+=frame.data.length;
    writing=destination.write(frame.data);
    if(bytes<backlog/2&&!ended)source.resume();
    if(cursor===pending.length){pending=[];cursor=0;}
    setImmediate(pump);
  }
  source.on('data',data=>{
    const now=performance.now();
    available=Math.max(available,now)+data.length*1000/bytesPerSecond;
    pending.push({data,due:available+latency});
    bytes+=data.length;
    stats.peakPending=Math.max(stats.peakPending,bytes);
    if(bytes>=backlog)source.pause();
    pump();
  });
  source.on('end',()=>{ended=true;pump();});
  destination.on('drain',()=>{writing=true;pump();});
  return ()=>{stopped=true;if(timer)clearTimeout(timer);pending=[];};
}

async function shapedLink(url,{down=512000,up=64000,latency=35}={}){
  const origin=new URL(url);
  if(origin.protocol!=='http:'||origin.hostname!=='127.0.0.1'||!origin.port)
    throw new Error('test link requires a loopback HTTP endpoint');
  if(![down,up,latency].every(Number.isFinite)||down<=0||up<=0||latency<0)
    throw new Error('invalid test link conditions');
  const sockets=new Set();
  const stats={connections:0,down:{forwarded:0,peakPending:0},up:{forwarded:0,peakPending:0}};
  const server=createServer({allowHalfOpen:true},client=>{
    const upstream=createConnection({host:'127.0.0.1',port:Number(origin.port),allowHalfOpen:true});
    const pair={client,upstream};
    sockets.add(pair);
    stats.connections++;
    for(const s of [client,upstream])s.setNoDelay(true);
    const stopUp=direction(client,upstream,up,latency,stats.up);
    const stopDown=direction(upstream,client,down,latency,stats.down);
    const stop=()=>{
      if(!sockets.delete(pair))return;
      stopUp();stopDown();
      client.destroy();upstream.destroy();
    };
    for(const s of [client,upstream]){s.on('error',stop);s.on('close',stop);}
  });
  server.listen(0,'127.0.0.1');
  await once(server,'listening');
  return {
    url:'http://127.0.0.1:'+server.address().port,
    conditions:{downBytesPerSecond:down,upBytesPerSecond:up,oneWayMs:latency},
    stats,
    disconnect(){
      const count=sockets.size;
      for(const {client,upstream} of sockets){client.destroy();upstream.destroy();}
      return count;
    },
    async close(){this.disconnect();await new Promise(resolve=>server.close(resolve));},
  };
}

module.exports={shapedLink};
