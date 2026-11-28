//! Presentation Studio — เซิร์ฟเวอร์หลัก (Rust)
//!
//!  /               หน้าควบคุม (Operator)
//!  /output/led     หน้าแสดงผลสำหรับจอ LED
//!  /output/stream  หน้าแสดงผลสำหรับ Live streaming (OBS Browser Source / vMix Web Input)
//!  /ws             WebSocket ซิงก์สถานะแบบเรียลไทม์

mod convert;
mod model;

use axum::{
    body::{Body, Bytes},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, DefaultBodyLimit, Multipart, Path as UrlPath, Query, Request, State,
    },
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use model::{CmdOutcome, Meta, OutputSettings, Studio, StudioState};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{io::AsyncWriteExt, sync::mpsc, sync::Notify};
use tower::ServiceExt;
use tower_http::services::ServeFile;

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------
struct Config {
    port: u16,
    host: String,
    pres_dir: PathBuf,
    upload_dir: PathBuf,
    state_file: PathBuf,
    slide_width: u32,
    max_upload_bytes: usize,
    access_key: Option<String>,
}

impl Config {
    fn from_env() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let data = PathBuf::from(env("DATA_DIR").unwrap_or_else(|| "data".into()));
        Self {
            port: env("PORT").and_then(|v| v.parse().ok()).unwrap_or(3000),
            host: env("HOST").unwrap_or_else(|| "0.0.0.0".into()),
            pres_dir: data.join("presentations"),
            upload_dir: data.join("uploads"),
            state_file: data.join("state.json"),
            slide_width: env("SLIDE_WIDTH").and_then(|v| v.parse().ok()).unwrap_or(1920),
            max_upload_bytes: env("MAX_UPLOAD_MB").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1024) * 1024 * 1024,
            access_key: env("ACCESS_KEY"),
        }
    }
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------
#[derive(Clone, PartialEq)]
enum Role {
    Unknown,
    Control,
    Output,
}

struct Client {
    id: String,
    role: Role,
    output: Option<String>,
    ip: String,
    since: u64,
    size: Option<String>,
    authed: bool,
    tx: mpsc::UnboundedSender<Message>,
}

struct App {
    cfg: Config,
    conv: convert::Converter,
    studio: Mutex<Studio>,
    clients: Mutex<HashMap<u64, Client>>,
    next_client: AtomicU64,
    save: Notify,
}

type Shared = Arc<App>;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn rand_hex(bytes: usize) -> String {
    (0..bytes).map(|_| format!("{:02x}", rand::random::<u8>())).collect()
}

impl App {
    fn send_where(&self, msg: &Value, filter: impl Fn(&Client) -> bool) {
        let text = msg.to_string();
        for c in self.clients.lock().unwrap().values() {
            if filter(c) {
                let _ = c.tx.send(Message::Text(text.clone().into()));
            }
        }
    }

    fn state_msg(&self) -> Value {
        json!({ "type": "state", "state": &self.studio.lock().unwrap().state })
    }

    fn library_msg(&self) -> Value {
        json!({ "type": "library", "items": self.studio.lock().unwrap().library_list() })
    }

    fn broadcast_state(&self) {
        let m = self.state_msg();
        self.send_where(&m, |_| true);
    }

    fn broadcast_library(&self) {
        let m = self.library_msg();
        self.send_where(&m, |_| true);
    }

    fn broadcast_clients(&self) {
        let list: Vec<Value> = self
            .clients
            .lock()
            .unwrap()
            .values()
            .map(|c| {
                json!({
                    "id": c.id,
                    "role": match c.role { Role::Control => "control", Role::Output => "output", Role::Unknown => "unknown" },
                    "output": c.output, "ip": c.ip, "since": c.since, "size": c.size,
                })
            })
            .collect();
        self.send_where(&json!({ "type": "clients", "clients": list }), |c| c.role == Role::Control);
    }

    fn persist(&self) {
        self.save.notify_one();
    }

    fn write_state_now(&self) {
        let json = serde_json::to_vec_pretty(&self.studio.lock().unwrap().state).unwrap_or_default();
        if let Err(e) = std::fs::write(&self.cfg.state_file, json) {
            eprintln!("บันทึกสถานะไม่สำเร็จ: {e}");
        }
    }

    fn key_ok(&self, headers: &HeaderMap, query_key: Option<&str>) -> bool {
        match &self.cfg.access_key {
            None => true,
            Some(k) => {
                headers.get("x-access-key").and_then(|v| v.to_str().ok()) == Some(k.as_str())
                    || query_key == Some(k.as_str())
            }
        }
    }

