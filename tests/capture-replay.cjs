// Take a picture of the already verified replay frame. On the Windows software
// GPU, continuous full-canvas repainting can starve compositor screenshot
// requests (two runs hung after fonts loaded). Stop scheduling new animation
// frames after the asserted paint, leave pixels and state intact, then resume.
async function captureReplay(page,path){
  await page.evaluate(()=>{
    const native=window.requestAnimationFrame;
    const queue=[];
    window.requestAnimationFrame=callback=>{queue.push(callback);return 0;};
    window.__resumeReplayCapture=()=>{
      window.requestAnimationFrame=native;
      delete window.__resumeReplayCapture;
      for(const callback of queue)native.call(window,callback);
    };
  });
  try{
    await page.screenshot({path,timeout:90000});
  }finally{
    await page.evaluate(()=>window.__resumeReplayCapture?.());
  }
}
module.exports={captureReplay};
