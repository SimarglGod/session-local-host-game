"""Real browser regression using only Python stdlib and the browser's CDP."""
import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from urllib.parse import urlparse
from nettest import WS

ROOT=Path(__file__).resolve().parents[1]

def wait(fn, timeout=30):
    end=time.monotonic()+timeout
    while time.monotonic()<end:
        try:
            value=fn()
            if value:
                return value
        except (OSError, ValueError, KeyError):
            pass
        time.sleep(0.05)
    raise AssertionError("Timed out: "+str(fn))

def get(url):
    with urllib.request.urlopen(url,timeout=2) as r:
        return json.load(r)

class CDP:
    def __init__(self,url):
        u=urlparse(url)
        self.ws=WS(u.hostname,u.port,u.path)
        self.seq=0
    def call(self,method,**params):
        self.seq+=1
        seq=self.seq
        self.ws.send({"id":seq,"method":method,"params":params})
        while True:
            op,data=self.ws.recv()
            if op!=1:
                continue
            m=json.loads(data)
            if m.get("id")==seq:
                if "error" in m:
                    raise AssertionError(m["error"])
                return m.get("result",{})
    def evaluate(self,expr):
        r=self.call("Runtime.evaluate",expression=expr,returnByValue=True,awaitPromise=True)
        if "exceptionDetails" in r:
            raise AssertionError(r["exceptionDetails"])
        return r.get("result",{}).get("value")
    def key(self,key,code,vk):
        self.call("Input.dispatchKeyEvent",type="keyDown",key=key,code=code,windowsVirtualKeyCode=vk)
        self.call("Input.dispatchKeyEvent",type="keyUp",key=key,code=code,windowsVirtualKeyCode=vk)
    def click(self,selector):
        q=json.dumps(selector)
        coords=self.evaluate("(()=>{const e=document.querySelector("+q+");if(!e)return null;e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()")
        assert coords, selector
        x,y=coords
        for kind in ("mousePressed","mouseReleased"):
            self.call("Input.dispatchMouseEvent",type=kind,x=x,y=y,button="left",clickCount=1)