    fn meta_path(&self, id: &str) -> PathBuf {
        self.cfg.pres_dir.join(id).join("meta.json")
    }

    async fn save_meta(&self, meta: &Meta) {
        if let Ok(json) = serde_json::to_vec_pretty(meta) {
            let _ = tokio::fs::write(self.meta_path(&meta.id), json).await;
        }
    }
}

fn load_library(cfg: &Config) -> HashMap<String, Meta> {
    let mut lib = HashMap::new();
    let Ok(rd) = std::fs::read_dir(&cfg.pres_dir) else { return lib };
    for entry in rd.flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path().join("meta.json")) else { continue };
        let Ok(mut meta) = serde_json::from_str::<Meta>(&text) else { continue };
        if meta.status == "processing" {
            meta.status = "error".into();
            meta.error = Some("การแปลงไฟล์ถูกขัดจังหวะ (เซิร์ฟเวอร์รีสตาร์ท) — กรุณาอัปโหลดใหม่".into());
        }
        lib.insert(meta.id.clone(), meta);
    }
    lib
}

fn load_state(cfg: &Config, studio: &mut Studio) {
    if let Ok(text) = std::fs::read_to_string(&cfg.state_file) {
        if let Ok(saved) = serde_json::from_str::<StudioState>(&text) {
            studio.state.program = saved.program;
            studio.state.preview = saved.preview;
            for (name, mut o) in saved.outputs {
                o.test_pattern = false;
                studio.state.outputs.insert(name, o);
            }
        }
    }
    for key in [0, 1] {
        let r = if key == 0 { &studio.state.program } else { &studio.state.preview };
        if r.as_ref().is_some_and(|r| !studio.is_valid_ref(r)) {
            if key == 0 { studio.state.program = None } else { studio.state.preview = None }
        }
    }
}

// ---------------------------------------------------------------------------
// Embedded frontend (ฝังในไฟล์โปรแกรม ไม่ต้องมีโฟลเดอร์ public ตอนใช้งาน)
// ---------------------------------------------------------------------------
const CONTROL_HTML: &str = include_str!("../public/control.html");
const OUTPUT_HTML: &str = include_str!("../public/output.html");
const ASSETS: &[(&str, &str, &str)] = &[
    ("control.js", "text/javascript; charset=utf-8", include_str!("../public/control.js")),
    ("control.css", "text/css; charset=utf-8", include_str!("../public/control.css")),
    ("output.js", "text/javascript; charset=utf-8", include_str!("../public/output.js")),
];

