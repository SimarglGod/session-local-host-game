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
    serial: u64,
    session: u32,
    tick: u32,
    wave: u32,
    phase: &'static str,
    last_entity: u32,
    last_event: u64,
    last_message: u64,
    bullet_ids: Vec<u32>,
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
#[derive(Serialize)]
struct Changes<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    messages: Option<&'a Vec<Value>>,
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
    sweeps: &'a [abilities::Sweep],
    run: &'a progression::Run,
    field: specialists::View<'a>,
    enemies: Vec<EnemyView<'a>>,
    bosses: Vec<BossView>,
    moving: Vec<(u32, f32, f32, f32, f32, u32)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    growth: Vec<(u32, f32, f32)>,
    bullets: Vec<&'a Bullet>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bursts: Vec<Burst>,
    gone: Vec<u32>,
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
        if self.binary_moving && moving.len() >= 64 {
            // Exact existing enemy state; no motion prediction, no quantization, no dropped entities.
            data.push(10);
            let n = moving.len();
            data.extend_from_slice(&(n as u32).to_le_bytes());
            data.resize(5 + 24 * n, 0);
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
                    let offset = 5 + 4 * (j * n + i);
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
                sweeps: &g.sweeps,
                run: &g.run,
                field,
                enemies,
                bosses: g.boss_views(),
                moving,
                growth: g
                    .enemies
                    .iter()
                    .filter(|e| e.art == "memleak")
                    .map(|e| (e.id, e.max_hp, e.r))
                    .collect(),
                bursts,
                bullets,
                gone,
                events: g
                    .journal
                    .events
                    .iter()
                    .rev()
                    .take_while(|e| e.id > self.last_event)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect(),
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
        let raw = g.full_packet_wire(1, false, true, false);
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
