use axum::{
    Router,
    body::Bytes,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode},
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
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{interval, timeout},
};
use tower_http::services::ServeDir;

type Snapshots = watch::Receiver<Bytes>;
type Hub = mpsc::Sender<Request>;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    v: u8,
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
        oneshot::Sender<Result<(u32, Value, Snapshots)>>,
    ),
    Act(u32, Envelope, oneshot::Sender<Result<()>>),
    Leave(u32),
}

struct Room {
    game: Game,
    next_id: u32,
    tokens: HashMap<String, u32>,
    offline: HashMap<u32, Instant>,
    snapshots: watch::Sender<Bytes>,
}
impl Room {
    fn connect(&mut self, token: Option<String>) -> Result<(u32, Value, Snapshots)> {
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
        self.publish();
        Ok((id, welcome, self.snapshots.subscribe()))
    }
    fn publish(&self) {
        self.snapshots.send_replace(Bytes::from(
            serde_json::to_vec(&self.game.snapshot()).unwrap(),
        ));
    }
    fn leave(&mut self, id: u32) {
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
            self.tokens.retain(|_, id| g.players.contains_key(id));
            self.offline.retain(|id, _| g.players.contains_key(id));
            changed = true;
        }
        if changed {
            self.publish();
        }
    }
}

async fn simulate(mut rx: mpsc::Receiver<Request>) {
    let mut room = Room {
        game: Game::default(),
        tokens: HashMap::new(),
        offline: HashMap::new(),
        next_id: 0,
        snapshots: watch::channel(Bytes::new()).0,
    };
    let mut clock = interval(Duration::from_secs_f64(1. / HZ as f64));
    let mut steps = 0u32;
    loop {
        tokio::select! {
            biased;
            _=clock.tick()=>{
                steps=steps.wrapping_add(1);
                if steps%HZ==0{room.cleanup();}
                if room.game.phase=="practice" && room.snapshots.receiver_count()>0{
                    room.game.step();
                    if room.game.tick%2==0 || room.game.phase!="practice"{room.publish();}
                }
            }
            req=rx.recv()=>match req{
                None=>break,
                Some(Request::Join(token,tx))=>{
                    let result=room.connect(token);
                    if let Err(Ok((id,_,_)))=tx.send(result){room.leave(id)}
                }
                Some(Request::Leave(id))=>room.leave(id),
                Some(Request::Act(id,envelope,tx))=>{
                    let input=matches!(envelope.command,Command::Input{..});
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
    if hub.send(Request::Join(hello.token, tx)).await.is_err() {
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
        let mut ping = interval(Duration::from_secs(5));
        let mut last_seen = Instant::now();
        loop {
            tokio::select! {
                _=ping.tick()=>{
                    if last_seen.elapsed()>Duration::from_secs(15) ||
                        !matches!(timeout(TIMEOUT,ws.send(Message::Ping(Bytes::new()))).await,Ok(Ok(()))){break}
                }
                changed=snapshots.changed()=>{
                    if changed.is_err(){break}
                    let data=snapshots.borrow_and_update().clone();
                    if !send(&mut ws,data).await{break}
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
        .nest_service("/v2", ServeDir::new("public/v2"));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("Session v2 practice http://{}/v2/", listener.local_addr()?);
    axum::serve(listener, app).await
}
