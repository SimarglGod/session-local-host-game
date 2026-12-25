'use strict';
// Advance a deadline, not the last accepted callback. Rounding each frame
// up to a whole display interval would turn a 60 cap into 48 FPS on 144 Hz
// and can intermittently skip a 60 Hz refresh. The simulation rate is separate.
class FramePacer {
  constructor(){this.reset();}
  reset(){this.next=null;this.interval=0;this.last=-Infinity;}
  due(t,interval){
    if(!(interval>0)||!Number.isFinite(t)||t<=this.last)return false;
    if(this.next===null||interval!==this.interval||t-this.next>interval*3){
      this.interval=interval;this.next=t+interval;this.last=t;return true;
    }
    if(t+Math.min(0.8,interval*0.05)<this.next)return false;
    this.next+=interval;
    // Drop missed display deadlines rather than drawing a burst to catch up.
    if(this.next<=t)this.next+=Math.floor((t-this.next)/interval+1)*interval;
    this.last=t;return true;
  }
}
if(typeof module!=='undefined')module.exports=FramePacer;