def main():
    chrome=os.environ.get("CHROME") or next((p for name in ("google-chrome","chromium","chromium-browser","chrome") if (p:=shutil.which(name))),None)
    if not chrome:
        raise SystemExit("Chrome/Chromium executable required (set CHROME)")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        import socket
        with socket.socket() as s:
            s.bind(("127.0.0.1",0))
            port=s.getsockname()[1]
        url="http://127.0.0.1:"+str(port)
        server=subprocess.Popen([sys.executable,"-u","server.py",str(port),"--bind","127.0.0.1","--mode","sandbox"],cwd=ROOT,stdout=subprocess.DEVNULL)
        browser=None
        c=None
        try:
            wait(lambda:get(url+"/status"))
            browser=subprocess.Popen([chrome,"--headless=new","--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader","--remote-debugging-port=0","--user-data-dir="+profile,"--window-size=1280,900","about:blank"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            devport=wait(lambda:Path(profile,"DevToolsActivePort").read_text().splitlines()[0])
            page=wait(lambda:next((x for x in get("http://127.0.0.1:"+devport+"/json/list") if x["type"]=="page"),None))
            c=CDP(page["webSocketDebuggerUrl"])
            renderer = os.environ.get("SESSION_RENDERER", "webgl2")
            assert renderer in ("webgl2", "canvas2d")
            c.call("Page.addScriptToEvaluateOnNewDocument", source=
                   "localStorage.setItem('sess_renderer', " + json.dumps("2d" if renderer == "canvas2d" else "gl") + ");")
            c.call("Page.navigate",url=url)
            wait(lambda:c.evaluate("!!(window.G && G.ui && G.ui.defs && G.net.connected)"))
            # A first navigation may run before the origin's storage is available.
            if c.evaluate("G.render.mode") != renderer:
                c.evaluate("localStorage.setItem('sess_renderer', " + json.dumps("2d" if renderer == "canvas2d" else "gl") + ")")
                c.call("Page.reload")
                wait(lambda:c.evaluate("!!(window.G && G.ui && G.ui.defs && G.net.connected)"))
            # High-DPI preset must shrink only the backing buffer, not CSS/input geometry.
            c.call("Emulation.setDeviceMetricsOverride", width=1280, height=900, deviceScaleFactor=2, mobile=False)
            c.key("Escape", "Escape", 27)
            c.click("[data-preset='low']")
            assert c.evaluate("G.ui.graphicsPreset()") == 'low'
            assert c.evaluate("[G.render.canvas.width,G.render.canvas.height]") == [960, 675]
            assert c.evaluate("Math.round(G.render.canvas.getBoundingClientRect().width)") == 1280
            c.evaluate("G.input.mouse.x=640;G.input.mouse.y=450")
            assert c.evaluate("(()=>{const p=G.input.cursor();return Math.abs(p[0]-(G.cam.x+G.cam.vw/2))<.01&&Math.abs(p[1]-(G.cam.y+G.cam.vh/2))<.01})()")
            c.evaluate("(()=>{const e=document.querySelector('[data-k=fps]');e.value='30';e.dispatchEvent(new Event('input',{bubbles:true}))})()")
            assert c.evaluate("G.ui.set.fps") == 30
            assert c.evaluate("G.ui.graphicsPreset()") == 'custom'
            c.evaluate("(()=>{const e=document.querySelector('[data-k=renderScale]');e.value='.8';e.dispatchEvent(new Event('input',{bubbles:true}))})()")
            c.call("Page.reload")
            wait(lambda:c.evaluate("!!(window.G && G.ui && G.ui.defs && G.net.connected)"))
            assert c.evaluate("[G.ui.set.fps,G.ui.set.renderScale]") == [30, .8]
            assert c.evaluate("G.render.canvas.width") == 1024
            c.key("Escape", "Escape", 27)
            c.click("[data-preset='normal']")
            assert c.evaluate("G.render.canvas.width") == 2560
            c.click("[data-preset='low']")
            c.click("#setclose")
            c.evaluate("document.querySelector('#name').value='QA'; document.querySelector('#cls [data-c=spammer]').click()")
            c.click("#joinbtn")
            wait(lambda:c.evaluate("G.ui.joined && G.net.me===G.ui.host"))
            c.click("#startbtn")
            wait(lambda:c.evaluate("G.world.phase===2 && G.world.players.has(G.net.me)"))
            assert c.evaluate("G.ui.defs.timing.simulationHz") == 64
            assert c.evaluate("G.render.mode") == renderer
            capture = os.environ.get("SESSION_CAPTURE")
            if capture:
                path = ROOT / "tests" / "_browser" / (capture + "-" + renderer + ".png")
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(base64.b64decode(c.call("Page.captureScreenshot", format="png")["data"]))
            wait(lambda:c.evaluate("G.ui.you?.skills?.length>0"))
            assert c.evaluate("Object.keys(G.ui.defs.skills).length") == 8
            c.click("#skill-help-button")
            wait(lambda:c.evaluate("!document.querySelector('#skill-help').classList.contains('hidden')"))
            assert c.evaluate("document.querySelectorAll('#skill-help article').length") == 3
            assert c.evaluate("document.querySelector('#skill-help').textContent.includes('Перезарядка')")
            c.click("#skill-help-close")
            c.key("Shift", "ShiftLeft", 16)
            wait(lambda:c.evaluate("G.world.players.get(G.net.me).cdS>0"))
            wait(lambda:c.evaluate("parseFloat(document.querySelector('#ab-shift i').style.width)>0"))
            assert c.evaluate("document.querySelector('#ab-shift .skill-short').style.width==='' ")
            visible="!document.querySelector('#cards').classList.contains('hidden')"
            c.key("c","KeyC",67)
            wait(lambda:c.evaluate(visible))
            assert c.evaluate("document.querySelector('#cards').textContent.includes('Пока нет наград')")
            c.key("c","KeyC",67)
            wait(lambda:not c.evaluate(visible))
            c.click("#reward-button")
            wait(lambda:c.evaluate(visible))
            c.click("#cards .close-cards")
            wait(lambda:not c.evaluate(visible))
            c.evaluate("G.net.send({t:'sbx',cmd:'money',n:500})")
            wait(lambda:c.evaluate("G.world.players.get(G.net.me).wallet>=500"))
            c.click("#shop-button")
            assert c.evaluate("[...document.querySelectorAll('#break .pack i')].map(e=>Number(e.textContent))") == c.evaluate("G.ui.defs.economy.prices")
            c.click("#break [data-p='0']")
            wait(lambda:c.evaluate("G.ui.reward?.src==='shop0'"))
            c.click("#break [data-act='close-shop']")
            c.key("c","KeyC",67)
            wait(lambda:c.evaluate("G.ui.cards?.length>0"))
            c.key("1","Digit1",49)
            wait(lambda:c.evaluate("G.ui.you.ups.length>0 && !G.ui.reward"))
            for stage in range(1, 10):
                c.evaluate("G.net.send({t:'sbx',cmd:'boss',stage:" + str(stage) + "})")
                wait(lambda:c.evaluate("document.querySelectorAll('#bosses .boss').length===1"))
                assert c.evaluate("(()=>{const b=document.querySelector('#bosses').getBoundingClientRect(),r=document.querySelector('#reward-button').getBoundingClientRect();return r.top>=b.bottom && r.height>0})()"), 'Reward button overlaps boss HUD'
                if capture:
                    path = ROOT / 'tests' / '_browser' / (capture + '-boss-' + str(stage) + '-' + renderer + '.png')
                    path.write_bytes(base64.b64decode(c.call('Page.captureScreenshot', format='png')['data']))
                c.evaluate("G.net.send({t:'sbx',cmd:'defeat_enemy',id:[...G.world.enemies.values()].find(e=>e.fl&2).id})")
                wait(lambda:c.evaluate("document.querySelectorAll('#bosses .boss').length===0"))
            assert c.evaluate("(()=>{const p=G.world.players.get(G.net.me), old=p.fl;p.fl=2;G.ui.syncCombatHud();const shown=!document.querySelector('#downed').classList.contains('hidden');p.fl=old&~3;G.ui.syncCombatHud();const hidden=document.querySelector('#downed').classList.contains('hidden');p.fl=old;return shown&&hidden})()")
            assert get(url+"/status")["errors"]==0
            print("Browser: C, click, shop, boss HUD, revive HUD, 64 Hz passed")
        finally:
            if c:
                try:
                    c.call('Browser.close')
                except (OSError, EOFError, RuntimeError, AssertionError):
                    pass  # Chrome may close the DevTools socket before acknowledging shutdown.
                finally:
                    c.ws.close()
            if browser and browser.poll() is None:
                try:
                    browser.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    pass
            for p in (browser,server):
                if p and p.poll() is None:
                    p.terminate()
                    try:
                        p.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        p.kill()
                        p.wait()
if __name__=="__main__":
    main()
