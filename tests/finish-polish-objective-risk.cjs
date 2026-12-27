// Exact server snapshots from controlled real active/cancelled warnings,
// including the real Dbelephant attack, both renderers and wire clearing.
const {chromium}=require('playwright'),{spawn}=require('node:child_process'),{once}=require('node:events');
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const restore=require('../public/v2/snapshot.js');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-objective-risk';
const dir=process.env.SESSION_RISK_DIR;
fs.mkdirSync(out,{recursive:true});
const twin=JSON.parse(fs.readFileSync(path.join(dir,'objective-risk-twin.json'),'utf8'));
const elephant=JSON.parse(fs.readFileSync(path.join(dir,'objective-risk-elephant.json'),'utf8'));
const delta=restore(twin.before,twin.delta,twin.welcome.hz);
assert.deepEqual(delta.objective_risks,twin.during.objective_risks);
const cleared=restore(delta,twin.clear_delta,twin.welcome.hz);
assert.ok(cleared&&!('objective_risks'in cleared),'omitted risk on authoritative delta must clear old alerts');
assert.ok(!('objective_risks'in twin.recovery));
(async()=>{
  const server=spawn(path.resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const rows=[];
    for(const renderer of ['webgl2','canvas2d'])for(const [caseName,witness,keys] of [['twin',twin,['before','during','cleared']],['elephant',elephant,['before','after']]]){
      const frames=keys.map(key=>({...witness[key],replay_label:caseName+'-'+key}));
      const page=await browser.newPage({viewport:{width:1366,height:768}}),errors=[];
      page.on('pageerror',e=>errors.push(e.message));
      await page.route('**/replay.json',r=>r.fulfill({json:[witness.welcome,...frames]}));
      await page.goto(url+'?replay'+(renderer==='canvas2d'?'&canvas':''));
      await page.waitForFunction(renderer=>G.render.mode===renderer&&lastFrame>0,renderer,{polling:25});
      for(const [i,frame] of frames.entries()){
        await page.selectOption('#frame',{index:i});
        await page.waitForFunction(label=>state.replay_label===label,frame.replay_label,{polling:25});
        // A world bearing should be visible, not behind the actual HUD.
        // Capture the real arrow submission in screen space, independent
        // of the rendering backend and the HUD implementation.
        const inspectBearings=()=>page.evaluate(()=>{
          const R=G.render,old=R.spr,arrows=[];let locators=0;
          R.spr=function(sprite,x,y,w,h,angle,col,...rest){
            if(sprite?.name==='arrow'&&col?.css==='#ffd166')arrows.push({x,y,w,angle});
            if(sprite?.name==='selfFocus')locators++;
            return old.call(this,sprite,x,y,w,h,angle,col,...rest);
          };
          try{Scene.paint(config,{...state},me);}finally{R.spr=old;}
          if(locators)throw Error('Sparse risk fixture unexpectedly drew personal dense locator');
          const panels=[...document.querySelectorAll('header,#squad-status,#timing,#boss-bars,#progress-tools,#break,#player,#gauges,#minimap,#hint,#replay,#battle-announcement')].map(n=>n.getBoundingClientRect()).filter(r=>r.width>0&&r.height>0);
          return arrows.map(a=>{
            const x=(a.x-R.camX)*Scene.scale,y=(a.y-R.camY)*Scene.scale;
            const clear=panels.every(r=>x+14<r.left||x-14>r.right||y+14<r.top||y-14>r.bottom);
            const target=state.objectives.filter(o=>o.critical).find(o=>Math.abs(Math.atan2(o.y-me.y,o.x-me.x)-a.angle)<.00001);
            const cross=target?Math.abs((a.x-me.x)*(target.y-me.y)-(a.y-me.y)*(target.x-me.x))/Math.hypot(target.x-me.x,target.y-me.y):null;
            return {x,y,clear,target:target?.id,cross};
          });
        });
        const result=await page.evaluate(()=>{
          const R=G.render,previous=R.number,seen=[];
          R.number=function(str,x,y,size,col,alpha){
            if(col.css==='#ffd166')seen.push({str,x,y});
            return previous.apply(this,arguments);
          };
          const mini=document.getElementById('minimap').getContext('2d'),stroke=mini.stroke,minimap=[];
          mini.stroke=function(){if(this.strokeStyle==='#ffd166')minimap.push(true);return stroke.apply(this,arguments);};
          let png;
          try{Scene.paint(config,{...state},me);png=R.canvas.toDataURL('image/png');}finally{R.number=previous;mini.stroke=stroke;}
          return {seen,minimap:minimap.length,png,
            cards:[...document.querySelectorAll('#developer .health-row')].map(r=>({
              name:r.querySelector('.health-label strong').textContent,risk:r.querySelector('.goal-risk').hidden?null:r.querySelector('.goal-risk').textContent,
              title:r.querySelector('.goal-risk').title,impact:r.dataset.impact,health:r.querySelector('.hp-track').getAttribute('aria-valuenow')})),
            team:[...document.querySelectorAll('#team .health-row')].length};
        });
        const expected=frame.objective_risks||[];
        assert.equal(result.cards.filter(c=>c.risk).length,expected.length);
        assert.equal(result.seen.length,expected.length,'world must render one exact timer for each risk target');
        assert.equal(result.minimap,expected.length,'minimap must render one warning rim per critical goal');
        for(const [j,o] of frame.objectives.filter(o=>o.critical).entries()){
          const card=result.cards[j],r=expected.find(r=>r.target===o.id);
          assert.equal(Number(card.health),Math.max(0,Math.ceil(o.hp)));
          if(r){
            const seconds=(Math.ceil((r.at-frame.tick)*10/witness.welcome.hz)/10).toFixed(1);
            const source=witness.welcome.roster.find(p=>p.key===r.art)?.name||r.art;
            assert.ok(card.risk.includes(seconds.replace('.',',')+' с'));
            assert.ok(card.risk.includes(source));
            assert.ok(result.seen.some(s=>s.str===seconds));
          }
        }
        if(caseName==='twin'&&keys[i]==='during')assert.equal(result.cards[0].impact,'hostile','upcoming exposure and actual damage both remain visible');
        if(caseName==='twin'&&expected.length){
          result.bearings=await inspectBearings();
          assert.deepEqual(result.bearings.map(a=>a.target).sort(),expected.map(a=>a.target).sort());
          assert.ok(result.bearings.every(a=>a.clear&&a.cross<.001),JSON.stringify(result.bearings));
        }

        fs.writeFileSync(path.join(out,renderer+'-'+frame.replay_label+'-arena.png'),Buffer.from(result.png.split(',')[1],'base64'));
        delete result.png;
        await captureReplay(page,path.join(out,renderer+'-'+frame.replay_label+'-hud.png'));
        if(caseName==='twin'&&keys[i]==='before'){
          await page.setViewportSize({width:800,height:600});
          await page.waitForFunction(()=>innerWidth===800);
          const fit=await page.evaluate(()=>{
            const b=$('squad-status').getBoundingClientRect(),rs=[...document.querySelectorAll('#team .health-row')];
            const gauge=$('gauges').getBoundingClientRect(),map=$('minimap').getBoundingClientRect();
            return {count:rs.length,bottom:rs.at(-1).getBoundingClientRect().bottom,clip:b.bottom,
              gaugeLeft:gauge.left,gaugeRight:gauge.right,squadRight:b.right,mapLeft:map.left};
          });
          assert.equal(fit.count,8);
          assert.ok(fit.bottom<=fit.clip+1&&fit.gaugeLeft>=fit.squadRight-1&&fit.gaugeRight<=fit.mapLeft+1,JSON.stringify(fit));
          const bearings=await inspectBearings();
          assert.ok(bearings.length===2&&bearings.every(a=>a.clear&&a.cross<.001),JSON.stringify(bearings));
          fit.bearings=bearings;
          await captureReplay(page,path.join(out,renderer+'-twin-narrow.png'));
          await page.setViewportSize({width:1366,height:768});
          result.narrow=fit;
        }
        rows.push({renderer,case:frame.replay_label,tick:frame.tick,expected,result});
      }
      assert.deepEqual(errors,[]);await page.close();
    }
    fs.writeFileSync(path.join(out,'objective-risk-visual.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS actual warning overlap, wire clear/reconnect, two goals and real elephant, both renderers; all 8 rows fit');
  }finally{await browser?.close();server.kill();}
})().catch(e=>{console.error(e);process.exitCode=1;});