fn html(body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

async fn static_asset(UrlPath(file): UrlPath<String>) -> Response {
    match ASSETS.iter().find(|(n, _, _)| *n == file) {
        Some((_, ct, body)) => ([(header::CONTENT_TYPE, *ct), (header::CACHE_CONTROL, "no-cache")], *body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---------------------------------------------------------------------------
// HTTP handlers
// ---------------------------------------------------------------------------
fn api_error(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn valid_media_file(file: &str) -> bool {
    let Some((stem, ext)) = file.rsplit_once('.') else { return false };
    if !matches!(ext, "png" | "jpg" | "webp") {
        return false;
    }
    let num = stem.strip_prefix("slide-").or_else(|| stem.strip_prefix("thumb-"));
    num.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

async fn media(State(app): State<Shared>, UrlPath((id, file)): UrlPath<(String, String)>, req: Request) -> Response {
    if !app.studio.lock().unwrap().library.contains_key(&id) || !valid_media_file(&file) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = app.cfg.pres_dir.join(&id).join("slides").join(&file);
    match ServeFile::new(path).oneshot(req).await {
        Ok(mut res) => {
            res.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=604800, immutable"));
            res.map(Body::new)
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn api_info(State(app): State<Shared>) -> Json<Value> {
    Json(json!({
        "capabilities": { "soffice": app.conv.soffice.is_some(), "pdftoppm": app.conv.pdftoppm.is_some() },
        "accepted": convert::accepted_ext(),
        "addresses": lan_addresses(),
        "port": app.cfg.port,
        "keyRequired": app.cfg.access_key.is_some(),
    }))
}

async fn api_list(State(app): State<Shared>) -> Json<Value> {
    Json(json!(app.studio.lock().unwrap().library_list()))
}

async fn api_state(State(app): State<Shared>) -> Json<Value> {
    Json(json!(&app.studio.lock().unwrap().state))
}

#[derive(Deserialize)]
struct KeyQuery {
    key: Option<String>,
}

async fn api_upload(
    State(app): State<Shared>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if !app.key_ok(&headers, q.key.as_deref()) {
        return api_error(StatusCode::UNAUTHORIZED, "ต้องใช้ access key");
    }
    let mut created: Vec<Meta> = Vec::new();
    loop {
        let mut field = match multipart.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) => return api_error(StatusCode::PAYLOAD_TOO_LARGE, format!("อัปโหลดไม่สำเร็จ: {e}")),
        };
        if field.name() != Some("files") {
            continue;
        }
        let original = field.file_name().unwrap_or("file").replace(['/', '\\'], "_");
        let ext = Path::new(&original)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !convert::is_accepted(&ext) {
            continue;
        }
        let id = rand_hex(6);
        let dir = app.cfg.pres_dir.join(&id);
        if tokio::fs::create_dir_all(&dir).await.is_err() {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, "สร้างโฟลเดอร์ไม่สำเร็จ");
        }
        let source = dir.join(format!("source.{ext}"));
        let mut size: u64 = 0;
        let write_result: Result<(), String> = async {
            let mut f = tokio::fs::File::create(&source).await.map_err(|e| e.to_string())?;
            while let Some(chunk) = field.chunk().await.map_err(|e| e.to_string())? {
                size += chunk.len() as u64;
                f.write_all(&chunk).await.map_err(|e| e.to_string())?;
            }
            f.flush().await.map_err(|e| e.to_string())
        }
        .await;
        if let Err(e) = write_result {
            let _ = tokio::fs::remove_dir_all(&dir).await;
            return api_error(StatusCode::PAYLOAD_TOO_LARGE, format!("อัปโหลดไม่สำเร็จ: {e}"));
        }
        let name = Path::new(&original).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let meta = Meta {
            id: id.clone(),
            name,
            original_name: original,
            kind: ext,
            size,
            status: "processing".into(),
            pages: 0,
            created_at: now_ms(),
            error: None,
            width: 0,
            height: 0,
            slide_ext: None,
            thumb_ext: None,
            convert_ms: None,
        };
        app.studio.lock().unwrap().library.insert(id.clone(), meta.clone());
        app.save_meta(&meta).await;
        created.push(meta);
        tokio::spawn(process_presentation(app.clone(), id, source));
    }
    if created.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            format!("ไม่มีไฟล์ หรือชนิดไฟล์ไม่รองรับ (รองรับ {})", convert::accepted_ext().join(", ")),
        );
    }
    app.broadcast_library();
    Json(json!(created)).into_response()
}

async fn process_presentation(app: Shared, id: String, source: PathBuf) {
    let started = std::time::Instant::now();
    let dir = app.cfg.pres_dir.join(&id);
    let result = app.conv.convert(&source, &dir, app.cfg.slide_width).await;
    let meta = {
        let mut studio = app.studio.lock().unwrap();
        let Some(meta) = studio.library.get_mut(&id) else { return }; // ถูกลบระหว่างแปลง
        match result {
            Ok(r) => {
                meta.status = "ready".into();
                meta.error = None;
                meta.pages = r.pages;
                meta.width = r.width;
                meta.height = r.height;
                meta.slide_ext = Some(r.slide_ext);
                meta.thumb_ext = Some(r.thumb_ext);
                meta.convert_ms = Some(started.elapsed().as_millis() as u64);
                println!("✔ แปลง \"{}\" สำเร็จ {} หน้า ({} ms)", meta.original_name, meta.pages, started.elapsed().as_millis());
            }
            Err(e) => {
                eprintln!("✘ แปลง \"{}\" ล้มเหลว: {e}", meta.original_name);
                meta.status = "error".into();
                meta.error = Some(e);
            }
        }
        meta.clone()
    };
    app.save_meta(&meta).await;
    app.broadcast_library();
}

#[derive(Deserialize)]
struct RenameBody {
    name: Option<String>,
}

async fn api_rename(
    State(app): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    Json(body): Json<RenameBody>,
) -> Response {
    if !app.key_ok(&headers, q.key.as_deref()) {
        return api_error(StatusCode::UNAUTHORIZED, "ต้องใช้ access key");
    }
    let meta = {
        let mut studio = app.studio.lock().unwrap();
        let Some(meta) = studio.library.get_mut(&id) else { return StatusCode::NOT_FOUND.into_response() };
        if let Some(n) = body.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            meta.name = n.chars().take(200).collect();
        }
        meta.clone()
    };
    app.save_meta(&meta).await;
    app.broadcast_library();
    Json(json!(meta)).into_response()
}

async fn api_delete(
    State(app): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
) -> Response {
    if !app.key_ok(&headers, q.key.as_deref()) {
        return api_error(StatusCode::UNAUTHORIZED, "ต้องใช้ access key");
    }
    let changed = {
        let mut studio = app.studio.lock().unwrap();
        if studio.library.remove(&id).is_none() {
            return StatusCode::NOT_FOUND.into_response();
        }
        studio.forget(&id)
    };
    // id มาจากคลังเท่านั้น จึงไม่มี path traversal
    let _ = tokio::fs::remove_dir_all(app.cfg.pres_dir.join(&id)).await;
    app.broadcast_library();
    if changed {
        app.persist();
        app.broadcast_state();
    }
    Json(json!({ "ok": true })).into_response()
}

// ---------------------------------------------------------------------------
// WebSocket
// ---------------------------------------------------------------------------
async fn ws_upgrade(
    ws: WebSocketUpgrade,
    State(app): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("").trim().to_string())
        .unwrap_or_else(|| addr.ip().to_canonical().to_string());
    ws.on_upgrade(move |socket| client_loop(app, socket, ip))
}

async fn client_loop(app: Shared, socket: WebSocket, ip: String) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
    let key = app.next_client.fetch_add(1, Ordering::Relaxed);
    app.clients.lock().unwrap().insert(
        key,
        Client {
            id: rand_hex(4),
            role: Role::Unknown,
            output: None,
            ip,
            since: now_ms(),
            size: None,
            authed: app.cfg.access_key.is_none(),
            tx,
        },
    );

    // ตัวส่ง: ส่งข้อความในคิว + ping ทุก 15 วินาที
    let writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(15));
        loop {
            tokio::select! {
                m = rx.recv() => match m {
                    Some(m) => if sink.send(m).await.is_err() { break },
                    None => break,
                },
                _ = ping.tick() => if sink.send(Message::Ping(Bytes::new())).await.is_err() { break },
            }
        }
    });

    // ตัวรับ: ถ้าเงียบเกิน 45 วินาที (ไม่มีแม้แต่ pong) ถือว่าหลุด
    while let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_secs(45), stream.next()).await {
        match msg {
            Message::Text(t) => on_ws_message(&app, key, t.as_str()),
            Message::Close(_) => break,
            _ => {}
        }
    }

    app.clients.lock().unwrap().remove(&key);
    writer.abort();
    app.broadcast_clients();
}

