// Fast isolated browser UI regression. Real campaign authority, transaction,
// reconnect, and ticking with the drawer open are covered by v2.cjs and Rust.
const {chromium}=require('playwright');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const root=path.resolve(__dirname,'..');
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.SESSION_CHROMIUM,headless:true,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader','--no-sandbox']});
  try{
    const page=await browser.newPage({viewport:{width:1366,height:768}});
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    const html=fs.readFileSync(path.join(root,'public/v2/index.html'),'utf8')
      .replace(/<script[^>]*><\/script>/g,'').replace(/<link[^>]*>/g,'');
    await page.route('http://game.test/**',r=>r.fulfill({contentType:'text/html',body:html}));
    await page.goto('http://game.test/');
    await page.addStyleTag({path:path.join(root,'public/v2/style.css')});
    await page.evaluate(()=>{
      window.replay=false;window.activePhase=s=>!!s&&['practice','shop','countdown','vote','reward'].includes(s.phase);
      window.state={session:2,phase:'shop',mode:'campaign',wave:3,tick:320,
        run:{left:45*64,vote_wave:3,vote_left:20*64,ballot:[0,1,2],projects:[]}};
      window.me={id:1,class:0,wallet:150,last_tx:0,levels:{},confirmed:false,vote:null,online:true,
        offer:{id:5,choices:['t1','t2','t3'],source:'wave',wave:3,expires_at:320+45*64,queued:0}};
      state.players=[me];
      window.Scene={names:['Спамер']};
      window.config={hz:64,playable:Array.from({length:5},(_,i)=>({id:'t'+(i+1),name:'Талант '+(i+1),effect:'Действие',rarity:'C',scope:'common'})),
        projects:Array.from({length:3},(_,i)=>({name:'Проект '+(i+1),effect:'Действие'}))};
      window.talentEffect=data=>data.effect;
      window.clearInput=()=>{};window.input=()=>{};
      window.commands=[];window.command=(op,fields)=>commands.push({op,...fields});
      document.getElementById('status').hidden=true;
    });
    for(const file of ['comms.js','progression.js'])await page.addScriptTag({path:path.join(root,'public/v2',file)});
    await page.evaluate(()=>{
      // Actual index.html loads progression.js before client.js defines $.
      window.$=id=>document.getElementById(id);
      window.addEventListener('keydown',e=>Comms.keyboard(e));
      drawProgression();
    });
    assert.equal(await page.locator('#break').getAttribute('data-page'),'shop');
    const box=await page.locator('#break').boundingBox();
    assert.ok(box.width>=360&&box.width<=430&&box.height<=768*.65);
    assert.ok(await page.locator('[data-price="150"]').isDisabled());
    assert.equal(await page.textContent('#buy-150'),'Ждёт награда');
    await page.evaluate(()=>{window.savedOffer=me.offer;me.offer=null;drawProgression();});
    assert.equal(await page.textContent('#buy-150'),'Купить');
    assert.equal(await page.textContent('#buy-500'),'Не хватает 350 ₽');
    await page.selectOption('#focus','attack');
    await page.evaluate(()=>{me.wallet=375;drawProgression();});
    assert.equal(await page.textContent('#buy-500'),'Не хватает 125 ₽');
    assert.equal(await page.inputValue('#focus'),'attack');
    await page.evaluate(()=>{me.wallet=150;me.offer=savedOffer;drawProgression();});
    await page.setViewportSize({width:390,height:720});
    await page.evaluate(()=>{$('break').scrollTop=$('break').scrollHeight;});
    assert.ok(await page.evaluate(()=>{
      const panel=$('break'),seconds=$('seconds').getBoundingClientRect();
      return panel.scrollTop>0&&seconds.top>=panel.getBoundingClientRect().top&&
        seconds.bottom<=panel.getBoundingClientRect().bottom&&panel.scrollWidth<=panel.clientWidth+1;
    }),'the shop countdown stays readable after scrolling');
    await page.setViewportSize({width:1366,height:768});
    await page.keyboard.press('KeyC');
    await page.waitForSelector('#break[data-page=reward]');
    assert.equal(await page.locator('#decisions button').count(),3);
    await page.keyboard.press('KeyC');
    await page.waitForSelector('#break[data-page=shop]');
    await page.keyboard.press('Escape');
    await page.waitForSelector('#break',{state:'hidden'});
    await page.evaluate(()=>drawProgression());
    assert.ok(!(await page.locator('#break').isVisible()),'routine updates must not reopen a collapsed drawer');
    await page.click('#shop-button');
    await page.click('#proceed');
    assert.deepEqual(await page.evaluate(()=>commands.at(-1)),{op:'continue',wave:3});
    await page.evaluate(()=>{
      state.phase='practice';state.wave=4;drawProgression();
    });
    await page.waitForSelector('#break[data-page=shop]');
    assert.ok(await page.locator('[data-price="150"]').isDisabled());
    assert.ok(await page.locator('#shop-button').isVisible());
    assert.ok(await page.locator('#vote-button').isVisible());
    await page.click('#vote-button');
    await page.keyboard.press('Digit1');
    assert.deepEqual(await page.evaluate(()=>commands.at(-1)),{op:'vote',wave:3,project:0});
    await page.keyboard.press('KeyC');
    await page.locator('#decisions .choice-row').first().locator('summary').click();
    assert.ok(await page.locator('#decisions .choice-row').first().locator('.choice-body').isVisible());
    assert.ok(await page.evaluate(()=>{
      const previous=$('decisions').querySelector('.pick');
      me.wallet+=10;state.tick+=64;drawProgression();
      return previous===$('decisions').querySelector('.pick')&&$('decisions').querySelector('details').open;
    }),'combat telemetry changes must not replace the card or close its details');
    await page.keyboard.press('Digit1');
    assert.deepEqual(await page.evaluate(()=>commands.at(-1)),{op:'choose',offer:5,talent:'t1'});
    await page.evaluate(()=>{
      me.offer={id:6,choices:['t1','t2','t3','t4','t5'],source:'boss',wave:4,expires_at:400+45*64,queued:0};
      state.phase='shop';state.wave=4;state.run.ballot=[];state.run.vote_wave=0;drawProgression();
      state.phase='practice';state.wave=5;drawProgression();
    });
    await page.waitForSelector('#break[data-page=reward]');
    assert.equal(await page.locator('#decisions button').count(),5);
    await page.evaluate(()=>{config.playable[0].rarity='L';config.playable[0].name='Легендарный талант';lastDesk='';drawProgression();});
    for(const width of [390,700,760,960]){
      await page.setViewportSize({width,height:720});
      const size=await page.evaluate(()=>({main:document.querySelector('.choice-main').clientWidth,
        extra:$('break').scrollWidth-$('break').clientWidth}));
      assert.ok(size.main>=90&&size.extra<=1,JSON.stringify({width,size}));
    }
    await page.setViewportSize({width:1366,height:768});
    await page.keyboard.press('Escape');
    await page.waitForSelector('#break',{state:'hidden'});
    // Paid offers never disappear when the purchase window closes.
    await page.evaluate(()=>{
      me.offer={id:7,choices:['t1','t2','t3'],source:'shop',wave:5,queued:0};
      drawProgression();
    });
    await page.click('#shop-button');
    assert.ok(await page.locator('[data-price="150"]').isDisabled());
    await page.locator('.shop-pending').click();
    assert.match(await page.locator('#seconds').textContent(),/Без срока/);
    await page.keyboard.press('Digit2');
    assert.deepEqual(await page.evaluate(()=>commands.at(-1)),{op:'choose',offer:7,talent:'t2'});
    await page.keyboard.press('Escape');
    await page.waitForSelector('#break',{state:'hidden'});
    const n=await page.evaluate(()=>commands.length);
    await page.keyboard.press('Digit1');
    assert.equal(await page.evaluate(()=>commands.length),n,'closed tray must not consume choice keys');
    assert.deepEqual(errors,[]);
    console.log('PASS wider edge shop, read-only tabs during combat, nonmodal ballot and persistent paid drawer');
  }finally{await browser.close();}
})().catch(err=>{console.error(err);process.exit(1);});
