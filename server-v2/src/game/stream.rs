//! One delta base per room. A slow socket gets the newest full snapshot on a gap.
use super::*;
use axum::body::Bytes;
use std::sync::{Arc, OnceLock};

/// LZ4 block with little-endian original size. The leading 0x04 cannot
/// begin a JSON object. Small or incompressible packets retain raw JSON.
const MAX_BLOCK: usize = 64 * 1024 * 1024;
fn compress(data: &Bytes) -> Bytes {
    if !(1024..=MAX_BLOCK).contains(&data.len()) {
        return data.clone();
    }
    let mut buf = vec![0; 5 + lz4_flex::block::get_maximum_output_size(data.len())];
    buf[0] = 4;
    buf[1..5].copy_from_slice(&(data.len() as u32).to_le_bytes());
    let Ok(n) = lz4_flex::block::compress_into(data, &mut buf[5..]) else {
        return data.clone();
    };
    if n + 5 >= data.len() {
        return data.clone();
    }
    buf.truncate(n + 5);
    buf.into()
}
#[derive(Default)]
struct Encoded {
    full: OnceLock<Bytes>,
    delta: OnceLock<Bytes>,
}

#[derive(Default)]
pub struct Stream {
    pub front_tables: bool,
    pub binary_front_rows: bool,
    pub binary_aftershocks: bool,
    pub binary_full_shots: bool,
    pub binary_full_fronts: bool,
    pub binary_moving: bool,
    pub binary_lines: bool,
    pub binary_enemies: bool,
    pub binary_xor_moving: bool,
    pub binary_events: bool,
    serial: u64,
    session: u32,
    tick: u32,
    wave: u32,
    phase: &'static str,
    last_entity: u32,
    last_event: u64,
    last_message: u64,
    last_ping: u64,
    bullet_ids: Vec<u32>,
    prior_moving: Vec<[u32; 6]>,
}
#[derive(Clone, Default)]
pub struct Frame {
    pub id: u64,
    full: Bytes,
    delta: Option<Bytes>,
    encoded: Arc<Encoded>,
}
impl Frame {
    pub fn select(&self, last: Option<u64>) -> Bytes {
        self.wire(last, false)
    }
    pub fn wire(&self, last: Option<u64>, packed: bool) -> Bytes {
        self.wire_with_kind(last, packed).0
    }
    /// Return the actual wire payload and whether it uses a delta base.
    pub fn wire_with_kind(&self, last: Option<u64>, packed: bool) -> (Bytes, bool) {
        if let Some(delta) = &self.delta
            && last == Some(self.id - 1)
        {
            let data = if packed {
                self.encoded.delta.get_or_init(|| compress(delta)).clone()
            } else {
                delta.clone()
            };
            return (data, true);
        }
        let data = if packed {
            self.encoded
                .full
                .get_or_init(|| compress(&self.full))
                .clone()
        } else {
            self.full.clone()
        };
        (data, false)
    }
}

/// Tag 14 is outermost. Preserve every authoritative event, in the same
/// order, using u64 IDs (within the JavaScript exact integer range), exact
/// u32s and f32 bits. Byte planes improve LZ4 locality. The nested JSON
/// holds only the per-frame kind dictionary and an empty events array.
pub(super) fn event_columns(events: &mut Vec<&Event>, data: &mut Vec<u8>) -> Vec<&'static str> {
    let n = events.len();
    if n < 32 || n > u32::MAX as usize || n > MAX_BLOCK / 33 {
        return vec![];
    }
    let mut kinds = Vec::new();
    let mut codes = Vec::with_capacity(n);
    let mut previous = None;
    for e in events.iter() {
        if e.id > (1u64 << 53) - 1
            || previous.is_some_and(|id| id >= e.id)
            || ![e.x, e.y, e.amount].iter().all(|v| v.is_finite())
            || e.kind.is_empty()
        {
            return vec![];
        }
        previous = Some(e.id);
        let index = if let Some(i) = kinds.iter().position(|k| *k == e.kind) {
            i
        } else {
            if kinds.len() == 256 {
                return vec![];
            }
            kinds.push(e.kind);
            kinds.len() - 1
        };
        codes.push(index as u8);
    }
    let base = data.len();
    data.push(14);
    data.extend_from_slice(&(n as u32).to_le_bytes());
    data.resize(base + 5 + 32 * n, 0);
    for (i, e) in events.iter().enumerate() {
        let words = [
            e.id as u32,
            (e.id >> 32) as u32,
            e.tick,
            e.actor,
            e.target,
            e.x.to_bits(),
            e.y.to_bits(),
            e.amount.to_bits(),
        ];
        for (j, word) in words.iter().enumerate() {
            for (b, byte) in word.to_le_bytes().iter().enumerate() {
                data[base + 5 + (4 * j + b) * n + i] = *byte;
            }
        }
    }
    data.extend_from_slice(&codes);
    events.clear();
    kinds
}

