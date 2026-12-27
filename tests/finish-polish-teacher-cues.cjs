// Actual engine packets from nine teacher schedulers. No authored casts,
// synthetic HP values, or invented target geometry in the browser.
const {chromium}=require('playwright');
const {spawn}=require('node:child_process');
const {once}=require('node:events');
const {resolve,join}=require('node:path');
const fs=require('node:fs'),assert=require('node:assert/strict');
const {captureReplay}=require('./capture-replay.cjs');
const out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-teacher-cues';
fs.mkdirSync(out,{recursive:true});
const source=JSON.parse(fs.readFileSync(process.env.SESSION_TEACHER_CUES,'utf8'));
assert.equal(source.teachers.length,9);
const expected={volley:'Залп',zone:'Зона',formation:'Призыв',special:'Манёвр',exam:'Экзамен'};
const colors={volley:'#ffce8b',zone:'#ff9586',formation:'#9ae8dd',special:'#dcafff',exam:'#efb4ff'};
const cases=source.teachers.flatMap(t=>[{teacher:t.teacher,frame:{...t.frame,replay_label:t.teacher},checks:t.validated_due},...Object.entries(t.examples||{}).map(([kind,f])=>({teacher:t.teacher,frame:{...f,replay_label:t.teacher+'-'+kind},checks:t.validated_due}))]);
const frames=cases.map(c=>c.frame);
const replay=[source.teachers[0].welcome,...frames];
(async()=>{
  const server=spawn(resolve(process.argv[2]),['127.0.0.1:0'],{cwd:process.argv[3]||process.cwd(),windowsHide:true});
  let browser;
  try{
    const url=(await once(server.stdout,'data'))[0].toString().trim().split(' ').pop();
    browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
    const rows=[];
    for(const renderer of ['webgl2','canvas2d']){
      const page=await browser.newPage({viewport:{width:1366,height:768}});const errors=[];
      page.on('pageerror',e=>errors.push(e.message));
      await page.route('**/replay.json',r=>r.fulfill({json:replay}));
      await page.goto(url+'?replay'+(renderer==='canvas2d'?'&canvas':''));
      await page.waitForFunction(mode=>G.render.mode===mode&&lastFrame>0,renderer);
      for(const [i,frame] of frames.entries()){
        await page.selectOption('#frame',{index:i});
        await page.waitForFunction(label=>state.replay_label===label,frame.replay_label,{polling:25});
        const boss=frame.bosses.find(b=>b.hp>0),cue=boss.casts[0],seconds=(Math.ceil((cue.at-frame.tick)*10/64)/10).toFixed(1);
        assert.ok(cue.at>frame.tick&&cue.at-frame.tick<=64);
        const duplicate=frame.threats.some(t=>t.source===boss.id&&t.active===cue.at&&t.fade===t.active);
        const result=await page.evaluate(({kind,color,seconds})=>{
          const R=G.render,original=R.number,seen=[],other=[];
          R.number=function(str,x,y,size,col,alpha){if(str===seconds){if(col.css===color)seen.push({str,x,y,color:col.css});else other.push({str,x,y,color:col.css});}return original.apply(this,arguments);};
          let png;
          try{Scene.paint(config,state,me);png=R.canvas.toDataURL('image/png');}finally{R.number=original;}
          const bar=document.querySelector('#boss-bars .boss-health');
          const chip=bar.querySelector('.boss-cast:not([hidden])');
          return {seen,other,png,chip:chip?.textContent,kind:chip?.dataset.kind,hp:bar.querySelector('.boss-track')?.getAttribute('aria-valuenow'),phase:bar.querySelector('.phase-label')?.textContent};
        },{kind:cue.kind,color:colors[cue.kind],seconds});
        assert.equal(result.kind,cue.kind);
        assert.equal(result.chip,expected[cue.kind]+' · '+seconds.replace('.',',')+' с');
        assert.equal(Number(result.hp),Math.ceil(boss.hp));
        assert.ok(result.phase.includes('ФАЗА'));
        if(duplicate)assert.equal(result.seen.length,0,'identical real radial warning does not receive duplicate source timer');
        else assert.ok(result.seen.some(s=>Math.abs(s.x-boss.x)<.05),'actual source timer rendered');
        fs.writeFileSync(join(out,renderer+'-'+frame.replay_label+'-arena.png'),Buffer.from(result.png.split(',')[1],'base64'));
        delete result.png;
        if(['shizik','bezumets','chistoe_zlo','shizik-zone','shizik-formation','bezumets-special'].includes(frame.replay_label))await captureReplay(page,join(out,renderer+'-'+frame.replay_label+'-hud.png'));
        rows.push({renderer,teacher:cases[i].teacher,label:frame.replay_label,tick:frame.tick,serverCue:cue,checks:cases[i].checks,duplicateWarning:duplicate,result});
      }
      assert.deepEqual(errors,[]);
      await page.close();
    }
    assert.equal(rows.length,frames.length*2);
    assert.equal(new Set(rows.map(r=>r.serverCue.kind)).size,5);
    assert.equal(new Set(rows.map(r=>r.teacher)).size,9);
    fs.writeFileSync(join(out,'teacher-cue-witness.json'),JSON.stringify(rows,null,2)+'\n');
    console.log('PASS actual authoritative teacher clock cues: 9 teachers, 2 renderers, all exact packets');
  }finally{await browser?.close();server.kill();}
})().catch(err=>{console.error(err);process.exitCode=1});
