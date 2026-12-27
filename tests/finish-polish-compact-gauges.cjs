// Real engine wave-35 packets, all eight class gauges in the actual canvas
// and CSS layout. The isolated UI pauses the frame clock for exact readings;
// the dense fixture is not human survival or physical GPU evidence.
const {chromium}=require('playwright'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const src=JSON.parse(fs.readFileSync(process.env.SESSION_MIXED_COMBAT,'utf8'));
const root=path.resolve(__dirname,'../public/v2'),out=process.env.SESSION_QA_OUTPUT||'tests/_browser/polish-compact-gauges';
fs.mkdirSync(out,{recursive:true});
const names=['Спамер','Автокомплит','Контекст','Оркестратор','Компилятор','Деплойер','Пушер','Патчер'];
const colors=['#fa6469','#5c9aff','#c490fe','#f8db62','#ff934b','#ff88be','#52dbc7','#66df8d'];
(async()=>{
 const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,args:['--no-sandbox','--use-angle=swiftshader','--enable-unsafe-swiftshader']});
 try{
  const variants=[['new',root]];
  if(process.env.SESSION_BASELINE_PUBLIC)variants.unshift(['old',path.join(process.env.SESSION_BASELINE_PUBLIC,'v2')]);
  const rows=[];
  for(const [version,dir] of variants){
   const page=await browser.newPage({viewport:{width:1366,height:768},deviceScaleFactor:1}),errors=[];
   page.on('pageerror',e=>errors.push(e.message));
   const html=fs.readFileSync(path.join(dir,'index.html'),'utf8').replace(/<script[^>]*><\/script>/g,'').replace(/<link[^>]*>/g,'');
   await page.route('http://game.test/**',r=>r.fulfill({contentType:'text/html',body:html}));
   await page.goto('http://game.test/');
   await page.addStyleTag({path:path.join(dir,'style.css')});
   await page.evaluate(({frame,welcome,names,colors})=>{
    window.$=id=>document.getElementById(id);
    window.state=frame;window.config=welcome;window.Scene={names,colors};window.me=state.players[0];
    window.activePhase=s=>!!s&&['practice','shop','countdown','reward','vote'].includes(s.phase);
    window.Comms={hints:s=>s};window.profiles=['Штурмовой','Тяжёлый','Снайпер','Диверсант'];
    window.orders=['Свободный бой','Следовать','Эскорт','Охрана'];
    window.structures=['Турель','Артиллерия','Лазер','Станция','Генератор','Перехватчик','Узел','Стена','Сервер'];
    $('hud').hidden=false;$('gauges').hidden=false;$('status').hidden=true;$('hint').textContent='';
    $('time').textContent='Волна 35/36';$('boss').textContent='Врагов '+frame.run.remaining;
   },{...src.hits,names,colors});
   for(const file of ['combat-feedback.js','hud.js','gauges.js'])await page.addScriptTag({path:path.join(dir,file)});
   for(const [width,height] of version==='old'?[[800,600],[1366,768]]:[[800,600],[960,620],[1145,720],[1366,768],[1920,1080]]){
    await page.setViewportSize({width,height});
    await page.waitForFunction(w=>innerWidth===w,width);
    for(let i=0;i<8;i++){
     const v=await page.evaluate(i=>{
      me=state.players.find(p=>p.class===i);config.id=me.id;
      BattleHUD.paint(state,config,me);
      const canvas=$('gauges'),ctx=canvas.getContext('2d'),old=ctx.fillText,texts=[];
      ctx.fillText=function(str,x,y,max){
       const width=this.measureText(str).width,px=parseFloat(this.font.match(/(\d+(?:\.\d+)?)px/)?.[1]||0);
       texts.push({str,x,y,px,width,max:max??width,align:this.textAlign});
       return old.apply(this,arguments);
      };
      try{Gauges.sync(state,me,'Actual class '+i);Gauges.paint(1e8,state,me,config.hz,false);}finally{ctx.fillText=old;}
      const rect=id=>$(id).getBoundingClientRect().toJSON(),g=rect('gauges'),factor=g.width/canvas.width;
      const metrics=texts.map(t=>({...t,effective:t.px*factor*Math.min(1,t.max/Math.max(1,t.width))}));
      return {i,tick:state.tick,g,health:rect('player'),squad:rect('squad-status'),map:rect('minimap'),
        backing:[canvas.width,canvas.height],texts:metrics,png:canvas.toDataURL(),gauge:me.gauges,ammo:me.ammo,missiles:me.missiles,stock:me.kit.stock,aura:me.aura};
     },i);
     assert.equal(v.tick,src.hits.frame.tick);
     assert.ok(v.g.width>0&&v.g.height>0&&v.health.bottom<=v.g.top+.5&&v.squad.right<=v.g.left+.5&&v.map.left>=v.g.right-.5,JSON.stringify({version,width,i,g:v.g,health:v.health,squad:v.squad,map:v.map}));
     const compact=version==='new'&&width<=1145;
     if(compact){
      assert.ok(Math.abs(v.g.height-136)<.5&&Math.abs(v.g.width-v.backing[0])<1.1,JSON.stringify(v.g));
      const tooSmall=v.texts.filter(t=>t.effective<10.45);
      assert.deepEqual(tooSmall,[],'unreadably compressed compact text at '+width+' class '+i);
      assert.ok(v.texts.every(t=>t.y>=10&&t.y<=v.backing[1]-3),JSON.stringify(v.texts));
      const labels=v.texts.map(t=>t.str);
      const contains=s=>labels.some(l=>l.includes(s));
      if(i===0||i===7)assert.ok(contains(v.ammo+' / '+v.gauge.cap));
      if(i===7)assert.ok(contains(v.gauge.experiment.join(' / '))&&contains('ПКМ')&&contains('ЛКМ'));
      if(i===1)assert.ok(contains(v.missiles+' / '+(v.missiles+v.gauge.bars.length)));
      if([3,5,6].includes(i))assert.ok(contains(v.stock+' / '+(v.stock+v.gauge.bars.length)));
      if([1,3,5,6].includes(i))for(const pair of v.gauge.bars.slice(0,12)){
       const secs=Math.max(.1,(pair[1]-v.tick)/64).toFixed(1)+' с';
       assert.ok(contains(secs),'missing actual independent timer '+secs+' class '+i);
      }
     }
     if(version==='new'&&width===1366&&variants.length===2){
      const old=rows.find(r=>r.version==='old'&&r.width===width&&r.i===i);
      assert.equal(v.png,old.png,'wide class canvas changed '+i);
     }
     fs.writeFileSync(path.join(out,version+'-'+width+'-'+i+'.png'),Buffer.from(v.png.split(',')[1],'base64'));
     rows.push({version,width,height,...v});
    }
   }
   assert.deepEqual(errors,[]);await page.close();
  }
  // Controlled checks on actual inputs and captured UI numbers. Pixel
  // evidence is saved separately, don't duplicate its base64 in the report.
  fs.writeFileSync(path.join(out,'layout-witness.json'),JSON.stringify(rows.map(({png,...r})=>r),null,2)+'\n');
  console.log('PASS actual eight-class compact gauges'+(variants.length===2?' and wide pixel equality':''),rows.length);
 }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
