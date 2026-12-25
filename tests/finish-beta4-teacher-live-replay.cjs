// Render actual Beta 4 campaign-engine packets produced by the targeted
// teacher phase/defeat audit. No state metadata is authored by this test.
// SESSION_BETA4_TEACHER_REPLAY is the structured nine-teacher engine audit.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta4-teacher-replay';
const source=JSON.parse(fs.readFileSync(process.env.SESSION_BETA4_TEACHER_REPLAY,'utf8'));
assert.ok(Array.isArray(source.teachers)&&source.teachers.length===9,'actual engine audit of nine teachers');
const phaseInk=['#e3e9f7','#ffd38e','#ff9fb5','#ffecaa'];
fs.mkdirSync(out,{recursive:true});
const cases=[];
const filter=process.env.SESSION_BETA4_TEACHER_FILTER;
for(const [index,t] of source.teachers.entries()){
  const hello=t.welcome, hz=hello.hz;
  // Every actual teacher gets opening, a distinct health-driven phase,
  // and defeat capture. Cycle the sampled phase across 2,3,4; the engine
  // evidence contains and tests every phase of every teacher.
  const selected=[
    ['spawn',t.phases.find(p=>p.phase===1)?.phase_frame||t.spawn],
    ['phase-'+(2+index%3),t.phases.find(p=>p.phase===2+index%3)?.phase_frame],
    ['defeat',t.defeat],
  ];
  for(const [kind,s] of selected){
    assert.ok(s,'missing engine packet '+t.teacher+' '+kind);
    const e=s.enemies.find(e=>e.boss);
    const b=e?s.bosses.find(b=>b.id===e.id):null;
    const death=s.events.find(e=>e.kind==='teacher_defeat'&&s.tick-e.tick>=0&&s.tick-e.tick<hz*.5);
    let point,ink;
    if(kind==='defeat'){
      assert.ok(death,'authoritative defeat event');point=[death.x,death.y];ink='#fff0bd';
    }else if(kind.startsWith('phase-')){
      assert.equal(b.phase,Number(kind.at(-1)));
      assert.ok(s.tick-b.phase_tick>=0&&s.tick-b.phase_tick<hz*1.12);
      point=[e.x,e.y];ink=phaseInk[b.phase-1];
    }else{
      assert.ok(e&&Number.isFinite(e.spawn_tick)&&s.tick-e.spawn_tick>=0&&s.tick-e.spawn_tick<hz*1.45);
      point=e.spawn_pos;ink=null;
    }
    const viewer=s.players.filter(p=>p.hp>0).sort((a,b)=>
      Math.hypot(a.x-point[0],a.y-point[1])-Math.hypot(b.x-point[0],b.y-point[1]))[0];
    assert.ok(viewer,'actual live viewer');
    cases.push({teacher:t.teacher,index,kind,point,ink,viewer,hello,frame:{...s,replay_label:t.teacher+'-'+kind}});
  }
}
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,
      args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
    const rows=[];
    for(const mode of ['webgl2','canvas2d']){
      const page=await browser.newPage({viewport:{width:1366,height:768}});
      const errors=[];page.on('pageerror',e=>errors.push(e.message));
      let replay;
      await page.route('**/replay.json',r=>r.fulfill({json:replay}));
      for(const c of cases.filter(c=>(mode==='webgl2'||c.index===0||c.index===8)&&(!filter||filter.split(',').includes(c.teacher+'-'+c.kind)))){
        const hello=c.hello;
        replay=[{...hello,id:c.viewer.id,card:hello.card||{id:'b4-live-teacher',name:'Реальный пакет преподавателя',effect:'Снимок двигателя',before:0,after:1,rarity:'BOSS'}},c.frame];
        await page.goto(url+'?replay'+(mode==='canvas2d'?'&canvas':''));
        await page.waitForFunction(({label,mode})=>state?.replay_label===label&&G.render.mode===mode&&lastFrame>0,
          {label:c.frame.replay_label,mode},{timeout:20000});
        await page.evaluate(({point,ink})=>{
          const R=G.render,original=R.spr;
          window.teacherVisualWitness=null;
          R.spr=function(tile,x,y,w,h,angle,color,alpha,...rest){
            if(tile?.name==='enemyGate_boss'&&Math.abs(x-point[0])<0.05&&Math.abs(y-point[1])<0.05&&(!ink||color.css===ink)&&alpha>0)
              teacherVisualWitness={x,y,w,h,angle,alpha,ink:color.css,tick:state.tick};
            return original.call(this,tile,x,y,w,h,angle,color,alpha,...rest);
          };
        },{point:c.point,ink:c.ink});
        // A teacher can actually die off-screen after roaming away from
        // this audit's players. Use the normal scroll-to-zoom control once
        // and retain the truth if even the widest view cannot see it.
        const isVisible=point=>page.evaluate(([x,y])=>{
          const r=G.render;return x>=r.camX&&x<=r.camX+r.vw&&y>=r.camY&&y<=r.camY+r.vh;
        },point);
        if(!await isVisible(c.point)){
          await page.mouse.move(680,400);
          await page.mouse.wheel(0,1600);
          await page.waitForFunction(()=>Scene.zoom<.65);
        }
        const centerVisible=await isVisible(c.point);
        let witness=null;
        if(centerVisible){
          await page.waitForFunction(()=>teacherVisualWitness,null,{timeout:15000});
          witness=await page.evaluate(()=>teacherVisualWitness);
          assert.equal(witness.tick,c.frame.tick);
        }else{
          assert.equal(c.kind,'defeat','only a naturally distant defeat should leave the camera');
        }
        // Replay intentionally does not narrate old events. Feed this
        // exact authoritative packet to the same live HUD observer once
        // to check phrases/phase bar without manufacturing an event.
        const ui=await page.evaluate(()=>{
          BattleHUD.observe(state,config);
          const notice=document.querySelector('#battle-announcement'),bar=document.querySelector('#boss-bars');
          return {noticeKind:notice.dataset.kind,noticeText:notice.textContent,noticeHidden:notice.hidden,
            barHidden:bar.hidden,barText:bar.textContent,
            hpNow:bar.querySelector('.boss-track')?.getAttribute('aria-valuenow'),
            hpMax:bar.querySelector('.boss-track')?.getAttribute('aria-valuemax')};
        });
        assert.equal(ui.noticeHidden,false);
        assert.equal(ui.noticeKind,c.kind.startsWith('phase-')?'phase':c.kind);
        assert.ok(ui.noticeText.length>15);
        if(c.kind==='defeat')assert.equal(ui.barHidden,true);
        else{
          const b=c.frame.bosses.find(b=>b.hp>0);
          assert.equal(ui.barHidden,false);
          assert.equal(Number(ui.hpNow),Math.ceil(b.hp));
          assert.equal(Number(ui.hpMax),Math.ceil(b.max_hp));
          const roman=['','I','II','III','IV'];
          assert.ok(ui.barText.includes('ФАЗА '+roman[b.phase]+' / IV'));
        }
        const file=mode+'-'+c.frame.replay_label+'.png';
        await captureReplay(page,join(out,file));
        rows.push({teacher:c.teacher,kind:c.kind,mode,tick:c.frame.tick,viewer:c.viewer.id,point:c.point,
          centerVisible,witness,ui,bosses:c.frame.bosses,file});
        fs.writeFileSync(join(out,'beta4-live-teacher-replay.json'),JSON.stringify(rows,null,2)+'\n');
        console.log('PASS teacher replay',mode,c.teacher,c.kind,centerVisible?'visible':'off-screen announcement only');
      }
      assert.deepEqual(errors,[]);
      await page.close();
    }
    assert.ok(rows.length>0,'teacher render filter selected no packets');
    if(!filter)assert.equal(rows.length,33);
    fs.writeFileSync(join(out,'beta4-live-teacher-replay.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS real campaign engine teacher spawn, phase and defeat packets in both renderers:',rows.length);
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1;});