// Preserve append order. One header per consecutive burst, including
// redirected shots. No rounding, ID ranges or inferred hit decisions.
#[derive(Serialize)]
pub(super) struct Burst {
    owner: u32,
    kind: &'static str,
    expires: u32,
    r: f32,
    count: u32,
}
// Negotiated delta layout: tag 5, shot count (u32), then five little
// endian columns (id, x, y, vx, vy), then the JSON delta. Store exact
// f32 bits. Equal velocities in a volley compress across adjacent IDs.
pub(super) fn shot_columns<'a>(
    bullets: impl ExactSizeIterator<Item = &'a Bullet>,
    data: &mut Vec<u8>,
    start: usize,
    tag: u8,
) -> Vec<Burst> {
    let mut groups = Vec::<Burst>::new();
    let n = bullets.len();
    // A front-only header is already present for tag 6; tag 8 is a
    // full-frame shot table and retains the same exact f32 columns.
    if data.len() == start {
        data.push(tag);
        data.extend_from_slice(&[0; 4]);
    }
    let header = data.len();
    data[start + 1..start + 5].copy_from_slice(&(n as u32).to_le_bytes());
    data.resize(header + 20 * n, 0);
    for (i, b) in bullets.enumerate() {
        for (j, word) in [
            b.id,
            b.x.to_bits(),
            b.y.to_bits(),
            b.vx.to_bits(),
            b.vy.to_bits(),
        ]
        .into_iter()
        .enumerate()
        {
            let offset = header + 4 * (j * n + i);
            data[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        if groups.last().is_none_or(|g| {
            g.owner != b.owner || g.kind != b.kind || g.expires != b.expires || g.r != b.r
        }) {
            groups.push(Burst {
                owner: b.owner,
                kind: b.kind,
                expires: b.expires,
                r: b.r,
                count: 0,
            });
        }
        groups.last_mut().unwrap().count += 1;
    }
    groups
}
// Tag 12 preserves all public EnemyView properties. Both ordered new
// arrivals (delta) and authoritative recovery (full) use the same columns.
pub(super) fn enemy_columns(
    enemies: &mut Vec<EnemyView<'_>>,
    data: &mut Vec<u8>,
) -> Vec<&'static str> {
    let n = enemies.len();
    if n < 64 || n > u32::MAX as usize {
        return vec![];
    }
    let mut arts = Vec::new();
    let mut codes = Vec::with_capacity(n);
    for view in enemies.iter() {
        let e = view.enemy;
        let i = match arts.iter().position(|a| *a == e.art) {
            Some(i) => i,
            None if arts.len() < 256 => {
                arts.push(e.art);
                arts.len() - 1
            }
            None => return vec![],
        };
        codes.push((
            i as u8,
            u8::from(e.boss) | (u8::from(e.elite) << 1) | (u8::from(e.spectral) << 2),
        ));
    }
    data.push(12);
    data.extend_from_slice(&(n as u32).to_le_bytes());
    let start = data.len();
    data.resize(start + 44 * n, 0);
    for (i, view) in enemies.iter().enumerate() {
        let e = view.enemy;
        for (j, word) in [
            e.id,
            e.x.to_bits(),
            e.y.to_bits(),
            e.r.to_bits(),
            e.hp.to_bits(),
            e.max_hp.to_bits(),
            e.protection.total_shield().to_bits(),
            e.protection.immune_until,
            view.spawn_tick,
            view.spawn_pos[0].to_bits(),
            view.spawn_pos[1].to_bits(),
        ]
        .into_iter()
        .enumerate()
        {
            let at = start + 4 * (j * n + i);
            data[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    data.extend(codes.iter().map(|c| c.0));
    data.extend(codes.iter().map(|c| c.1));
    enemies.clear();
    arts
}
// Exact XOR against the acknowledged snapshot base. Byte planes expose
// repeated high bytes to LZ4. A gap always takes the ordinary full path.
type MovingRow = (u32, f32, f32, f32, f32, u32);
fn moving_words(row: &MovingRow) -> [u32; 6] {
    [
        row.0,
        row.1.to_bits(),
        row.2.to_bits(),
        row.3.to_bits(),
        row.4.to_bits(),
        row.5,
    ]
}
fn xor_moving(rows: &[MovingRow], prior: &[[u32; 6]], data: &mut Vec<u8>) -> bool {
    let n = rows.len();
    let base = data.len();
    data.push(13);
    data.extend_from_slice(&(n as u32).to_le_bytes());
    data.resize(base + 5 + 24 * n, 0);
    let start = base + 5;
    let mut prev = prior.iter().peekable();
    for (i, row) in rows.iter().enumerate() {
        let now = moving_words(row);
        while prev.peek().is_some_and(|p| p[0] < now[0]) {
            prev.next();
        }
        let Some(old) = prev.next().filter(|p| p[0] == now[0]) else {
            data.truncate(base);
            return false;
        };
        for (j, word) in now.into_iter().enumerate() {
            let v = if j == 0 { word } else { word ^ old[j] };
            for (k, b) in v.to_le_bytes().into_iter().enumerate() {
                data[start + (4 * j + k) * n + i] = b;
            }
        }
    }
    true
}
#[derive(Serialize)]
struct Changes<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    messages: Option<&'a Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pings: Option<&'a BTreeMap<u32, TacticalPing>>,
    op: &'static str,
    session: u32,
    snapshot_id: u64,
    base_id: u64,
    tick: u32,
    host: u32,
    paused: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    diagnostics: Option<Diagnostics>,
    players: Vec<&'a Player>,
    objectives: &'a [Objective],
    threats: &'a [Threat],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    objective_risks: Vec<super::objective_risk::ObjectiveRisk>,
    sweeps: &'a [abilities::Sweep],
    run: &'a progression::Run,
    reinforcements: usize,
    field: specialists::View<'a>,
    enemies: Vec<EnemyView<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    enemy_arts: Vec<&'static str>,
    bosses: Vec<BossView>,
    moving: Vec<MovingRow>,
    spectral_ids: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    growth: Vec<(u32, f32, f32)>,
    bullets: Vec<&'a Bullet>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bursts: Vec<Burst>,
    gone: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    event_kinds: Vec<&'static str>,
    events: Vec<&'a Event>,
}

impl Stream {
    fn changes(&self, g: &Game) -> Vec<u8> {
        let mut enemies = Vec::new();
        let mut moving = Vec::new();
        for e in &g.enemies {
            if e.id > self.last_entity {
                enemies.push(EnemyView::from(e));
            } else {
                moving.push((
                    e.id,
                    e.x,
                    e.y,
                    e.hp,
                    e.protection.total_shield(),
                    e.protection.immune_until,
                ));
            }
        }
        // IDs are monotonic within a session. Retention and append preserve order.
        let mut previous = self.bullet_ids.iter().copied().peekable();
        let mut gone = Vec::new();
        let mut bullets = vec![];
        for b in &g.bullets {
            while previous.peek().is_some_and(|&id| id < b.id) {
                gone.push(previous.next().unwrap());
            }
            if previous.peek() == Some(&b.id) {
                previous.next();
            }
            if b.id > self.last_entity || b.homing() || b.flight.changed > self.tick {
                bullets.push(b);
            }
        }
        gone.extend(previous);
        let mut field = g.field.view(self.tick, g.tick);
        let mut data = Vec::new();
        let mut events: Vec<_> = g
            .journal
            .events
            .iter()
            .rev()
            .take_while(|e| e.id > self.last_event)
            .collect();
        events.reverse();
        let event_kinds = if self.binary_events {
            event_columns(&mut events, &mut data)
        } else {
            vec![]
        };
        if self.binary_lines {
            field.binary_lines(&mut data);
        }
        let enemy_arts = if self.binary_enemies {
            enemy_columns(&mut enemies, &mut data)
        } else {
            vec![]
        };
        if self.binary_moving
            && moving.len() >= 64
            && self.binary_xor_moving
            && xor_moving(&moving, &self.prior_moving, &mut data)
        {
            moving.clear();
        } else if self.binary_moving && moving.len() >= 64 {
            // Exact existing enemy state; no motion prediction, no quantization, no dropped entities.
            let base = data.len();
            data.push(10);
            let n = moving.len();
            data.extend_from_slice(&(n as u32).to_le_bytes());
            data.resize(base + 5 + 24 * n, 0);
            for (i, &(id, x, y, hp, shield, immune)) in moving.iter().enumerate() {
                for (j, word) in [
                    id,
                    x.to_bits(),
                    y.to_bits(),
                    hp.to_bits(),
                    shield.to_bits(),
                    immune,
                ]
                .into_iter()
                .enumerate()
                {
                    let offset = base + 5 + 4 * (j * n + i);
                    data[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
                }
            }
            moving.clear();
        }
        if self.binary_aftershocks {
            field.aftershocks.binary_prefix(&mut data);
        }
        let start = data.len();
        if self.front_tables {
            field.compact_geometry();
        }
        // Tag 6 preserves tag 5's exact shot columns, followed by three
        // little-endian u32 columns for path, size and start tick.
        // Old clients never receive it. The JSON retains paths/sizes.
        let rows = if self.front_tables && self.binary_front_rows {
            field
                .front_table
                .as_mut()
                .map(|table| std::mem::take(&mut table.rows))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if !rows.is_empty() {
            data.extend_from_slice(&[6, 0, 0, 0, 0]);
            data.extend_from_slice(&(rows.len() as u32).to_le_bytes());
        }
        let bursts = if self.front_tables && bullets.len() >= 32 {
            shot_columns(bullets.drain(..), &mut data, start, 5)
        } else {
            Vec::new()
        };
        if !rows.is_empty() {
            data.reserve(rows.len() * 12);
            for row in &rows {
                data.extend_from_slice(&row.0.to_le_bytes());
            }
            for row in &rows {
                data.extend_from_slice(&row.1.to_le_bytes());
            }
            for row in &rows {
                data.extend_from_slice(&row.2.to_le_bytes());
            }
        }
        serde_json::to_writer(
            &mut data,
            &Changes {
                messages: (g.message_id != self.last_message).then_some(&g.messages),
                pings: (g.ping_revision != self.last_ping).then_some(&g.pings),
                op: "delta",
                session: g.session,
                snapshot_id: self.serial + 1,
                base_id: self.serial,
                tick: g.tick,
                host: g.host,
                paused: g.paused,
                diagnostics: g.diagnostics,
                players: g.players.values().collect(),
                objectives: &g.objectives,
                threats: &g.threats,
                objective_risks: g.objective_risks(),
                sweeps: &g.sweeps,
                run: &g.run,
                reinforcements: g.run.pending.len(),
                field,
                enemies,
                enemy_arts,
                bosses: g.boss_views(),
                moving,
                spectral_ids: g
                    .enemies
                    .iter()
                    .filter(|e| e.spectral)
                    .map(|e| e.id)
                    .collect(),
                growth: g
                    .enemies
                    .iter()
                    .filter(|e| e.art == "memleak")
                    .map(|e| (e.id, e.max_hp, e.r))
                    .collect(),
                bursts,
                bullets,
                gone,
                event_kinds,
                events,
            },
        )
        .unwrap();
        // Tag 7 wraps the nested JSON/tag5/tag6 packet in the same buffer.
        data
    }
    pub fn encode(&mut self, g: &Game) -> Frame {
        self.publish(g, false)
    }
    pub fn last_id(&self) -> u64 {
        self.serial
    }
    /// Omit the recovery payload only after every current socket has successfully
    /// sent the previous base. A join, a delayed writer, or a gap forces full.
    pub fn publish(&mut self, g: &Game, all_delivered: bool) -> Frame {
        let mut full = Bytes::new();
        let delta = if self.session == g.session
            && self.wave == g.wave
            && self.phase == g.phase
            && matches!(
                g.phase,
                "practice" | "shop" | "countdown" | "reward" | "vote"
            )
            && self.tick > 0
            && g.tick > self.tick
            && g.tick - self.tick <= 4
            && g.tick % (2 * HZ) != 0
        {
            let bytes = self.changes(g);
            Some(Bytes::from(bytes))
        } else {
            None
        };
        if delta.is_none() || !all_delivered {
            full = Bytes::from(g.full_packet_wire(
                self.serial + 1,
                self.binary_aftershocks,
                self.binary_full_shots,
                self.binary_full_fronts,
                self.binary_lines,
                self.binary_enemies,
                self.binary_events,
            ));
        }
        let delta = delta.filter(|d| full.is_empty() || d.len() < full.len());
        self.serial += 1;
        self.session = g.session;
        self.wave = g.wave;
        self.phase = g.phase;
        self.tick = g.tick;
        self.last_entity = g.next;
        self.last_event = g.journal.seq;
        self.last_message = g.message_id;
        self.last_ping = g.ping_revision;
        self.prior_moving.clear();
        self.prior_moving.extend(g.enemies.iter().map(|e| {
            [
                e.id,
                e.x.to_bits(),
                e.y.to_bits(),
                e.hp.to_bits(),
                e.protection.total_shield().to_bits(),
                e.protection.immune_until,
            ]
        }));
        self.bullet_ids.clear();
        self.bullet_ids.extend(g.bullets.iter().map(|b| b.id));
        Frame {
            id: self.serial,
            full,
            delta,
            encoded: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn beta5_event_planes_preserve_journal_and_fallback() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
        g.tick = 100;
        g.journal.events.clear();
        g.journal.seq = (1u64 << 32) + 99;
        for i in 0..96 {
            g.journal.record(
                g.tick,
                if i % 2 == 0 { "enemy_hit" } else { "telegraph" },
                u32::MAX - i,
                i,
                [i as f32 / 7., -(i as f32) / 3.],
                -0.125,
            );
        }
        let mut modern = Stream {
            binary_events: true,
            ..Default::default()
        };
        let mut legacy = Stream::default();
        let a = modern.encode(&g);
        let b = legacy.encode(&g);
        let compare = |packet: &Bytes, plain: &Bytes| {
            assert_eq!(packet[0], 14);
            let n = u32::from_le_bytes(packet[1..5].try_into().unwrap()) as usize;
            let end = 5 + 33 * n;
            let inner: Value = serde_json::from_slice(&packet[end..]).unwrap();
            let reference: Value = serde_json::from_slice(plain).unwrap();
            let rows = reference["events"].as_array().unwrap();
            assert_eq!(rows.len(), n);
            assert_eq!(inner["events"], json!([]));
            for (i, e) in rows.iter().enumerate() {
                let u = |j: usize| {
                    u32::from_le_bytes(std::array::from_fn(|b| packet[5 + (4 * j + b) * n + i]))
                };
                assert_eq!(
                    e["id"].as_u64().unwrap(),
                    u(0) as u64 | ((u(1) as u64) << 32)
                );
                for (j, key) in [(2, "tick"), (3, "actor"), (4, "target")] {
                    assert_eq!(u(j), e[key].as_u64().unwrap() as u32);
                }
                for (j, key) in [(5, "x"), (6, "y"), (7, "amount")] {
                    assert_eq!(u(j), (e[key].as_f64().unwrap() as f32).to_bits());
                }
                assert_eq!(
                    inner["event_kinds"][packet[5 + 32 * n + i] as usize],
                    e["kind"]
                );
            }
            let mut plain_without = reference;
            let mut binary_without = inner;
            plain_without["events"] = json!([]);
            binary_without
                .as_object_mut()
                .unwrap()
                .remove("event_kinds");
            assert_eq!(plain_without, binary_without);
        };
        compare(&a.full, &b.full);
        g.tick += 2;
        for i in 0..64 {
            g.journal
                .record(g.tick, "player_hit", i, 1, [3.2, -4.5], i as f32 / 7.);
        }
        let a2 = modern.encode(&g);
        let b2 = legacy.encode(&g);
        compare(a2.delta.as_ref().unwrap(), b2.delta.as_ref().unwrap());
        compare(&a2.full, &b2.full);
        g.journal.events.back_mut().unwrap().id = 1u64 << 53;
        let mut events: Vec<_> = g.journal.events.iter().collect();
        let count = events.len();
        let mut prefix = vec![];
        assert!(event_columns(&mut events, &mut prefix).is_empty());
        assert_eq!(events.len(), count);
        assert!(prefix.is_empty());
    }
    #[test]
    fn beta5_dense_tables_exact_rows_and_xor_recovery() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
        g.tick = 64;
        g.enemies.clear();
        for i in 0..101 {
            g.spawn_profile(9 + i % 65, [1200. + i as f32 * 0.125, 1300.]);
        }
        for i in 0..80 {
            g.field.lines.push(specialists::Line {
                source: None,
                wall_partner: None,
                start: [i as f32 / 3., -2.25],
                end: [i as f32 / 7., 9.125],
                width: 3.75,
                kind: if i % 2 == 0 {
                    "wall"
                } else {
                    "singularity_pull"
                },
                until: u32::MAX - i,
            });
        }
        let reference = g.snapshot();
        let mut stream = Stream {
            binary_lines: true,
            binary_enemies: true,
            binary_moving: true,
            binary_xor_moving: true,
            ..Default::default()
        };
        let full = stream.encode(&g).select(None);
        assert_eq!(full[0], 11);
        let n = u32::from_le_bytes(full[1..5].try_into().unwrap()) as usize;
        assert_eq!(n, 80);
        let head = 5 + 25 * n;
        assert_eq!(full[head], 12);
        let count = u32::from_le_bytes(full[head + 1..head + 5].try_into().unwrap()) as usize;
        assert_eq!(count, g.enemies.len());
        let inner: Value = serde_json::from_slice(&full[head + 5 + 46 * count..]).unwrap();
        assert_eq!(inner["field"]["lines"], json!([]));
        assert_eq!(inner["enemies"], json!([]));
        let read = |offset: usize| u32::from_le_bytes(full[offset..offset + 4].try_into().unwrap());
        for (i, line) in g.field.lines.iter().enumerate() {
            for (j, value) in [
                line.start[0].to_bits(),
                line.start[1].to_bits(),
                line.end[0].to_bits(),
                line.end[1].to_bits(),
                line.width.to_bits(),
                line.until,
            ]
            .into_iter()
            .enumerate()
            {
                assert_eq!(read(5 + 4 * (j * n + i)), value);
            }
            assert_eq!(
                inner["field"]["line_kinds"][full[5 + 24 * n + i] as usize],
                line.kind
            );
        }
        for (i, e) in g.enemies.iter().enumerate() {
            let v = EnemyView::from(e);
            for (j, value) in [
                e.id,
                e.x.to_bits(),
                e.y.to_bits(),
                e.r.to_bits(),
                e.hp.to_bits(),
                e.max_hp.to_bits(),
                e.protection.total_shield().to_bits(),
                e.protection.immune_until,
                v.spawn_tick,
                v.spawn_pos[0].to_bits(),
                v.spawn_pos[1].to_bits(),
            ]
            .into_iter()
            .enumerate()
            {
                assert_eq!(read(head + 5 + 4 * (j * count + i)), value);
            }
            assert_eq!(
                inner["enemy_arts"][full[head + 5 + 44 * count + i] as usize],
                e.art
            );
            assert_eq!(
                full[head + 5 + 45 * count + i],
                u8::from(e.boss) | (u8::from(e.elite) << 1) | (u8::from(e.spectral) << 2)
            );
        }
        assert_eq!(reference["enemies"].as_array().unwrap().len(), count);
        let old = stream.prior_moving.clone();
        g.tick += 4;
        g.enemies.remove(0);
        for (i, e) in g.enemies.iter_mut().enumerate() {
            e.x += i as f32 / 17.;
            e.y -= i as f32 / 13.;
            e.hp *= 0.875;
            e.protection.immune_until = 0xffffffff - i as u32;
            e.spectral = i % 2 == 0;
        }
        let mut direct = vec![];
        let rows: Vec<_> = g
            .enemies
            .iter()
            .map(|e| {
                (
                    e.id,
                    e.x,
                    e.y,
                    e.hp,
                    e.protection.total_shield(),
                    e.protection.immune_until,
                )
            })
            .collect();
        assert!(xor_moving(&rows, &old, &mut direct));
        assert_eq!(direct[0], 13);
        let m = rows.len();
        for (i, row) in rows.iter().enumerate() {
            let expected = moving_words(row);
            let base = old.iter().find(|p| p[0] == row.0).unwrap();
            for j in 0..6 {
                let bytes = std::array::from_fn(|k| direct[5 + (4 * j + k) * m + i]);
                let word = u32::from_le_bytes(bytes);
                assert_eq!(if j == 0 { word } else { word ^ base[j] }, expected[j]);
            }
        }
        let delta = stream.changes(&g);
        assert_eq!(delta[0], 11);
        assert_eq!(delta[head], 13);
        let msg: Value = serde_json::from_slice(&delta[head + 5 + 24 * m..]).unwrap();
        assert_eq!(
            msg["spectral_ids"],
            json!(
                g.enemies
                    .iter()
                    .filter(|e| e.spectral)
                    .map(|e| e.id)
                    .collect::<Vec<_>>()
            )
        );
        assert!(xor_moving(&rows, &[], &mut vec![]) == false);
        let recovery = stream.encode(&g).select(None);
        assert_eq!(recovery[0], 11);
        assert_eq!(recovery[head], 12);
        for i in 0..64 {
            g.spawn_profile(9, [1500. + i as f32 / 11., 1700.]);
        }
        g.tick += 2;
        let fresh = stream.changes(&g);
        assert_eq!(fresh[0], 11);
        assert_eq!(fresh[head], 12);
        let arrivals = u32::from_le_bytes(fresh[head + 1..head + 5].try_into().unwrap()) as usize;
        assert_eq!(arrivals, 64);
        let next = head + 5 + 46 * arrivals;
        assert_eq!(fresh[next], 13);
        let first = u32::from_le_bytes(fresh[head + 5..head + 9].try_into().unwrap());
        assert_eq!(first, g.enemies[g.enemies.len() - 64].id);
        let inner: Value = serde_json::from_slice(&fresh[next + 5 + 24 * m..]).unwrap();
        assert_eq!(inner["enemies"], json!([]));
        assert_eq!(inner["enemy_arts"], json!([g.enemies.last().unwrap().art]));
    }

    #[test]
    fn beta4_exact_moving_columns_and_global_boss_state() {
        let mut g = crate::game::tests::room("campus", Mode::Sandbox, 8);
        g.enemies.clear();
        g.tick = 64;
        for i in 0..2200 {
            g.spawn_profile(
                9,
                [1500. + (i % 50) as f32 * 2., 1800. + (i / 50) as f32 * 2.],
            );
        }
        g.spawn_profile(0, [1850., 1900.]);
        // Legacy lab recipes do not claim an HP phase; the live campaign does.
        assert_eq!(g.boss_views()[0].phases, 0);
        g.mode = Mode::Campaign;
        let teacher = g.enemies.last_mut().unwrap();
        teacher.motion.teacher_phase = 2;
        teacher.motion.teacher_phase_tick = 64;
        let boss_id = teacher.id;
        let mut stream = Stream::default();
        let base = stream.encode(&g);
        let full: Value = serde_json::from_slice(&base.select(None)).unwrap();
        assert_eq!(full["enemies"].as_array().unwrap().len(), 2201);
        assert_eq!(full["bosses"][0]["id"], boss_id);
        assert_eq!(full["bosses"][0]["phase"], 2);
        assert_eq!(full["bosses"][0]["phase_tick"], 64);
        assert_eq!(full["enemies"][0]["spawn_tick"], 64);
        let first_id = g.enemies[0].id;
        g.tick += 2;
        for (i, enemy) in g.enemies.iter_mut().enumerate() {
            enemy.x += (i % 7) as f32 * 0.25;
            enemy.hp = (enemy.hp - (i % 5) as f32).max(1.);
        }
        g.enemies.remove(0);
        g.spawn_profile(9, [1600., 1800.]);
        let raw = stream.changes(&g);
        let ordinary: Value = serde_json::from_slice(&raw).unwrap();
        stream.binary_moving = true;
        let compact = stream.changes(&g);
        assert_eq!(compact[0], 10);
        let n = u32::from_le_bytes(compact[1..5].try_into().unwrap()) as usize;
        assert_eq!(n, 2200);
        let nested: Value = serde_json::from_slice(&compact[5 + 24 * n..]).unwrap();
        assert_eq!(nested["moving"], json!([]));
        assert_eq!(nested["bosses"], ordinary["bosses"]);
        assert_eq!(nested["enemies"], ordinary["enemies"]);
        let rows = ordinary["moving"].as_array().unwrap();
        for (i, row) in rows.iter().enumerate() {
            let read = |j| {
                let k = 5 + 4 * (j * n + i);
                u32::from_le_bytes(compact[k..k + 4].try_into().unwrap())
            };
            assert_eq!(read(0), row[0].as_u64().unwrap() as u32);
            assert_ne!(read(0), first_id);
            for j in 1..5 {
                assert_eq!(read(j), (row[j].as_f64().unwrap() as f32).to_bits());
            }
            assert_eq!(read(5), row[5].as_u64().unwrap() as u32);
        }
        assert!(compact.len() < raw.len());
        println!(
            "Beta4 2200 moving rows JSON {} bytes vs exact columns {} bytes",
            raw.len(),
            compact.len()
        );
    }
    #[test]
    fn full_shot_columns_preserve_exact_bits_groups_and_order() {
        let mut g = Game::default();
        for i in 0..64 {
            g.bullets.push(Bullet {
                id: 101 + i,
                owner: 1 + i / 16,
                kind: if i % 32 < 16 { "bullet" } else { "missile" },
                expires: 255 + i / 16,
                r: if i % 32 < 16 { 3. } else { 6. },
                x: i as f32 * 0.125,
                y: -(i as f32) * 1.25,
                vx: f32::from_bits(0x443f_ffff - i),
                vy: f32::from_bits(0xc03f_ffff - i),
                ignore: None,
                flight: Default::default(),
            });
        }
        let raw = g.full_packet_wire(1, false, true, false, false, false, false);
        let reference: Value = serde_json::from_slice(&g.full_packet(1)).unwrap();
        assert_eq!(raw[0], 8);
        let count = u32::from_le_bytes(raw[1..5].try_into().unwrap()) as usize;
        assert_eq!(count, g.bullets.len());
        let mut full: Value = serde_json::from_slice(&raw[5 + 20 * count..]).unwrap();
        assert_eq!(full["bullets"], json!([]));
        assert_eq!(full["bursts"].as_array().unwrap().len(), 4);
        let mut i = 0;
        for group in full["bursts"].as_array().unwrap() {
            for _ in 0..group["count"].as_u64().unwrap() {
                let read = |j| {
                    let offset = 5 + 4 * (j * count + i);
                    u32::from_le_bytes(raw[offset..offset + 4].try_into().unwrap())
                };
                let b = &g.bullets[i];
                assert_eq!(
                    [read(0), read(1), read(2), read(3), read(4)],
                    [
                        b.id,
                        b.x.to_bits(),
                        b.y.to_bits(),
                        b.vx.to_bits(),
                        b.vy.to_bits()
                    ]
                );
                assert_eq!(group["owner"], b.owner);
                assert_eq!(group["kind"], b.kind);
                assert_eq!(group["expires"], b.expires);
                assert_eq!(group["r"], b.r);
                i += 1;
            }
        }
        assert_eq!(i, count);
        full.as_object_mut().unwrap().remove("bursts");
        full["bullets"] = reference["bullets"].clone();
        assert_eq!(full, reference);
    }

    #[test]
    fn packed_frames_are_lossless_and_share_buffers() {
        let payload = Bytes::from("многократное совпадение 0123456789".repeat(4096));
        let frame = Frame {
            id: 7,
            full: payload.clone(),
            delta: Some(Bytes::from_static(b"{}")),
            ..Default::default()
        };
        let a = frame.wire(None, true);
        let b = frame.clone().wire(Some(5), true);
        for packed in [false, true] {
            assert!(!frame.wire_with_kind(None, packed).1);
            assert!(!frame.wire_with_kind(Some(5), packed).1);
            assert!(frame.wire_with_kind(Some(6), packed).1);
        }
        assert_eq!(a.as_ptr(), b.as_ptr());
        assert_eq!(a[0], 4);
        assert!(a.len() < payload.len() / 5);
        assert_eq!(
            lz4_flex::block::decompress_size_prepended(&a[1..]).unwrap(),
            payload
        );
        assert_eq!(frame.wire(Some(6), true), Bytes::from_static(b"{}"));
        assert_eq!(frame.wire(None, false), payload);
    }
}
