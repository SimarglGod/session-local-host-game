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
    collections::HashMap,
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
    token: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    session: u32,
    command: Command,
}

enum Request {
    Join(
        Option<String>,
        bool,
        bool,
        bool,
        bool,
        bool,
        Option<Arc<AtomicU64>>,
        oneshot::Sender<Result<(u32, Value, Snapshots)>>,
    ),
    Act(u32, Envelope, oneshot::Sender<Result<()>>),
    Report(u32, u32, oneshot::Sender<Result<Value>>),
    Leave(u32),
}

struct Room {
    game: Game,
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
    delivered: HashMap<u32, Option<Arc<AtomicU64>>>,
}
impl Room {
    fn new() -> Self {
        Self {
            game: Game::default(),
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
            delivered: HashMap::new(),
        }
    }

    #[cfg(test)]
    fn connect(&mut self, token: Option<String>) -> Result<(u32, Value, Snapshots)> {
        self.connect_with_formats(token, false, false, false, false, false, None)
    }

    fn connect_with_formats(
        &mut self,
        token: Option<String>,
        front_tables: bool,
        binary_front_rows: bool,
        binary_aftershocks: bool,
        binary_full_shots: bool,
        binary_full_fronts: bool,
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
        self.snapshots
            .send_replace(self.stream.publish(&self.game, all));
    }
    fn leave(&mut self, id: u32) {
        self.delivered.remove(&id);
        self.legacy_delta.remove(&id);
        self.legacy_front_rows.remove(&id);
        self.legacy_aftershocks.remove(&id);
        self.legacy_full_shots.remove(&id);
        self.legacy_full_fronts.remove(&id);
        self.game.disconnect(id);
        self.offline.insert(id, Instant::now());
        self.publish();
    }
    fn cleanup(&mut self) {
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
    queued: usize,
    snapshots: u32,
}
impl SampleWindow {
    fn record(&mut self, game: &mut Game, micros: u64, queued: usize, published: bool) {
        if self.session != game.session {
            *self = Self {
                session: game.session,
                ..Default::default()
            };
        }
        self.steps.push(micros);
        self.queued = self.queued.max(queued);
        self.snapshots += u32::from(published);
        if self.steps.len() == HZ as usize {
            self.steps.sort_unstable();
            let percentile = |p: usize| self.steps[(p * self.steps.len()).div_ceil(100) - 1];
            game.diagnostics = Some(session_server::game::Diagnostics {
                tick_p95_us: percentile(95),
                tick_p99_us: percentile(99),
                queue_peak: self.queued,
                snapshots: self.snapshots,
                over_budget: self
                    .steps
                    .iter()
                    .filter(|&&us| us > 1_000_000 / HZ as u64)
                    .count() as u32,
            });
            self.steps.clear();
            self.snapshots = 0;
            self.queued = 0;
        }
    }
}
async fn simulate(mut rx: mpsc::Receiver<Request>) {
    let mut room = Room::new();
    let mut clock = interval(Duration::from_secs_f64(1. / HZ as f64));
    let mut steps = 0u32;
    let mut samples = SampleWindow::default();
    loop {
        tokio::select! {
            _=clock.tick()=>{
                steps=steps.wrapping_add(1);
                if steps%HZ==0{room.cleanup();}
                if room.game.intermission() && room.snapshots.receiver_count()>0{
                    let phase=room.game.phase;
                    room.game.step();
                    if room.game.phase!=phase || room.game.run.left%16==0{room.publish();}
                }else if room.game.phase=="practice" && !room.game.paused && room.snapshots.receiver_count()>0{
                    let started=Instant::now();
                    room.game.step();
                    let published=room.game.snapshot_due() || room.game.phase!="practice";
                    if published{room.publish();}
                    samples.record(&mut room.game,started.elapsed().as_micros()as u64,rx.len(),published);
                }
            }
            req=rx.recv()=>match req{
                None=>break,
                Some(Request::Join(token,front_tables,binary_front_rows,binary_aftershocks,binary_full_shots,binary_full_fronts,progress,tx))=>{
                    let result=room.connect_with_formats(token,front_tables,binary_front_rows,binary_aftershocks,binary_full_shots,binary_full_fronts,progress);
                    if let Err(Ok((id,_,_)))=tx.send(result){room.leave(id)}
                }
                Some(Request::Report(id,session,tx))=>{let _=tx.send(room.game.lab_report(id,session));}
                Some(Request::Leave(id))=>room.leave(id),
                Some(Request::Act(id,envelope,tx))=>{
                    // F2 level edits can arrive in batches. The next regular
                    // snapshot includes all of them. A paused room needs a push.
                    let input=matches!(envelope.command,Command::Input{..})
                        || !room.game.paused && matches!(envelope.command,Command::Level{..});
                    let result=room.game.command(id,envelope.session,envelope.command);
                    if !input && result.is_ok(){room.publish();}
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
        let mut ping = interval(Duration::from_secs(5));
        let mut last_seen = Instant::now();
        let mut last_chat = None::<Instant>;
        loop {
            tokio::select! {
                _=ping.tick()=>{
                    if last_seen.elapsed()>Duration::from_secs(15) ||
                        !matches!(timeout(TIMEOUT,ws.send(Message::Ping(Bytes::new()))).await,Ok(Ok(()))){break}
                }
                changed=snapshots.changed()=>{
                    if changed.is_err(){break}
                    let frame=snapshots.borrow_and_update().clone();
                    let data=frame.wire(last,hello.lz4);
                    if data.is_empty()||!send(&mut ws,data).await{break}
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
                    let Ok(env)=serde_json::from_slice::<Envelope>(&data)else{
                        if !error(&mut ws,"invalid_command").await{break}
                        continue
                    };
                    let (tx,rx)=oneshot::channel();
                    if matches!(env.command,Command::Talk{..}){
                        if last_chat.is_some_and(|s|s.elapsed()<Duration::from_millis(450)){continue}
                        last_chat=Some(Instant::now());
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
