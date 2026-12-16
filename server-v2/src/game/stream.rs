//! One delta base per room. A slow socket gets the newest full snapshot on a gap.
use super::*;
use axum::body::Bytes;

#[derive(Default)]
pub struct Stream {
    serial: u64,
    session: u32,
    tick: u32,
    wave: u32,
    last_entity: u32,
    last_event: u64,
    bullet_ids: Vec<u32>,
}
#[derive(Clone, Default)]
pub struct Frame {
    pub id: u64,
    full: Bytes,
    delta: Option<Bytes>,
}
impl Frame {
    pub fn select(&self, last: Option<u64>) -> Bytes {
        if let Some(delta) = &self.delta
            && last == Some(self.id - 1)
        {
            return delta.clone();
        }
        self.full.clone()
    }
}

#[derive(Serialize)]
struct Changes<'a> {
    op: &'static str,
    session: u32,
    snapshot_id: u64,
    base_id: u64,
    tick: u32,
    host: u32,
    paused: bool,
    players: Vec<&'a Player>,
    objectives: &'a [Objective],
    threats: &'a [Threat],
    sweeps: &'a [abilities::Sweep],
    run: &'a progression::Run,
    field: specialists::View<'a>,
    enemies: Vec<&'a Enemy>,
    moving: Vec<(u32, f32, f32, f32, f32, u32)>,
    bullets: Vec<&'a Bullet>,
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
            if b.id > self.last_entity || b.homing() || b.flight.changed {
                bullets.push(b);
            }
        }
        gone.extend(previous);
        serde_json::to_vec(&Changes {
            op: "delta",
            session: g.session,
            snapshot_id: self.serial + 1,
            base_id: self.serial,
            tick: g.tick,
            host: g.host,
            paused: g.paused,
            players: g.players.values().collect(),
            objectives: &g.objectives,
            threats: &g.threats,
            sweeps: &g.sweeps,
            run: &g.run,
            field: g.field.view(self.tick),
            enemies,
            moving,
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
        })
        .unwrap()
    }
    pub fn encode(&mut self, g: &Game) -> Frame {
        let full = Bytes::from(g.full_packet(self.serial + 1));
        let delta = if self.session == g.session
            && self.wave == g.wave
            && g.phase == "practice"
            && self.tick > 0
            && g.tick > self.tick
            && g.tick - self.tick <= 4
            && g.tick % (2 * HZ) != 0
        {
            let bytes = self.changes(g);
            (bytes.len() < full.len()).then(|| Bytes::from(bytes))
        } else {
            None
        };
        self.serial += 1;
        self.session = g.session;
        self.wave = g.wave;
        self.tick = g.tick;
        self.last_entity = g.next;
        self.last_event = g.journal.seq;
        self.bullet_ids.clear();
        self.bullet_ids.extend(g.bullets.iter().map(|b| b.id));
        Frame {
            id: self.serial,
            full,
            delta,
        }
    }
}
