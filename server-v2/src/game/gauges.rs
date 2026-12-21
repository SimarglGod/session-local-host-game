//! Snapshot timings in simulation ticks. Keep original starts across haste changes.
use super::*;
#[derive(Default, Serialize)]
pub(super) struct Gauges {
    pub bars: Vec<[u32; 2]>,
    pub cap: u32,
    pub slots: u32,
    pub aux: u32,
    pub channel: u32,
    pub limit: f32,
    pub alt: [u32; 2],
    pub shift: [u32; 2],
    pub primary: [u32; 2],
}
fn clock(pair: &mut [u32; 2], end: u32, now: u32) {
    if end <= now {
        *pair = [0, 0]
    } else if pair[1] != end {
        *pair = [if pair[1] <= now { now } else { pair[0] }, end];
    }
}
impl Player {
    pub(super) fn read_gauges(&mut self, now: u32) {
        let c = self.class.unwrap();
        let cap = self.magazine();
        let double_ampoule = c == 7 && self.skill(8) > 0;
        let slots = if c == 0 {
            1 + self.skill(14)
        } else if double_ampoule {
            2
        } else {
            0
        };
        let limit = if c == 4 { self.capacity() } else { 0. };
        let preparation = if c == 4 && self.control.channel > 0 {
            self.preparation()
        } else {
            0
        };
        let g = &mut self.gauges;
        g.limit = limit;
        g.cap = cap;
        g.slots = slots;
        g.channel = self.control.channel;
        g.aux = match c {
            1 => self.computer.backup,
            2 => self.overload_until,
            4 => preparation,
            _ => 0,
        };
        clock(&mut g.alt, self.secondary_until, now);
        clock(&mut g.shift, self.shift_until, now);
        clock(&mut g.primary, self.primary_until, now);
        let loading = (self.reload > 0).then_some(now + self.reload);
        let spare = (double_ampoule && self.clinic.spare > now).then_some(self.clinic.spare);
        let deadlines = || {
            self.charges
                .iter()
                .copied()
                .chain(self.spam.reserve.iter().copied())
                .chain(loading)
                .chain(spare)
        };
        if deadlines().eq(g.bars.iter().map(|b| b[1])) {
            return;
        }
        let mut prev = std::mem::take(&mut g.bars);
        for end in deadlines() {
            let bar = prev
                .iter()
                .position(|v| v[1] == end)
                .map_or([now, end], |i| prev.swap_remove(i));
            g.bars.push(bar);
        }
        g.bars.sort_unstable_by_key(|b| b[1]);
    }
}