fn send_to(app: &App, key: u64, msg: &Value) {
    if let Some(c) = app.clients.lock().unwrap().get(&key) {
        let _ = c.tx.send(Message::Text(msg.to_string().into()));
    }
}

fn on_ws_message(app: &Shared, key: u64, text: &str) {
    let Ok(msg) = serde_json::from_str::<Value>(text) else { return };
    match msg.get("type").and_then(Value::as_str) {
        Some("hello") => {
            let is_control = msg.get("role").and_then(Value::as_str) == Some("control");
            let output: String = msg
                .get("output")
                .and_then(Value::as_str)
                .unwrap_or("stream")
                .chars()
                .take(32)
                .collect();
            let (id, authed) = {
                let mut clients = app.clients.lock().unwrap();
                let Some(c) = clients.get_mut(&key) else { return };
                c.role = if is_control { Role::Control } else { Role::Output };
                c.output = (!is_control).then(|| output.clone());
                if let (Some(k), Some(given)) = (&app.cfg.access_key, msg.get("key").and_then(Value::as_str)) {
                    if k == given {
                        c.authed = true;
                    }
                }
                (c.id.clone(), c.authed)
            };
            if !is_control && model::valid_output_name(&output) {
                let added = {
                    let mut studio = app.studio.lock().unwrap();
                    if studio.state.outputs.contains_key(&output) {
                        false
                    } else {
                        studio.state.outputs.insert(output.clone(), OutputSettings::for_name(&output));
                        true
                    }
                };
                if added {
                    app.persist();
                    app.broadcast_state();
                }
            }
            send_to(app, key, &json!({ "type": "welcome", "id": id, "authed": authed }));
            send_to(app, key, &app.library_msg());
            send_to(app, key, &app.state_msg());
            app.broadcast_clients();
        }
        Some("report") => {
            if let Some(c) = app.clients.lock().unwrap().get_mut(&key) {
                c.size = msg.get("size").and_then(Value::as_str).map(|s| s.chars().take(32).collect());
            }
            app.broadcast_clients();
        }
        Some("cmd") => {
            let (is_control, authed) = {
                let clients = app.clients.lock().unwrap();
                let Some(c) = clients.get(&key) else { return };
                (c.role == Role::Control, c.authed)
            };
            if !is_control {
                return;
            }
            if !authed {
                send_to(app, key, &json!({ "type": "error", "error": "ต้องใช้ access key" }));
                return;
            }
            let outcome = app.studio.lock().unwrap().handle_command(&msg);
            match outcome {
                CmdOutcome::Nothing => {}
                CmdOutcome::StateChanged => {
                    app.persist();
                    app.broadcast_state();
                }
                CmdOutcome::Identify(name) => {
                    app.send_where(&json!({ "type": "identify", "name": name }), |c| c.role == Role::Output);
                }
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
fn lan_addresses() -> Vec<String> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(v4) => Some(v4.to_string()),
            _ => None,
        })
        .collect()
}

#[tokio::main]
async fn main() {
    let cfg = Config::from_env();
    std::fs::create_dir_all(&cfg.pres_dir).expect("สร้างโฟลเดอร์ข้อมูลไม่สำเร็จ");
    std::fs::create_dir_all(&cfg.upload_dir).ok();

    let mut studio = Studio { library: load_library(&cfg), ..Default::default() };
    load_state(&cfg, &mut studio);

    let app: Shared = Arc::new(App {
        conv: convert::Converter::detect(),
        studio: Mutex::new(studio),
        clients: Mutex::new(HashMap::new()),
        next_client: AtomicU64::new(1),
        save: Notify::new(),
        cfg,
    });

    // บันทึกสถานะแบบหน่วงเวลา (รวมหลายการเปลี่ยนแปลงเป็นการเขียนครั้งเดียว)
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                app.save.notified().await;
                tokio::time::sleep(Duration::from_millis(300)).await;
                let app2 = app.clone();
                let _ = tokio::task::spawn_blocking(move || app2.write_state_now()).await;
            }
        });
    }

    let upload_limit = app.cfg.max_upload_bytes;
    let router = Router::new()
        .route("/", get(|| async { html(CONTROL_HTML) }))
        .route("/output/{name}", get(|| async { html(OUTPUT_HTML) }))
        .route("/static/{file}", get(static_asset))
        .route("/media/{id}/{file}", get(media))
        .route("/api/info", get(api_info))
        .route("/api/state", get(api_state))
        .route(
            "/api/presentations",
            get(api_list).post(api_upload).layer(DefaultBodyLimit::max(upload_limit)),
        )
        .route("/api/presentations/{id}", patch(api_rename).delete(api_delete))
        .route("/ws", get(ws_upgrade))
        .with_state(app.clone());

    let addr = format!("{}:{}", app.cfg.host, app.cfg.port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("เปิดพอร์ต {addr} ไม่สำเร็จ: {e}");
            std::process::exit(1);
        }
    };

    let addrs: Vec<String> = std::iter::once("localhost".to_string()).chain(lan_addresses()).collect();
    let main_addr = addrs.last().cloned().unwrap_or_default();
    let port = app.cfg.port;
    println!("\n🎬 Presentation Studio พร้อมใช้งาน\n");
    for a in &addrs {
        println!("  หน้าควบคุม     http://{a}:{port}/");
    }
    println!("  จอ LED         http://{main_addr}:{port}/output/led");
    println!("  Live Stream    http://{main_addr}:{port}/output/stream\n");
    let mark = |ok: bool| if ok { "พร้อม" } else { "ไม่พบ ✘" };
    println!("  LibreOffice (PPT/PPTX): {}", mark(app.conv.soffice.is_some()));
    println!("  pdftoppm (PDF):         {}", mark(app.conv.pdftoppm.is_some()));
    if app.cfg.access_key.is_some() {
        println!("  🔒 เปิดใช้ ACCESS_KEY สำหรับหน้าควบคุม");
    }
    println!();

    let shutdown = async {
        let ctrl_c = tokio::signal::ctrl_c();
        #[cfg(unix)]
        {
            let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal");
            tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
        }
        #[cfg(not(unix))]
        {
            let _ = ctrl_c.await;
        }
    };

    let server = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>());
    // WebSocket ของจอปลายทางเปิดค้างไว้ตลอด จึงไม่รอให้ปิดเอง: ได้สัญญาณหยุดแล้วบันทึกสถานะและออกทันที
    tokio::select! {
        r = server => { if let Err(e) = r { eprintln!("server error: {e}"); } }
        _ = shutdown => { println!("กำลังปิด…"); }
    }
    app.write_state_now();
}
