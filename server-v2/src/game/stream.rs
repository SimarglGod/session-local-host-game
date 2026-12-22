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
    serial: u64,
    session: u32,
    tick: u32,
    wave: u32,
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
        if let Some(delta) = &self.delta
            && last == Some(self.id - 1)
        {
            return if packed {
                self.encoded.delta.get_or_init(|| compress(delta)).clone()
            } else {
                delta.clone()
            };
        }
        if packed {
            self.encoded
                .full
                .get_or_init(|| compress(&self.full))
                .clone()
        } else {
            self.full.clone()
        }
    }
}

// Preserve append order. One header per consecutive burst, including
// redirected shots. No rounding, ID ranges or inferred hit decisions.
#[derive(Serialize)]
struct Burst {
    owner: u32,
    kind: &'static str,
    expires: u32,
    r: f32,
    count: u32,
}
// Negotiated delta layout: tag 5, shot count (u32), then five little
// endian columns (id, x, y, vx, vy), then the JSON delta. Store exact
// f32 bits. Equal velocities in a volley compress across adjacent IDs.
fn bursts(bullets: &mut Vec<&Bullet>, data: &mut Vec<u8>) -> Vec<Burst> {
    let mut groups = Vec::<Burst>::new();
    if bullets.len() < 32 {
        return groups;
    }
    let n = bullets.len();
    // A front-only header is already present for tag 6.
    if data.is_empty() {
        data.push(5);
        data.extend_from_slice(&[0; 4]);
    }
    let header = data.len();
    data[1..5].copy_from_slice(&(n as u32).to_le_bytes());
    data.resize(header + 20 * n, 0);
    for (i, b) in bullets.drain(..).enumerate() {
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
    enemies: Vec<&'a Enemy>,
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
                enemies.push(e);
            } else {
                moving.push((
                    e.id,
                    e.x,
                    e.y,
                    e.hp,
                    e.protection.shield,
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
        let mut aftershocks = Vec::new();
        if self.binary_aftershocks {
            field.aftershocks.binary_prefix(&mut aftershocks);
        }
        if self.front_tables {
            field.compact_geometry();
        }
        let mut data = Vec::new();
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
        let bursts = if self.front_tables {
            bursts(&mut bullets, &mut data)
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
        if aftershocks.is_empty() {
            data
        } else {
            // Tag 7 wraps raw JSON, tag 5 or tag 6; the remaining packet
            // keeps its original base and snapshot IDs.
            aftershocks.extend_from_slice(&data);
            aftershocks
        }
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
            && g.phase == "practice"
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
            full = Bytes::from(g.full_packet_wire(self.serial + 1, self.binary_aftershocks));
        }
        let delta = delta.filter(|d| full.is_empty() || d.len() < full.len());
        self.serial += 1;
        self.session = g.session;
        self.wave = g.wave;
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
