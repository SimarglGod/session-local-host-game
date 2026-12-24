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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt_stock: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shift_stock: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alt_bars: Vec<[u32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shift_bars: Vec<[u32; 2]>,
    pub primary: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experiment: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub experiment_held: bool,
}
fn clock(pair: &mut [u32; 2], end: u32, now: u32) {
    if end <= now {
        *pair = [0, 0]
    } else if pair[1] != end {
        *pair = [if pair[1] <= now { now } else { pair[0] }, end];
    }
}
// Independent charges may be spent on different ticks and refunded
// before expiry. Match unchanged deadlines first, then preserve the start
// of a shortened still-pending timer. A newly spent charge starts now.
fn reserve_bars(bars: &mut Vec<[u32; 2]>, queue: &[u32], base: Option<u32>, now: u32) {
    let mut due: Vec<_> = queue
        .iter()
        .copied()
        .chain(base)
        .filter(|&t| t > now)
        .collect();
    due.sort_unstable();
    if due.iter().copied().eq(bars.iter().map(|b| b[1])) {
        return;
    }
    bars.retain(|b| b[1] > now);
    let mut previous = std::mem::take(bars);
    let mut replacement: Vec<_> = due
        .into_iter()
        .map(|end| {
            let matched = previous.iter().position(|b| b[1] == end);
            (end, matched.map(|i| previous.remove(i)))
        })
        .collect();
    for (end, matched) in &mut replacement {
        if matched.is_none() {
            let shortened = previous.iter().position(|b| b[1] > *end);
            *matched = shortened.map(|i| [previous.remove(i)[0], *end]);
        }
    }
    bars.extend(
        replacement
            .into_iter()
            .map(|(end, old)| old.unwrap_or([now, end])),
    );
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
        let alt_ui = if c == 3 {
            self.army
                .charge_hud(now, self.secondary_until, self.skill(70), false)
        } else if c == 4 {
            self.optics.charge_hud(now, self.skill(48), false)
        } else if c == 5 {
            self.deploy.charge_hud(now, self.skill(92), false)
        } else if c == 6 {
            self.physics.charge_hud(now, self.skill(54), false)
        } else if c == 7 {
            self.clinic.charge_hud(now, self.skill(82), false)
        } else {
            None
        };
        let shift_ui = if c == 3 {
            self.army
                .charge_hud(now, self.shift_until, self.skill(75), true)
        } else if c == 4 {
            self.optics.charge_hud(now, self.skill(56), true)
        } else if c == 5 {
            self.deploy.charge_hud(now, self.skill(99), true)
        } else if c == 6 {
            self.physics.charge_hud(now, self.skill(62), true)
        } else if c == 7 {
            self.clinic.charge_hud(now, self.skill(92), true)
        } else {
            None
        };
        let (alt_queue, shift_queue): (&[u32], &[u32]) = match c {
            3 => (
                self.army.pending_charge_deadlines(false),
                self.army.pending_charge_deadlines(true),
            ),
            4 => (
                self.optics.pending_charge_deadlines(false),
                self.optics.pending_charge_deadlines(true),
            ),
            5 => (
                self.deploy.pending_charge_deadlines(false),
                self.deploy.pending_charge_deadlines(true),
            ),
            6 => (
                self.physics.pending_charge_deadlines(false),
                self.physics.pending_charge_deadlines(true),
            ),
            7 => (
                self.clinic.pending_charge_deadlines(false),
                self.clinic.pending_charge_deadlines(true),
            ),
            _ => (&[], &[]),
        };
        let experiment = (c == 7).then(|| self.experiment_hud(now));
        let experiment_held = c == 7 && self.clinic.alt_held;
        let g = &mut self.gauges;
        g.experiment = experiment;
        g.experiment_held = experiment_held;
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
        g.alt_stock = alt_ui.map(|(stock, _)| stock);
        g.shift_stock = shift_ui.map(|(stock, _)| stock);
        clock(
            &mut g.alt,
            alt_ui.map_or(self.secondary_until, |(_, next)| next),
            now,
        );
        clock(
            &mut g.shift,
            shift_ui.map_or(self.shift_until, |(_, next)| next),
            now,
        );
        if alt_ui.is_some() {
            reserve_bars(
                &mut g.alt_bars,
                alt_queue,
                (c == 3).then_some(self.secondary_until),
                now,
            );
        } else {
            g.alt_bars.clear();
        }
        if shift_ui.is_some() {
            reserve_bars(
                &mut g.shift_bars,
                shift_queue,
                (c == 3).then_some(self.shift_until),
                now,
            );
        } else {
            g.shift_bars.clear();
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_reserve_deadlines_match_earliest_refund_and_original_starts() {
        let mut bars = vec![];
        reserve_bars(&mut bars, &[101], None, 1);
        reserve_bars(&mut bars, &[101, 111], None, 11);
        reserve_bars(&mut bars, &[101, 111, 121], None, 21);
        assert_eq!(bars, [[1, 101], [11, 111], [21, 121]]);
        reserve_bars(&mut bars, &[91, 111, 121], None, 31);
        assert_eq!(bars, [[1, 91], [11, 111], [21, 121]]);
        reserve_bars(&mut bars, &[111, 121, 192], None, 92);
        assert_eq!(bars, [[11, 111], [21, 121], [92, 192]]);
        reserve_bars(&mut bars, &[], None, 192);
        assert!(bars.is_empty());
    }
}
