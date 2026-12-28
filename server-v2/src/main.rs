use axum::{
    Router,
    body::Bytes,
    extract::{
        Request as HttpRequest, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header::CACHE_CONTROL},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use session_server::{
    PROTOCOL,
    game::{Command, Game, HZ, Result},
};
use std::{
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{interval, timeout},
};
use tower_http::services::ServeDir;

use session_server::game::stream::{Frame, Stream};
type Snapshots = watch::Receiver<Frame>;
type Hub = mpsc::Sender<Request>;
const TIMEOUT: Duration = Duration::from_secs(5);
// Bounded browser application receipts, not TCP write completion. The
// default remains the legacy stream until a capable client opts in.
const SNAPSHOT_CREDIT: usize = 6;
#[derive(Default)]
struct SnapshotCredit {
    enabled: bool,
    last_sent: Option<u64>,
    pending: VecDeque<u64>,
}
impl SnapshotCredit {
    fn available(&self) -> bool {
        !self.enabled || self.pending.len() < SNAPSHOT_CREDIT
    }
    fn sent(&mut self, id: u64) {
        self.last_sent = Some(id);
        if self.enabled {
            self.pending.push_back(id);
        }
    }
    fn acknowledge(&mut self, id: u64) {
        if !self.enabled {
            // Explicit opt-in before the first applied snapshot. A legacy
            // peer never sends this frame and gets the original behavior.
            if id == 0 {
                self.enabled = true;
                if let Some(last) = self.last_sent {
                    self.pending.push_back(last);
                }
            }
            return;
        }
        // Cumulative ACK only for an outstanding actually transmitted ID;
        // a future, stale or fabricated ID cannot grant additional credit.
        if let Some(index) = self.pending.iter().position(|&n| n == id) {
            self.pending.drain(..=index);
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotAck {
    snapshot_ack: u64,
}
// Process totals across all sockets. Count completed snapshot writes only.
static BENCH_QUEUE_DROPPED: AtomicU64 = AtomicU64::new(0);
static FULL_SENT: AtomicU64 = AtomicU64::new(0);
static DELTA_SENT: AtomicU64 = AtomicU64::new(0);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    v: u8,
    #[serde(default)]
    delta: bool,
    #[serde(default)]
    lz4: bool,
    #[serde(default)]
    front_tables: bool,
    #[serde(default)]
    shot_tables: bool,
    #[serde(default)]
    shape_runs: bool,
    #[serde(default)]
    binary_shots: bool,
    #[serde(default)]
    binary_front_rows: bool,
    #[serde(default)]
    binary_aftershocks: bool,
    #[serde(default)]
    binary_full_shots: bool,
    #[serde(default)]
    binary_full_fronts: bool,
    #[serde(default)]
    binary_moving: bool,
    #[serde(default)]
    binary_lines: bool,
    #[serde(default)]
    binary_enemies: bool,
    #[serde(default)]
    binary_xor_moving: bool,
    #[serde(default)]
    binary_events: bool,
    token: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    session: u32,
    command: Command,
}

// Local benchmark samples are accepted only in the instrumented host mode.
// No names, chat, addresses, tokens, browser agents, or arbitrary text.
#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct BenchRow {
    session: u32,
    tick: u32,
    seconds: f64,
    fps: u32,
    low1: u32,
    bytes_per_second: u64,
    frame_count: u32,
    frame_over50: u32,
    frame_times_us: Vec<u32>,
    frame_p95: Option<f64>,
    frame_p99: Option<f64>,
    frame_max: Option<f64>,
    render_p95: Option<f64>,
    decode_p95: Option<f64>,
    restore_p95: Option<f64>,
    heap: Option<u64>,
    queue: u64,
    visible: bool,
    online: u32,
    online_min: u32,
    phase: String,
    paused: bool,
    continuous: bool,
    width: u32,
    height: u32,
    fps_limit: u32,
    quality: String,
    renderer: String,
}
impl BenchRow {
    fn valid(&self) -> bool {
        self.seconds > 0.25
            && self.seconds < 120.
            && self.online <= 8
            && self.online_min <= self.online
            && matches!(
                self.phase.as_str(),
                "practice" | "shop" | "countdown" | "vote" | "reward" | "won" | "lost"
            )
            && self.width <= 16384
            && self.height <= 16384
            && matches!(self.quality.as_str(), "high" | "medium" | "low")
            && matches!(self.renderer.as_str(), "webgl2" | "canvas2d")
            && self.frame_over50 <= self.frame_count
            && self.frame_times_us.len() <= 120
            && self.frame_times_us.len() <= self.frame_count as usize
            && self.frame_times_us.iter().all(|&v| v <= 120_000_000)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BenchEnvelope {
    bench: BenchRow,
}
struct LocalTelemetry {
    tx: std::sync::mpsc::SyncSender<Value>,
    missed: u64,
    gap: bool,
    session: u32,
    last_event: u64,
    final_logged: bool,
    last_levels: HashMap<u32, Value>,
}
impl LocalTelemetry {
    fn open() -> Option<Self> {
        let dir = std::env::var_os("SESSION_TELEMETRY_DIR")?;
        let path = std::path::PathBuf::from(dir).join("live-bench.jsonl");
        let file = match std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(err) => {
                eprintln!("Local telemetry unavailable: {err}");
                return None;
            }
        };
        let (tx, rx) = std::sync::mpsc::sync_channel::<Value>(256);
        std::thread::spawn(move || {
            use std::io::Write;
            let mut out = std::io::BufWriter::new(file);
            while let Ok(row) = rx.recv() {
                if serde_json::to_writer(&mut out, &row).is_err()
                    || out.write_all(b"\n").is_err()
                    || out.flush().is_err()
                {
                    eprintln!("Local telemetry write failed");
                    break;
                }
            }
        });
        Some(Self::new(tx))
    }
    fn new(tx: std::sync::mpsc::SyncSender<Value>) -> Self {
        Self {
            tx,
            missed: 0,
            gap: false,
            session: 0,
            last_event: 0,
            final_logged: false,
            last_levels: HashMap::new(),
        }
    }
    fn record(&mut self, row: Value) -> bool {
        if self.tx.try_send(row).is_err() {
            self.missed += 1;
            self.gap = true;
            return false;
        }
        true
    }
    fn server(&mut self, game: &Game) {
        // A saturated writer must not advance the delta base. Replay any
        // events still retained by the game and include all levels after a gap.
        let new_session = self.session != game.session;
        let baseline = new_session || self.gap;
        let (mut row, last) = game.telemetry_summary(if new_session { 0 } else { self.last_event });
        let mut changed_levels = Vec::new();
        if let Some(players) = row["players"].as_array_mut() {
            for p in players {
                if let Some(slot) = p["slot"].as_u64().map(|n| n as u32) {
                    if !baseline && self.last_levels.get(&slot) == Some(&p["levels"]) {
                        p.as_object_mut().unwrap().remove("levels");
                    } else {
                        changed_levels.push((slot, p["levels"].clone()));
                    }
                }
            }
        }
        let final_result = if new_session || !self.final_logged {
            game.match_debrief()
        } else {
            None
        };
        let has_final = final_result.is_some();
        if let Some(debrief) = final_result {
            row["debrief"] = debrief;
        }
        if self.record(json!({
            "source":"server","time_ms":unix_ms(),"dropped":self.missed,"gap":self.gap,
            "bench_queue_dropped":BENCH_QUEUE_DROPPED.load(Ordering::Relaxed),
            "full_sent":FULL_SENT.load(Ordering::Relaxed),
            "delta_sent":DELTA_SENT.load(Ordering::Relaxed),
            "sample":row
        })) {
            if new_session {
                self.final_logged = false;
            }
            if has_final {
                self.final_logged = true;
            }
            self.session = game.session;
            self.last_event = last;
            self.gap = false;
            if baseline {
                self.last_levels.clear();
            }
            self.last_levels.extend(changed_levels);
        }
    }
}
fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
enum Request {
    Join(
        Option<String>,
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
        Option<Arc<AtomicU64>>,
        oneshot::Sender<Result<(u32, Value, Snapshots)>>,
    ),
    Act(u32, Envelope, oneshot::Sender<Result<()>>),
    Bench(u32, BenchRow),
    Report(u32, u32, oneshot::Sender<Result<Value>>),
    Leave(u32),
}

struct Room {
    game: Game,
    telemetry: Option<LocalTelemetry>,
    next_id: u32,
    tokens: HashMap<String, u32>,
    offline: HashMap<u32, Instant>,
    snapshots: watch::Sender<Frame>,
    stream: Stream,
    legacy_delta: std::collections::HashSet<u32>,
    legacy_front_rows: std::collections::HashSet<u32>,
    legacy_aftershocks: std::collections::HashSet<u32>,
    legacy_full_shots: std::collections::HashSet<u32>,
    legacy_full_fronts: std::collections::HashSet<u32>,
    legacy_moving: std::collections::HashSet<u32>,
    legacy_lines: std::collections::HashSet<u32>,
    legacy_enemies: std::collections::HashSet<u32>,
    legacy_xor_moving: std::collections::HashSet<u32>,
    legacy_events: std::collections::HashSet<u32>,
    delivered: HashMap<u32, Option<Arc<AtomicU64>>>,
}
impl Room {
    fn new() -> Self {
        Self {
            game: Game::default(),
            telemetry: LocalTelemetry::open(),
            tokens: HashMap::new(),
            offline: HashMap::new(),
            next_id: 0,
            snapshots: watch::channel(Frame::default()).0,
            stream: Stream::default(),
            legacy_delta: Default::default(),
            legacy_front_rows: Default::default(),
            legacy_aftershocks: Default::default(),
            legacy_full_shots: Default::default(),
            legacy_full_fronts: Default::default(),
            legacy_moving: Default::default(),
            legacy_lines: Default::default(),
            legacy_enemies: Default::default(),
            legacy_xor_moving: Default::default(),
            legacy_events: Default::default(),
            delivered: HashMap::new(),
        }
    }

    #[cfg(test)]
    fn connect(&mut self, token: Option<String>) -> Result<(u32, Value, Snapshots)> {
        self.connect_with_formats(
            token, false, false, false, false, false, false, false, false, false, false, None,
        )
    }

    fn connect_with_formats(
        &mut self,
        token: Option<String>,
        front_tables: bool,
        binary_front_rows: bool,
        binary_aftershocks: bool,
        binary_full_shots: bool,
        binary_full_fronts: bool,
        binary_moving: bool,
        binary_lines: bool,
        binary_enemies: bool,
        binary_xor_moving: bool,
        binary_events: bool,
        progress: Option<Arc<AtomicU64>>,
    ) -> Result<(u32, Value, Snapshots)> {
        let (token, id) = if let Some(token) = token {
            let id = *self.tokens.get(&token).ok_or("expired")?;
            let player = self.game.players.get_mut(&id).ok_or("expired")?;
            if player.online {
                return Err("duplicate");
            }
            player.online = true;
            self.offline.remove(&id);
            (token, id)
        } else {
            self.next_id += 1;
            let id = self.next_id;
            self.game.join(id)?;
            let token = format!("{:032x}", rand::random::<u128>());
            self.tokens.insert(token.clone(), id);
            (token, id)
        };
        let mut welcome = self.game.welcome(id);
        welcome["token"] = json!(token);
        welcome["local_bench"] = json!(self.telemetry.is_some());
        welcome["snapshot_credit"] = json!(SNAPSHOT_CREDIT);
        if progress.is_some() && !front_tables {
            self.legacy_delta.insert(id);
        }
        if progress.is_some() && !binary_front_rows {
            self.legacy_front_rows.insert(id);
        }
        // Full packets also use the aftershock wrapper, so even a
        // full-only legacy client must downgrade the room before joining.
        if !binary_aftershocks {
            self.legacy_aftershocks.insert(id);
        }
        if !binary_full_shots {
            self.legacy_full_shots.insert(id);
        }
        if !binary_full_fronts {
            self.legacy_full_fronts.insert(id);
        }
        if !binary_moving {
            self.legacy_moving.insert(id);
        }
        if !binary_lines {
            self.legacy_lines.insert(id);
        }
        if !binary_enemies {
            self.legacy_enemies.insert(id);
        }
        if !binary_xor_moving {
            self.legacy_xor_moving.insert(id);
        }
        if !binary_events {
            self.legacy_events.insert(id);
        }
        self.delivered.insert(id, progress);
        self.publish();
        Ok((id, welcome, self.snapshots.subscribe()))
    }
    fn publish(&mut self) {
        let current = self.stream.last_id();
        let all = current > 0
            && !self.delivered.is_empty()
            && self.delivered.values().all(|sent| {
                sent.as_ref()
                    .is_some_and(|s| s.load(Ordering::Acquire) == current)
            });
        self.stream.front_tables = self.legacy_delta.is_empty();
        self.stream.binary_front_rows = self.legacy_front_rows.is_empty();
        self.stream.binary_aftershocks = self.legacy_aftershocks.is_empty();
        self.stream.binary_full_shots = self.legacy_full_shots.is_empty();
        self.stream.binary_full_fronts = self.legacy_full_fronts.is_empty();
        self.stream.binary_moving = self.legacy_moving.is_empty();
        self.stream.binary_lines = self.legacy_lines.is_empty();
        self.stream.binary_enemies = self.legacy_enemies.is_empty();
        self.stream.binary_xor_moving = self.legacy_xor_moving.is_empty();
        self.stream.binary_events = self.legacy_events.is_empty();
        self.snapshots
            .send_replace(self.stream.publish(&self.game, all));
        // Persist the actual outcome at receipt, even if the host immediately
        // restarts before the ordinary one-second measurement sample.
        if matches!(self.game.phase, "won" | "lost")
            && let Some(log) = &mut self.telemetry
            && (!log.final_logged || log.session != self.game.session)
        {
            log.server(&self.game);
        }
    }
    fn leave(&mut self, id: u32) {
        self.delivered.remove(&id);
        self.legacy_delta.remove(&id);
        self.legacy_front_rows.remove(&id);
        self.legacy_aftershocks.remove(&id);
        self.legacy_full_shots.remove(&id);
        self.legacy_full_fronts.remove(&id);
        self.legacy_moving.remove(&id);
        self.legacy_lines.remove(&id);
        self.legacy_enemies.remove(&id);
        self.legacy_xor_moving.remove(&id);
        self.legacy_events.remove(&id);
        self.game.disconnect(id);
        self.offline.insert(id, Instant::now());
        self.publish();
    }
    fn cleanup(&mut self) {
        if let Some(log) = &mut self.telemetry {
            log.server(&self.game);
        }
        let g = &mut self.game;
        let expired = |id: &u32| {
            self.offline
                .get(id)
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(30))
        };
        if !self.offline.keys().any(expired) {
            return;
        }
        let mut changed = false;
        if expired(&g.host)
            && let Some(p) = g.players.values().find(|p| p.online)
        {
            g.host = p.id;
            changed = true;
        }
        if g.phase == "lobby" {
            g.players.retain(|id, _| !expired(id));
            if !g.players.contains_key(&g.host) {
                g.host = g.players.keys().next().copied().unwrap_or_default();
            }
            self.tokens.retain(|_, id| g.players.contains_key(id));
            self.offline.retain(|id, _| g.players.contains_key(id));
            changed = true;
        }
        if changed {
            self.publish();
        }
    }
}

#[derive(Default)]
struct SampleWindow {
    session: u32,
    steps: Vec<u64>,
    intervals: Vec<u64>,
    delays: Vec<u64>,
    previous_start: Option<Instant>,
    previous_frame: Option<u64>,
    queued: usize,
    snapshots: u32,
    extra_snapshots: u32,
}
impl SampleWindow {
    fn idle(&mut self) {
        self.previous_start = None;
        self.previous_frame = None;
    }
    fn record(
        &mut self,
        room: &mut Room,
        scheduled: Instant,
        started: Instant,
        micros: u64,
        queued: usize,
        published: bool,
    ) {
        let game = &mut room.game;
        if self.session != game.session {
            *self = Self {
                session: game.session,
                ..Default::default()
            };
        }
        if let Some(previous) = self.previous_start.replace(started) {
            self.intervals
                .push(started.duration_since(previous).as_micros() as u64);
        }
        self.delays
            .push(started.saturating_duration_since(scheduled).as_micros() as u64);
        // The stream serial includes joins, leaves, cleanup and command
        // publications. Exclude the current tick's ordinary publication.
        let frame = room.stream.last_id();
        if let Some(previous) = self.previous_frame.replace(frame) {
            self.extra_snapshots += (frame - previous) as u32 - u32::from(published);
        }
        self.steps.push(micros);
        self.queued = self.queued.max(queued);
        self.snapshots += u32::from(published);
        if self.steps.len() == HZ as usize {
            self.steps.sort_unstable();
            self.intervals.sort_unstable();
            self.delays.sort_unstable();
            let percentile = |samples: &[u64], p: usize| {
                let rank = (p * samples.len()).div_ceil(100);
                if rank == 0 { 0 } else { samples[rank - 1] }
            };
            game.diagnostics = Some(session_server::game::Diagnostics {
                tick_p95_us: percentile(&self.steps, 95),
                tick_p99_us: percentile(&self.steps, 99),
                tick_interval_p95_us: percentile(&self.intervals, 95),
                tick_interval_max_us: percentile(&self.intervals, 100),
                tick_late_p95_us: percentile(&self.delays, 95),
                tick_late_max_us: percentile(&self.delays, 100),
                queue_peak: self.queued,
                snapshots: self.snapshots,
                extra_snapshots: self.extra_snapshots,
                over_budget: self
                    .steps
                    .iter()
                    .filter(|&&us| us > 1_000_000 / HZ as u64)
                    .count() as u32,
            });
            self.steps.clear();
            self.intervals.clear();
            self.delays.clear();
            self.snapshots = 0;
            self.extra_snapshots = 0;
            self.queued = 0;
        }
    }
}
async fn simulate(mut rx: mpsc::Receiver<Request>) {
    let mut room = Room::new();
    // Opt-in QA only: correlate a live coordination receipt with the
    // authoritative frame and socket, without names or command payloads.
    let trace_coordination = std::env::var_os("SESSION_TRACE_COORDINATION").is_some();
    let mut clock = interval(Duration::from_secs_f64(1. / HZ as f64));
    let mut steps = 0u32;
    let mut samples = SampleWindow::default();
    loop {
        tokio::select! {
            scheduled=clock.tick()=>{
                steps=steps.wrapping_add(1);
                if steps%HZ==0{room.cleanup();}
                if room.game.simulation_active() && room.snapshots.receiver_count()>0{
                    let started=Instant::now();
                    let phase=room.game.phase;
                    room.game.step();
                    let published=room.game.snapshot_due() || room.game.phase!=phase;
                    if published{room.publish();}
                    samples.record(&mut room,scheduled.into_std(),started,started.elapsed().as_micros()as u64,rx.len(),published);
                    continue;
                }
                samples.idle();
                if room.game.intermission() && !room.game.paused && room.snapshots.receiver_count()>0{
                    // Explicit historical offline calibration only.
                    let phase=room.game.phase;
                    room.game.step();
                    if room.game.phase!=phase || room.game.run.left%16==0{room.publish();}
                }
            }
            req=rx.recv()=>match req{
                None=>break,
                Some(Request::Join(token,front_tables,binary_front_rows,binary_aftershocks,binary_full_shots,binary_full_fronts,binary_moving,binary_lines,binary_enemies,binary_xor_moving,binary_events,progress,tx))=>{
                    let result=room.connect_with_formats(token,front_tables,binary_front_rows,binary_aftershocks,binary_full_shots,binary_full_fronts,binary_moving,binary_lines,binary_enemies,binary_xor_moving,binary_events,progress);
                    if let Err(Ok((id,_,_)))=tx.send(result){room.leave(id)}
                }
                Some(Request::Report(id,session,tx))=>{let _=tx.send(room.game.lab_report(id,session));}
                Some(Request::Leave(id))=>room.leave(id),
                Some(Request::Bench(id,sample))=>{
                    if room.game.session==sample.session && room.game.players.get(&id).is_some_and(|p|p.online)
                        && let Some(log)=&mut room.telemetry {
                        log.record(json!({"source":"client","slot":id,"time_ms":unix_ms(),"sample":sample}));
                    }
                }
                Some(Request::Act(id,envelope,tx))=>{
                    // F2 level edits can arrive in batches. The next regular
                    // snapshot includes all of them. A paused room needs a push.
                    let input=matches!(envelope.command,Command::Input{..})
                        || !room.game.paused && matches!(envelope.command,Command::Level{..});
                    let mark=trace_coordination && matches!(envelope.command,Command::Ping{..});
                    let result=room.game.command(id,envelope.session,envelope.command);
                    if !input && result.is_ok(){room.publish();}
                    if mark {eprintln!("Coordination authority time_ms={} slot={} session={} tick={} frame={} result={:?}",unix_ms(),id,room.game.session,room.game.tick,room.stream.last_id(),result);}
                    let _=tx.send(result);
                }
            }
        }
    }
}

async fn send(ws: &mut WebSocket, data: Bytes) -> bool {
    matches!(
        timeout(TIMEOUT, ws.send(Message::Binary(data))).await,
        Ok(Ok(()))
    )
}
async fn error(ws: &mut WebSocket, code: &str) -> bool {
    send(ws, json!({"op":"error","code":code}).to_string().into()).await
}

async fn handle(mut ws: WebSocket, hub: Hub) {
    let Ok(Some(Ok(Message::Binary(first)))) = timeout(TIMEOUT, ws.recv()).await else {
        return;
    };
    let Ok(hello) = serde_json::from_slice::<Hello>(&first) else {
        error(&mut ws, "invalid_hello").await;
        return;
    };
    if hello.v != PROTOCOL {
        error(&mut ws, "version").await;
        return;
    }
    let (tx, rx) = oneshot::channel();
    let progress = hello.delta.then(|| Arc::new(AtomicU64::new(0)));
    if hub
        .send(Request::Join(
            hello.token,
            hello.front_tables && hello.shot_tables && hello.shape_runs && hello.binary_shots,
            hello.binary_front_rows,
            hello.binary_aftershocks,
            hello.binary_full_shots,
            hello.binary_full_fronts,
            hello.binary_moving,
            hello.binary_lines,
            hello.binary_enemies,
            hello.binary_xor_moving,
            hello.binary_events,
            progress.clone(),
            tx,
        ))
        .await
        .is_err()
    {
        return;
    }
    let (id, welcome, mut snapshots) = match rx.await {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            error(&mut ws, e).await;
            return;
        }
        Err(_) => return,
    };
    if send(&mut ws, welcome.to_string().into()).await {
        snapshots.mark_changed();
        let mut last = None;
        let mut credit = SnapshotCredit::default();
        let mut ping = interval(Duration::from_secs(5));
        let mut last_seen = Instant::now();
        let mut last_chat = None::<Instant>;
        let mut last_ping = None::<Instant>;
        let mut last_bench = None::<Instant>;
        let local_bench = welcome["local_bench"] == true;
        let trace_coordination = std::env::var_os("SESSION_TRACE_COORDINATION").is_some();
        loop {
            tokio::select! {
                _=ping.tick()=>{
                    if last_seen.elapsed()>Duration::from_secs(15) ||
                        !matches!(timeout(TIMEOUT,ws.send(Message::Ping(Bytes::new()))).await,Ok(Ok(()))){break}
                }
                changed=snapshots.changed(), if credit.available()=>{
                    if changed.is_err(){break}
                    let frame=snapshots.borrow_and_update().clone();
                    let (data,delta)=frame.wire_with_kind(last,hello.lz4);
                    let started=trace_coordination.then(Instant::now);
                    if data.is_empty()||!send(&mut ws,data).await{break}
                    credit.sent(frame.id);
                    if let Some(start)=started && start.elapsed()>=Duration::from_millis(100) {eprintln!("Coordination slow write time_ms={} slot={} frame={} elapsed_ms={}",unix_ms(),id,frame.id,start.elapsed().as_millis());}
                    if local_bench {
                        let counter=if delta{&DELTA_SENT}else{&FULL_SENT};
                        counter.fetch_add(1,Ordering::Relaxed);
                    }
                    if let Some(sent)=&progress {
                        last=Some(frame.id);
                        sent.store(frame.id,Ordering::Release);
                    }
                }
                message=ws.recv()=>{
                    last_seen=Instant::now();
                    let data=match message{
                        Some(Ok(Message::Binary(b)))=>b,
                        Some(Ok(Message::Pong(_)|Message::Ping(_)))=>continue,
                        _=>break,
                    };
                    if data.starts_with(b"{\"snapshot_ack\":") {
                        if let Ok(ack)=serde_json::from_slice::<SnapshotAck>(&data) {
                            credit.acknowledge(ack.snapshot_ack);
                        }
                        continue;
                    }
                    if data.starts_with(b"{\"bench\":") {
                        if local_bench && last_bench.is_none_or(|s|s.elapsed()>=Duration::from_millis(750))
                            && let Ok(bench)=serde_json::from_slice::<BenchEnvelope>(&data)
                            && bench.bench.valid() {
                            last_bench=Some(Instant::now());
                            if hub.try_send(Request::Bench(id,bench.bench)).is_err(){
                                BENCH_QUEUE_DROPPED.fetch_add(1,Ordering::Relaxed);
                            }
                        }
                        continue;
                    }
                    let Ok(env)=serde_json::from_slice::<Envelope>(&data)else{
                        if !error(&mut ws,"invalid_command").await{break}
                        continue
                    };
                    let (tx,rx)=oneshot::channel();
                    if matches!(env.command,Command::Talk{..}){
                        if last_chat.is_some_and(|s|s.elapsed()<Duration::from_millis(450)){continue}
                        last_chat=Some(Instant::now());
                    }
                    if matches!(env.command,Command::Ping{..}){
                        if trace_coordination {eprintln!("Coordination socket time_ms={} slot={} session={}",unix_ms(),id,env.session);}
                        // Bound rejected/spammed messages too; the simulation
                        // independently enforces one new mark per slot/second.
                        if last_ping.is_some_and(|s|s.elapsed()<Duration::from_millis(250)){continue}
                        last_ping=Some(Instant::now());
                    }
                    if matches!(env.command,Command::Report){
                        let (reply,response)=oneshot::channel();
                        if hub.send(Request::Report(id,env.session,reply)).await.is_err(){break}
                        match response.await{
                            Ok(Ok(value))=>if !send(&mut ws,serde_json::to_vec(&value).unwrap().into()).await{break},
                            Ok(Err(code))=>if !error(&mut ws,code).await{break},
                            Err(_)=>break,
                        }
                        continue;
                    }
                    if hub.send(Request::Act(id,env,tx)).await.is_err(){break}
                    match rx.await{
                        Ok(Ok(()))=>{},Ok(Err(code))=>if !error(&mut ws,code).await{break},Err(_)=>break,
                    }
                }
            }
        }
    }
    let _ = hub.send(Request::Leave(id)).await;
}

async fn upgrade(State(hub): State<Hub>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
    if let Some(origin) = headers.get("origin") {
        let host = headers
            .get("host")
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default();
        if origin != format!("http://{host}").as_str() {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    ws.max_message_size(2048)
        .max_frame_size(2048)
        .on_upgrade(move |socket| handle(socket, hub))
}

// Localhost has a stable origin across different extracted builds. Do not
// let an older browser client/atlas survive a server upgrade through HTTP
// heuristic caching. This affects static startup requests, not WebSocket
// snapshots or per-frame rendering. Assets are loaded once per browser page.
async fn fresh_client_files(request: HttpRequest, next: Next) -> Response {
    let path = request.uri().path();
    let local_file = path == "/"
        || path.starts_with("/v2")
        || path.starts_with("/js/")
        || path.starts_with("/assets/");
    let mut response = next.run(request).await;
    if local_file {
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let addr: SocketAddr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:8088".into())
        .parse()
        .expect("expected IP:port");
    if !std::path::Path::new("public/v2/index.html").is_file() {
        return Err(std::io::Error::other(
            "Run from the folder containing public/v2",
        ));
    }
    let (hub, rx) = mpsc::channel(128);
    tokio::spawn(simulate(rx));
    let app = Router::new()
        .route("/", get(|| async { Redirect::temporary("/v2/") }))
        .route("/ws", get(upgrade))
        .with_state(hub)
        .nest_service("/assets", ServeDir::new("public/assets"))
        .nest_service("/js", ServeDir::new("public/js"))
        .nest_service("/v2", ServeDir::new("public/v2"))
        .layer(middleware::from_fn(fresh_client_files));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("Session v2 practice http://{}/v2/", listener.local_addr()?);
    axum::serve(listener, app).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_credit_tracks_sent_frames_not_id_distance() {
        let mut credit = SnapshotCredit::default();
        for id in 1..=12 {
            credit.sent(id);
        }
        assert!(credit.available());
        credit.acknowledge(100); // no unsolicited activation
        assert!(!credit.enabled);
        credit.acknowledge(0);
        assert_eq!(credit.pending.iter().copied().collect::<Vec<_>>(), vec![12]);
        for id in [14, 18, 22, 25, 30] {
            credit.sent(id);
        }
        assert!(!credit.available());
        for fake in [0, 11, 13, 31, u64::MAX] {
            credit.acknowledge(fake);
        }
        assert!(!credit.available());
        credit.acknowledge(18);
        assert_eq!(
            credit.pending.iter().copied().collect::<Vec<_>>(),
            vec![22, 25, 30]
        );
        assert!(credit.available());
        credit.acknowledge(30);
        assert!(credit.pending.is_empty());
    }

    #[test]
    fn telemetry_resumes_with_a_complete_baseline_after_queue_pressure() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut log = LocalTelemetry::new(tx);
        let mut game = Game::default();
        game.join(1).unwrap();
        log.server(&game);
        let first = rx.try_recv().unwrap();
        assert_eq!(first["gap"], false);
        assert!(first["sample"]["players"][0]["levels"].is_object());
        game.join(2).unwrap();
        assert!(log.record(json!({"source":"client"})));
        log.server(&game);
        assert_eq!(log.last_levels.len(), 1);
        assert_eq!(rx.try_recv().unwrap()["source"], "client");
        log.server(&game);
        let recovered = rx.try_recv().unwrap();
        assert_eq!(recovered["gap"], true);
        assert_eq!(recovered["dropped"], 1);
        assert!(recovered["sample"]["players"][0]["levels"].is_object());
        assert!(recovered["sample"]["players"][1]["levels"].is_object());
        assert_eq!(log.last_levels.len(), 2);
        log.server(&game);
        let resumed = rx.try_recv().unwrap();
        assert_eq!(resumed["gap"], false);
        assert_eq!(resumed["dropped"], 1);
        assert!(resumed["sample"]["players"][0].get("levels").is_none());
    }

    #[test]
    fn final_debrief_retries_after_a_full_writer_and_resets_on_new_session() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut log = LocalTelemetry::new(tx);
        let mut game = Game::default();
        game.join(1).unwrap();
        log.server(&game);
        game.phase = "won";
        log.server(&game);
        assert!(log.gap && !log.final_logged);
        rx.try_recv().unwrap();
        log.server(&game);
        let completed = rx.try_recv().unwrap();
        assert_eq!(completed["gap"], true);
        assert_eq!(completed["sample"]["debrief"]["reason"], "victory");
        assert!(log.final_logged);
        log.server(&game);
        assert!(rx.try_recv().unwrap()["sample"].get("debrief").is_none());
        game.session += 1;
        log.server(&game);
        assert_eq!(
            rx.try_recv().unwrap()["sample"]["debrief"]["reason"],
            "victory"
        );
    }

    #[test]
    fn tick_window_distinguishes_schedule_from_work_and_excludes_pauses() {
        let mut room = Room::new();
        let mut samples = SampleWindow::default();
        let mut due = Instant::now();
        for i in 0..HZ {
            if i == 2 {
                room.publish();
            }
            if i == 4 {
                samples.idle();
                due += Duration::from_secs(30);
            }
            let delay = if i == 8 { 2000 } else { 100 };
            let published = i % 2 == 0;
            if published {
                room.publish();
            }
            samples.record(
                &mut room,
                due,
                due + Duration::from_micros(delay),
                300,
                0,
                published,
            );
            due += Duration::from_micros(15_625);
        }
        let result = room.game.diagnostics.unwrap();
        assert_eq!(result.tick_p99_us, 300);
        assert_eq!(result.tick_interval_p95_us, 15_625);
        assert_eq!(result.tick_interval_max_us, 17_525);
        assert_eq!(result.tick_late_p95_us, 100);
        assert_eq!(result.tick_late_max_us, 2000);
        assert_eq!(result.snapshots, HZ / 2);
        assert_eq!(result.extra_snapshots, 1);
    }

    #[test]
    fn host_timeout_when_everyone_is_offline() {
        let mut room = Room::new();
        let (a, wa, _) = room.connect(None).unwrap();
        let (b, wb, _) = room.connect(None).unwrap();
        room.leave(a);
        room.leave(b);
        room.offline
            .insert(a, Instant::now() - Duration::from_secs(31));
        room.cleanup();
        assert_eq!(room.game.host, b);
        assert!(matches!(
            room.connect(Some(wa["token"].as_str().unwrap().into())),
            Err("expired")
        ));
        assert_eq!(
            room.connect(Some(wb["token"].as_str().unwrap().into()))
                .unwrap()
                .0,
            b
        );
        assert_eq!(room.tokens.len(), 1);
    }
    #[test]
    fn one_slow_writer_restores_full_for_the_whole_room() {
        let mut room = Room::new();
        let (id, _, rx) = room.connect(None).unwrap();
        let (other, hello, _) = room.connect(None).unwrap();
        room.leave(other);
        let sent = Arc::new(AtomicU64::new(0));
        room.delivered.insert(id, Some(sent.clone()));
        room.game.phase = "practice";
        room.game.tick = 2;
        room.publish();
        let first = rx.borrow().clone();
        assert!(!first.select(None).is_empty());
        sent.store(first.id, Ordering::Release);
        room.game.tick = 4;
        room.publish();
        let next = rx.borrow().clone();
        assert!(next.select(None).is_empty());
        assert!(!next.select(Some(first.id)).is_empty());
        // Skip acknowledgement, which can occur while a writer is blocked.
        room.game.tick = 6;
        room.publish();
        let recovery = rx.borrow().clone();
        let full: Value = serde_json::from_slice(&recovery.select(Some(first.id))).unwrap();
        assert_eq!(full["op"], "full");
        assert_eq!(full["tick"], 6);
        sent.store(recovery.id, Ordering::Release);
        room.game.tick = 8;
        let (_, _, second) = room
            .connect(Some(hello["token"].as_str().unwrap().into()))
            .unwrap();
        assert!(!second.borrow().select(None).is_empty());
    }
}
