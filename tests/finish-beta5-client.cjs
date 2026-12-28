// Chromium exercises the shipped client with deterministic packets and no server.
const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {join}=require('node:path');
const root=join(__dirname,'..','public','v2');
const html=fs.readFileSync(join(root,'index.html'),'utf8').replace(/<script[^>]*><\/script>/g,'').replace(/<link[^>]*>/g,'');
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM});
  try{
    const page=await browser.newPage(),errors=[];
    page.setDefaultTimeout(5000);
    page.on('pageerror',e=>errors.push(e.message));
    await page.route('http://game.test/**',r=>r.fulfill({contentType:'text/html',body:html}));
    await page.goto('http://game.test/?bench');
    await page.evaluate(()=>{
      window.sent=[];window.tones=[];window.benchPackets=[];
      window.setInterval=(callback,ms)=>{if(ms===1000)window.recordWindow=callback;};
      window.WebSocket=class{
        static OPEN=1;
        readyState=1;
        send(bytes){
          const packet=JSON.parse(new TextDecoder().decode(bytes));
          if(packet.bench)benchPackets.push(packet.bench);
          else sent.push(packet.command);
        }
        receive(packet){this.onmessage({data:new TextEncoder().encode(JSON.stringify(packet)).buffer});}
      };
      window.audioClock=1;
      window.AudioContext=class{
        state='running';get currentTime(){return audioClock;}
        createGain(){return {gain:{setValueAtTime(){},linearRampToValueAtTime(){},exponentialRampToValueAtTime(){}},connect(){},disconnect(){}};}
        createOscillator(){let start=0;const frequency={setValueAtTime(n){start=n;},exponentialRampToValueAtTime(){}};return {frequency,connect(){},disconnect(){},start(){tones.push(start);},stop(){}};}
      };
      window.G={render:{}};window.Scene={names:['Спамер','Автокомплит','Контекст'],colors:[],scale:1,init(){}};
      window.FramePacer=class{due(){return false;}};
      window.Lab={setup(){}};
      window.fetch=async()=>({json:async()=>({})});
      window.talentEffect=d=>d.effect;
    });
    for(const file of ['snapshot','progression','sheet','audio','comms','hud','client'])
      await page.addScriptTag({path:join(root,file+'.js')});
    const joinState=await page.evaluate(()=>{
      ws.receive({op:'welcome',token:'test',id:1,maps:{},hz:64,classes:[],build:'2.1.3 • Бета 5'});
      const original=ws.onclose;
      ws.receive({op:'error',code:'in_progress'});
      const kept=ws.onclose===original&&!reconnectTimer;
      ws.onclose();
      const retry=!!reconnectTimer;
      connect();
      ws.receive({op:'error',code:'in_progress'});
      const busy=!!reconnectTimer;
      connect();
      ws.receive({op:'welcome',token:'test',id:1,maps:{},hz:64,classes:[],build:'2.1.3 • Бета 5'});
      me={id:1,class:0,hp:80,online:true,wallet:500,last_tx:0};
      state={phase:'practice',mode:'campaign',session:7,paused:true,tick:40,wave:1,map_id:'twin',
        run:{ballot:[],projects:[],left:60},players:[me,{id:2,class:1,online:true},{id:3,class:2,online:true}]};
      $('hud').hidden=$('pause').hidden=false;
      return {kept,retry,busy,badge:$('buildBadge').textContent};
    });
    assert.deepEqual(joinState,{kept:true,retry:true,busy:true,badge:'2.1.3 Б5'});
    await page.keyboard.press('h');
    assert.equal(await page.evaluate(()=>sent.some(c=>c.help)),false);
    await page.evaluate(()=>{state.paused=false;});
    await page.keyboard.press('h');
    assert.equal(await page.evaluate(()=>sent.filter(c=>c.help).length),1);
    await page.focus('#pause');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Space');
    assert.equal(await page.evaluate(()=>sent.filter(c=>c.op==='pause').length),2);
    await page.click('#pause');
    await page.keyboard.press('Enter');
    await page.keyboard.type('wd');
    await page.keyboard.press('Enter');
    assert.equal(await page.evaluate(()=>sent.find(c=>c.body)?.body),'wd');
    const signals=await page.evaluate(async()=>{
      $('sound').value='50';await BattleAudio.unlock();tones.length=0;
      const events=[{kind:'down',id:1,tick:40,target:2},{kind:'objective_hit',id:2,tick:40}];
      Comms.receive({...state,events},true);
      Comms.receive({...state,events},false);
      audioClock+=1;
      Comms.receive({...state,events:[...events,{kind:'revived',id:3,tick:40},{kind:'objective_hit',id:4,tick:40}]},false);
      return tones;
    });
    assert.deepEqual(signals,[320,440]);
    const reasons=await page.evaluate(()=>{
      const pair=[{id:10,hp:3,kind:'shizik'},{id:11,hp:90,kind:'demon'}];
      BattleHUD.observe({...state,mode:'endless',bosses:pair},config);
      BattleHUD.observe({...state,mode:'endless',bosses:pair.slice(1),events:[{id:1,tick:40,actor:10,target:0,kind:'teacher_defeat'}]},config);
      const text=$('battle-announcement').textContent;
      const objectives=[{id:1,hp:500,critical:true},{id:2,hp:0,critical:true}];
      return [text,lossReason({...state,objectives}),lossReason({...state,objectives:[],players:[{hp:0}]})];
    });
    assert.match(reasons[0],/ПРЕПОДАВАТЕЛЬ ПОБЕЖДЁН/);
    assert.doesNotMatch(reasons[0],/Экзамен завершён/);
    assert.deepEqual(reasons.slice(1),['Разработчик Б погиб','Вся команда выбыла']);
    await page.evaluate(()=>{
      state.phase='shop';drawProgression();
      state.players[1].online=false;drawProgression();
    });
    assert.equal(await page.inputValue('#to'),'2');
    assert.equal(await page.isDisabled('#transfer'),true);
    assert.match(await page.textContent('#to option:checked'),/нет связи/);
    await page.selectOption('#to','3');
    await page.click('#transfer');
    assert.deepEqual(await page.evaluate(()=>sent.filter(c=>c.op==='transfer').map(c=>c.to)),[3]);
    await page.evaluate(()=>ws.receive({op:'error',code:'recipient_offline'}));
    assert.match(await page.textContent('#status'),/Получатель не в сети/);
    const lagCases=await page.evaluate(()=>{
      const oldPhase=state.phase,oldPaused=state.paused;const now=performance.now()+4000;
      lastAppliedAt=now-3000;state.phase='practice';state.paused=false;paintLag(now);
      const active=!$('net-lag').hidden&&$('net-lag').textContent.includes('3 с');
      state.paused=true;paintLag(now);const paused=$('net-lag').hidden;
      state.paused=false;state.phase='lobby';paintLag(now);const lobby=$('net-lag').hidden;
      state.phase='practice';lastAppliedAt=now;paintLag(now);const fresh=$('net-lag').hidden;
      lastAppliedAt=0;state.phase=oldPhase;state.paused=oldPaused;
      return {active,paused,lobby,fresh};
    });
    assert.deepEqual(lagCases,{active:true,paused:true,lobby:true,fresh:true});
    const metrics=await page.evaluate(()=>{
      config.local_bench=true;
      state.field={units:[],drones:[],fronts:[],echoes:[]};state.enemies=[];state.bullets=[];
      for(const gaps of [[16.19156,11.23],Array(128).fill(10),Array(129).fill(20)]){
        cost.gap.push(...gaps);measuredAt=performance.now()-1000;recordWindow();
      }
      return JSON.parse(JSON.stringify({benchLog,benchPackets}));
    });
    assert.deepEqual(metrics.benchLog[0].receiveGapsMs,[16.192,11.23]);
    assert.equal(metrics.benchLog[1].receiveGapsMs.length,128);
    assert.equal(metrics.benchLog[2].ms.gap.count,129);
    assert.ok(!('receiveGapsMs' in metrics.benchLog[2]));
    assert.equal(metrics.benchPackets.length,3);
    assert.ok(metrics.benchPackets.every(p=>!('receiveGapsMs' in p)));
    assert.deepEqual(errors,[]);
    console.log('PASS Beta 5 client: socket errors, input, sounds, teacher, defeat, offline recipient, local gaps');
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
