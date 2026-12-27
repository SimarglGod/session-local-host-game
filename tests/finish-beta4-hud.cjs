// Isolated actual-browser layout and authoritative-state mapping. The states
// are explicit fixtures derived from the shipped replay, not network/load
// measurements or claims about live boss balance. The actual server UI
// integration remains in finish-beta3-eight-hud.cjs and v2.cjs.
const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {captureReplay}=require('./capture-replay.cjs');
const root=path.resolve(__dirname,'..');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/beta4-hud';
fs.mkdirSync(out,{recursive:true});
const names=['Спамер','Автокомплит','Контекст','Оркестратор','Компилятор','Деплойер','Пушер','Патчер'];
const colors=['#fa6469','#5c9aff','#c490fe','#f8db62','#ff934b','#ff88be','#52dbc7','#66df8d'];
const html=fs.readFileSync(path.join(root,'public/v2/index.html'),'utf8')
  .replace(/<script[^>]*><\/script>/g,'').replace(/<link[^>]*>/g,'');
const [cfg,fixture]=JSON.parse(fs.readFileSync(path.join(root,'public/v2/replay.json'),'utf8'));
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
  try{
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.route('http://game.test/**',r=>r.fulfill({contentType:'text/html',body:html}));
    await page.goto('http://game.test/');
    await page.addStyleTag({path:path.join(root,'public/v2/style.css')});
    await page.evaluate(({cfg,fixture,names,colors})=>{
      window.config=cfg;window.state=fixture;
      state.phase='shop';state.mode='campaign';state.wave=8;state.tick=900;state.session=22;
      state.players=Array.from({length:8},(_,i)=>({...structuredClone(fixture.players[0]),id:i+1,class:i,hp:95-i*7,max_hp:100,
        protection:{shield:12+i*3},wallet:500,last_tx:0,levels:{},online:true,confirmed:false,vote:null}));
      state.objectives=[{...fixture.objectives[0],hp:438,max_hp:700,protection:{shield:122}},
        {...fixture.objectives[0],id:2,hp:680,max_hp:700,protection:{shield:83}}];
      state.run={left:1200,ballot:[],projects:[],remaining:120,budget:500,credited:300};
      state.bosses=[{id:501,kind:'shizik',hp:94,max_hp:100,phase:1,phases:4,shield:20,casts:[{kind:'zone',at:932},{kind:'volley',at:948}]},
        {id:502,kind:'pryanik',hp:54,max_hp:100,phase:2,phases:4,shield:0,casts:[{kind:'special',at:964}]}];
      state.events=[];
      state.field.units=[{id:6,owner:4,hp:72,max_hp:120},{id:7,owner:4,hp:80,max_hp:80},{id:8,owner:6,hp:150,max_hp:200}];
      window.me=state.players[0];window.Scene={names,colors};window.$=id=>document.getElementById(id);
      window.activePhase=s=>!!s&&['practice','shop','countdown','reward','vote'].includes(s.phase);
      window.replay=false;window.keys=new Set();window.talentEffect=t=>t.effect;
      window.Comms={hints:s=>s};window.describe=()=> 'Класс и его умения';
      window.structures=['Турель'];window.profiles=['Штурмовой'];window.orders=['Бой'];
      window.command=()=>{};
      for(const id of ['hud','gauges'])$(id).hidden=false;
      $('gauges').width=710;$('gauges').height=100;$('status').hidden=true;$('hint').textContent='Проверка HUD';
      // Tall sheet exercises wheel scrolling and preserved scrollTop with updates.
      for(const card of config.playable.filter(t=>t.scope==='common').slice(0,36))me.levels[card.id]=1;
    },{cfg,fixture,names,colors});
    for(const file of ['combat-feedback.js','hud.js','progression.js','sheet.js'])await page.addScriptTag({path:path.join(root,'public/v2',file)});
    await page.evaluate(()=>{BattleHUD.observe(state,config);BattleHUD.paint(state,config,me);drawProgression();});
    const results=[];
    for(const [width,height] of [[800,600],[960,620],[1280,720],[1366,768],[1920,1080]]){
      await page.setViewportSize({width,height});
      const r=await page.evaluate(()=>{
        const rect=id=>$(id).getBoundingClientRect().toJSON();
        return {viewport:[innerWidth,innerHeight],squad:rect('squad-status'),map:rect('minimap'),tray:rect('break'),
          toolbar:rect('progress-tools'),health:rect('player'),gauges:rect('gauges'),boss:rect('boss-bars'),squadScroll:$('squad-status').scrollHeight,
          unitRows:document.querySelectorAll('#team .unit-track:not([hidden])').length};
      });
      const inside=b=>b.left>=0&&b.top>=0&&b.right<=width+.5&&b.bottom<=height+.5;
      const overlap=(a,b)=>Math.max(a.left,b.left)<Math.min(a.right,b.right)-.5&&Math.max(a.top,b.top)<Math.min(a.bottom,b.bottom)-.5;
      for(const k of ['squad','map','tray','toolbar','health','gauges','boss'])assert.ok(inside(r[k]),k+' '+JSON.stringify(r));
      if(width<=980)assert.ok(r.boss.bottom<height/2-5,JSON.stringify(r.boss));
      assert.equal(r.unitRows,2);assert.ok(r.map.width>=(width<981?160:190)&&r.map.bottom>=height-15);
      assert.ok(!overlap(r.squad,r.boss)&&!overlap(r.boss,r.toolbar)&&!overlap(r.boss,r.tray)&&!overlap(r.tray,r.map)&&!overlap(r.health,r.gauges)&&!overlap(r.health,r.tray)&&!overlap(r.squad,r.gauges)&&!overlap(r.gauges,r.map),JSON.stringify(r));
      assert.ok(r.squadScroll<=r.squad.height+1,JSON.stringify(r));
      await page.click('#vote-button');
      const tall=await page.locator('#break').boundingBox();
      const projectTray={left:tall.x,top:tall.y,right:tall.x+tall.width,bottom:tall.y+tall.height};
      assert.ok(inside(projectTray)&&!overlap(projectTray,r.map)&&!overlap(projectTray,r.health),JSON.stringify({viewport:r.viewport,projectTray,map:r.map,health:r.health}));
      await page.locator('#break').hover();
      await page.mouse.wheel(0,500);
      await page.waitForFunction(()=>document.getElementById('break').scrollTop>100);
      await page.click('#shop-button');
      await page.waitForFunction(()=>document.getElementById('break').scrollTop===0);
      results.push({...r,projectTray});
      if(width!==1280)await captureReplay(page,path.join(out,'layout-'+width+'.png'));
    }
    // HP always owns its full capacity. Damage must not move the start of the shield.
    for(const [hp,shield] of [[100,0],[70,100],[20,100],[20,400],[0,400],[90,0]]){
      const samples=await page.evaluate(([hp,shield])=>{
        me.hp=hp;me.protection.shield=shield;
        BattleHUD.paint(state,config,me);
        return ['#player','#team .player-health','#developer .developer-health','.boss-health'].map(selector=>{
          const row=document.querySelector(selector);
          const hp=row.querySelector('.hp-track,.boss-track'),shield=row.querySelector('.shield-track');
          const size=el=>el.getBoundingClientRect();
          return {selector,hp:size(hp).width,remaining:size(hp.firstElementChild).width,
            shield:size(shield.firstElementChild).width,bar:size(row.querySelector('.vital-track')).width,
            seam:size(shield).left-size(hp).right,dy:size(shield).top-size(hp).top};
        });
      },[hp,shield]);
      if(hp===20&&shield===400)await page.locator('#player').screenshot({path:path.join(out,'shield-400.png')});
      for(const [i,s] of samples.entries()){
        const [current,max,extra]=[[hp,100,shield],[hp,100,shield],[438,700,122],[94,100,20]][i];
        const unit=s.bar/(max+extra);
        assert.ok(s.bar>0&&Math.abs(s.seam)<.5&&Math.abs(s.dy)<.5,JSON.stringify(s));
        assert.ok(Math.abs(s.hp-max*unit)<.5&&Math.abs(s.remaining-current*unit)<.5&&
          Math.abs(s.shield-extra*unit)<.5,JSON.stringify(s));
      }
    }
    await page.evaluate(()=>{me.hp=95;me.protection.shield=12;BattleHUD.paint(state,config,me);});
    assert.equal(await page.locator('#developer .developer-health').count(),2);
    assert.equal(await page.locator('#team .player-health').count(),8);
    assert.equal(await page.locator('#player .hp-track').getAttribute('aria-valuenow'),'95');
    assert.equal(await page.locator('#developer .shield-track').first().getAttribute('aria-valuenow'),'122');
    assert.equal(await page.locator('#team .unit-track:not([hidden])').first().getAttribute('aria-valuenow'),'152');
    assert.equal(await page.locator('#boss-bars .boss-health').count(),2);
    assert.match(await page.locator('#boss-bars .boss-casts').first().textContent(),/Зона.*Залп/);
    await page.evaluate(()=>{
      state.tick=910;
      state.bosses[0].hp=42;state.bosses[0].phase=3;
      state.events=[{id:1,kind:'teacher_phase',actor:501,target:0,amount:3,tick:910}];
      BattleHUD.observe(state,config);BattleHUD.paint(state,config,me);
    });
    assert.match(await page.locator('.boss-health').first().locator('.phase-label').textContent(),/III \/ IV/);
    assert.equal(await page.locator('.boss-health').first().locator('.boss-track').getAttribute('aria-valuenow'),'42');
    assert.match(await page.locator('#battle-announcement').textContent(),/НОВАЯ ФАЗА III/);
    await page.evaluate(()=>{
      state.tick=920;state.bosses.shift();
      state.events.push({id:2,kind:'teacher_defeat',actor:501,target:0,amount:0,tick:920});
      BattleHUD.observe(state,config);BattleHUD.paint(state,config,me);
    });
    assert.equal(await page.locator('#boss-bars .boss-health').count(),1);
    assert.match(await page.locator('#battle-announcement').textContent(),/ПРЕПОДАВАТЕЛЬ ПОБЕЖДЁН/);
    await page.evaluate(()=>{state.run.projects=[0];BattleHUD.observe(state,config);});
    await page.waitForSelector('#battle-announcement[data-kind=project]');
    assert.match(await page.locator('#battle-announcement').textContent(),/НОВЫЙ ПРОЕКТ ГОТОВ/);
    await page.setViewportSize({width:1366,height:768});
    await page.evaluate(()=>{keys.add('Tab');drawSheet();});
    await page.waitForSelector('#controls');
    const sheet=page.locator('#controls');await sheet.hover();
    await page.mouse.wheel(0,800);
    await page.waitForFunction(()=>document.getElementById('controls').scrollTop>100);
    const scroll=await sheet.evaluate(el=>el.scrollTop);
    await page.evaluate(()=>{state.tick+=30;drawSheet();});
    assert.equal(await sheet.evaluate(el=>el.scrollTop),scroll);
    await captureReplay(page,path.join(out,'tab-scroll-intermission.png'));
    await page.evaluate(()=>{keys.delete('Tab');drawSheet();state.phase='practice';drawProgression();});
    assert.equal(await page.locator('#break').getAttribute('data-page'),'shop');
    assert.ok(await page.locator('[data-price="150"]').isDisabled());
    assert.ok(await page.locator('#vote-button').isVisible());
    assert.ok(await page.locator('#reward-button').isVisible());
    assert.deepEqual(errors,[]);
    fs.writeFileSync(path.join(out,'layout.json'),JSON.stringify(results,null,2)+'\n');
    console.log('PASS 8 player health rows, proportional HP + shield segments, two summon classes, 5 layouts (including 800×600 and 960×620), multi-boss phase and project notices, scrollable Tab during shop, persistent locked drawers');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
