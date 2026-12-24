//! Presentation Studio — เซิร์ฟเวอร์หลัก (Rust)
//!
//!  /               หน้าควบคุม (Operator)
//!  /output/led     หน้าแสดงผลสำหรับจอ LED
//!  /output/stream  หน้าแสดงผลสำหรับ Live streaming (OBS Browser Source / vMix Web Input)
//!  /ws             WebSocket ซิงก์สถานะแบบเรียลไทม์

mod auth;
mod convert;
mod discovery;
mod fsutil;
mod links;
mod model;
mod pptx;

use axum::{
    body::{Body, Bytes},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, DefaultBodyLimit, Form, Multipart, Path as UrlPath, Query, Request, State,
    },
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, patch, post},
    Json, Router,
};
use auth::Access;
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
    data_dir: PathBuf,
    slide_width: u32,
    max_upload_bytes: usize,
    password: Option<String>,
    output_token: Option<String>,
    public_url: Option<String>,
}

fn default_data_dir() -> PathBuf {
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("data")))
        .filter(|d| std::fs::create_dir_all(d).is_ok());
    // ไม่มีสิทธิ์เขียนข้างโปรแกรม (เช่น ติดตั้งใน Program Files) → ใช้โฟลเดอร์ปัจจุบัน
    beside_exe.unwrap_or_else(|| PathBuf::from("data"))
}

/// เปิดหน้าควบคุมในเบราว์เซอร์ (ปิดได้ด้วย NO_BROWSER=1)
fn open_browser(url: &str) {
    if std::env::var("NO_BROWSER").is_ok_and(|v| !v.is_empty() && v != "0") || Path::new("/.dockerenv").exists() {
        return;
    }
    let result = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        std::process::Command::new("xdg-open").arg(url).spawn()
    } else {
        return;
    };
    if result.is_err() {
        println!("  เปิดเบราว์เซอร์ไปที่ {url}");
    }
}

impl Config {
    fn from_env() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        // ค่าเริ่มต้น: โฟลเดอร์ data ข้างไฟล์โปรแกรม (ดับเบิลคลิกเปิดจากที่ไหนก็เจอข้อมูลเดิม)
        let data = env("DATA_DIR").map(PathBuf::from).unwrap_or_else(default_data_dir);
        Self {
            port: env("PORT").and_then(|v| v.parse().ok()).unwrap_or(3000),
            host: env("HOST").unwrap_or_else(|| "0.0.0.0".into()),
            pres_dir: data.join("presentations"),
            upload_dir: data.join("uploads"),
            state_file: data.join("state.json"),
            slide_width: env("SLIDE_WIDTH").and_then(|v| v.parse().ok()).unwrap_or(1920),
            max_upload_bytes: env("MAX_UPLOAD_MB").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1024) * 1024 * 1024,
            password: env("ADMIN_PASSWORD").or_else(|| env("ACCESS_KEY")),
            output_token: env("OUTPUT_TOKEN"),
            public_url: env("PUBLIC_URL").map(|u| u.trim_end_matches('/').to_string()),
            data_dir: data,
        }
    }
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Unknown,
    Control,
    Output,
    Presenter,
    Remote,
}

struct Client {
    id: String,
    role: Role,
    output: Option<String>,
    ip: String,
    since: u64,
    size: Option<String>,
    access: Access,
    tx: mpsc::UnboundedSender<Message>,
    /// เวลาที่กดเรียกทีมล่าสุด (กันกดรัว)
    last_call: u64,
}

struct App {
    cfg: Config,
    http: reqwest::Client,
    auth: auth::Auth,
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
                    "role": match c.role { Role::Control => "control", Role::Output => "output", Role::Presenter => "presenter", Role::Remote => "remote", Role::Unknown => "unknown" },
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
        if let Err(e) = fsutil::write_atomic(&self.cfg.state_file, &json) {
            eprintln!("บันทึกสถานะไม่สำเร็จ: {e}");
        }
    }

    fn access(&self, headers: &HeaderMap, q: &KeyQuery) -> Access {
        self.auth.access(headers, q.key.as_deref(), q.t.as_deref(), q.r.as_deref())
    }

    /// คืน Some(response ปฏิเสธ) ถ้าสิทธิ์ไม่พอ
    fn require(&self, headers: &HeaderMap, q: &KeyQuery, need: Access) -> Option<Response> {
        if self.access(headers, q) >= need {
            None
        } else {
            Some(api_error(StatusCode::UNAUTHORIZED, "กรุณาเข้าสู่ระบบ"))
        }
    }

    fn meta_path(&self, id: &str) -> PathBuf {
        self.cfg.pres_dir.join(id).join("meta.json")
    }

    fn save_meta_bg(self: &Arc<Self>, pid: &str) {
        let meta = self.studio.lock().unwrap().library.get(pid).cloned();
        if let Some(meta) = meta {
            let app = self.clone();
            tokio::spawn(async move { app.save_meta(&meta).await });
        }
    }

    async fn save_meta(&self, meta: &Meta) {
        if let Ok(json) = serde_json::to_vec_pretty(meta) {
            if let Err(e) = fsutil::write_atomic_async(self.meta_path(&meta.id), json).await {
                eprintln!("บันทึกข้อมูลงาน {} ไม่สำเร็จ: {e}", meta.id);
            }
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
            studio.state.settings = saved.settings;
            studio.state.rundown = saved.rundown;
            studio.state.message = saved.message;
            studio.state.graphics = saved.graphics;
            studio.state.graphics.l3_on = false; // เปิดใหม่: ไม่ค้างชื่อผู้พูดบนจอ
            let lib = &studio.library;
            let g = &mut studio.state.graphics;
            if g.logo_pid.as_ref().is_some_and(|p| !lib.contains_key(p)) { g.logo_pid = None; }
            if g.loop_pid.as_ref().is_some_and(|p| !lib.contains_key(p)) { g.loop_pid = None; }
            if g.bg.as_ref().is_some_and(|r| !lib.contains_key(&r.pid)) { g.bg = None; }
            let lib = &studio.library;
            for it in studio.state.rundown.items.iter_mut() {
                if it.pid.as_ref().is_some_and(|p| !lib.contains_key(p)) {
                    it.pid = None;
                }
            }
            // วิดีโอที่ค้างจากครั้งก่อนเริ่มใหม่แบบหยุดรอ (ไม่เล่นต่อเองหลังรีสตาร์ท)
            studio.state.media = saved.media.map(|mut m| {
                for st in m.videos.values_mut() {
                    st.playing = false;
                }
                m
            });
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
    let media_ok = match (&studio.state.media, &studio.state.program) {
        (Some(m), Some(p)) => m.pid == p.pid && m.slide == p.slide,
        _ => false,
    };
    if !media_ok {
        studio.state.media = None;
    }
    studio.sync_media(now_ms() as i64);
}

// ---------------------------------------------------------------------------
// Embedded frontend (ฝังในไฟล์โปรแกรม ไม่ต้องมีโฟลเดอร์ public ตอนใช้งาน)
// ---------------------------------------------------------------------------
const CONTROL_HTML: &str = include_str!("../public/control.html");
const OUTPUT_HTML: &str = include_str!("../public/output.html");
const LOGIN_HTML: &str = include_str!("../public/login.html");
const PRESENTER_HTML: &str = include_str!("../public/presenter.html");
const REMOTE_HTML: &str = include_str!("../public/remote.html");
const LITE_HTML: &str = include_str!("../public/lite.html");
const ASSETS: &[(&str, &str, &str)] = &[
    ("control.js", "text/javascript; charset=utf-8", include_str!("../public/control.js")),
    ("control.css", "text/css; charset=utf-8", include_str!("../public/control.css")),
    ("output.js", "text/javascript; charset=utf-8", include_str!("../public/output.js")),
    ("media.js", "text/javascript; charset=utf-8", include_str!("../public/media.js")),
    ("rundown.js", "text/javascript; charset=utf-8", include_str!("../public/rundown.js")),
    ("presenter.js", "text/javascript; charset=utf-8", include_str!("../public/presenter.js")),
    ("graphics.js", "text/javascript; charset=utf-8", include_str!("../public/graphics.js")),
    ("remote.js", "text/javascript; charset=utf-8", include_str!("../public/remote.js")),
    ("lite.js", "text/javascript; charset=utf-8", include_str!("../public/lite.js")),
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
    let num = match ext {
        "png" | "jpg" | "webp" => stem.strip_prefix("slide-").or_else(|| stem.strip_prefix("thumb-")),
        "mp4" | "m4v" | "webm" => stem.strip_prefix("video-"),
        _ => return false,
    };
    num.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

async fn media(
    State(app): State<Shared>,
    UrlPath((id, file)): UrlPath<(String, String)>,
    Query(q): Query<KeyQuery>,
    req: Request,
) -> Response {
    if let Some(deny) = app.require(req.headers(), &q, Access::Output) {
        return deny;
    }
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

/// ตรวจว่าเซิร์ฟเวอร์ยังตอบ และเขียนโฟลเดอร์ข้อมูลได้ (ไม่ต้องล็อกอิน ไม่มีข้อมูลลับ) — ใช้กับ Docker HEALTHCHECK / ระบบเฝ้าระวัง
async fn healthz(State(app): State<Shared>) -> Response {
    let probe = app.cfg.data_dir.join(".healthz");
    let writable = fsutil::write_atomic_async(probe, b"ok".to_vec()).await.is_ok();
    let code = if writable { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    let body = json!({ "ok": writable, "version": env!("CARGO_PKG_VERSION"), "dataWritable": writable });
    (code, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

/// `presentation-studio --healthcheck`: ถาม /healthz ของเซิร์ฟเวอร์ในเครื่องนี้ (ใช้ใน Docker โดยไม่ต้องมี curl)
fn run_healthcheck() -> ! {
    use std::io::{Read, Write};
    let port = std::env::var("PORT").ok().and_then(|p| p.parse::<u16>().ok()).unwrap_or(3000);
    let ok = (|| -> std::io::Result<bool> {
        let mut s = std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(3))?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")?;
        let mut buf = String::new();
        s.read_to_string(&mut buf)?;
        Ok(buf.starts_with("HTTP/1.1 200"))
    })()
    .unwrap_or(false);
    std::process::exit(if ok { 0 } else { 1 });
}

async fn api_info(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    Json(json!({
        "capabilities": { "soffice": app.conv.soffice.is_some(), "pdftoppm": app.conv.can_pdf(), "ffmpeg": app.conv.can_video(), "ytdlp": app.conv.ytdlp.is_some(), "helper": app.conv.helper.is_some() },
        "accepted": convert::accepted_ext(),
        "addresses": lan_addresses(),
        "port": app.cfg.port,
        "authEnabled": app.auth.enabled(),
        // โทเคนใส่ในลิงก์ output เฉพาะเมื่อเปิดระบบล็อกอิน
        "outputToken": if app.auth.enabled() { Some(app.auth.output_token.clone()) } else { None },
        "remoteToken": if app.auth.enabled() { Some(app.auth.remote_token.clone()) } else { None },
        "publicUrl": app.cfg.public_url,
    }))
    .into_response()
}

async fn api_list(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Output) {
        return deny;
    }
    Json(json!(app.studio.lock().unwrap().library_list())).into_response()
}

async fn api_state(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Output) {
        return deny;
    }
    Json(json!(&app.studio.lock().unwrap().state)).into_response()
}

#[derive(Deserialize)]
struct KeyQuery {
    key: Option<String>,
    t: Option<String>,
    /// โทเคนรีโมตมือถือ
    r: Option<String>,
}

// ---------------------------------------------------------------------------
// Pages & login
// ---------------------------------------------------------------------------
async fn control_page(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if app.access(&headers, &q) < Access::Admin {
        return Redirect::to("/login").into_response();
    }
    html(CONTROL_HTML)
}

/// โหมด Lite: หน้าควบคุมแบบย่อ (สิทธิ์เดียวกับหน้าควบคุม)
async fn lite_page(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if app.access(&headers, &q) < Access::Admin {
        return Redirect::to("/login").into_response();
    }
    html(LITE_HTML)
}

async fn output_page(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    screen_page(&app, &q, &headers, OUTPUT_HTML)
}

/// จอผู้พูด: สิทธิ์เหมือนจอ output (โทเคน ?t=)
async fn presenter_page(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    screen_page(&app, &q, &headers, PRESENTER_HTML)
}

fn screen_page(app: &Shared, q: &KeyQuery, headers: &HeaderMap, page: &'static str) -> Response {
    if app.access(headers, q) == Access::None {
        let body = "<!doctype html><meta charset=utf-8><body style=\"background:#000;color:#ccc;font:16px system-ui;padding:24px\">\
            ลิงก์นี้ต้องมีโทเคน <code>?t=…</code> — คัดลอกลิงก์ของจอจากหน้าควบคุม</body>";
        return (StatusCode::UNAUTHORIZED, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response();
    }
    let mut res = html(page);
    // จำโทเคนไว้ในคุกกี้ เพื่อให้ภาพสไลด์และ WebSocket ของจอนี้ผ่านสิทธิ์โดยไม่ต้องแก้ทุกลิงก์
    if let Some(t) = q.t.as_deref().filter(|t| app.auth.is_output_token(t)) {
        let c = auth::set_cookie(auth::OUTPUT_COOKIE, t, 365 * 86400, auth::is_https(headers));
        if let Ok(v) = HeaderValue::from_str(&c) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    res
}

/// รีโมตมือถือ: ต้องมีโทเคนรีโมต (?r=) หรือเข้าสู่ระบบผู้ควบคุม
async fn remote_page(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if app.access(&headers, &q) < Access::Remote {
        let body = "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><body style=\"background:#090b0f;color:#ccc;font:16px system-ui;padding:24px\">\
            ลิงก์รีโมตต้องมีโทเคน <code>?r=…</code> — สแกน QR หรือคัดลอกลิงก์จากการ์ดจอผู้พูดในหน้าควบคุม</body>";
        return (StatusCode::UNAUTHORIZED, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response();
    }
    let mut res = html(REMOTE_HTML);
    if let Some(t) = q.r.as_deref().filter(|t| app.auth.is_remote_token(t)) {
        let c = auth::set_cookie(auth::REMOTE_COOKIE, t, 30 * 86400, auth::is_https(&headers));
        if let Ok(v) = HeaderValue::from_str(&c) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    res
}

#[derive(Deserialize)]
struct QrQuery {
    text: String,
}

/// QR code (SVG) ของลิงก์ ให้มือถือสแกนเปิดรีโมต / จอ
async fn api_qr(State(app): State<Shared>, Query(q): Query<KeyQuery>, Query(qr): Query<QrQuery>, headers: HeaderMap) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    if qr.text.len() > 1000 {
        return api_error(StatusCode::BAD_REQUEST, "ข้อความยาวเกินไป");
    }
    match qrcode::QrCode::new(qr.text.as_bytes()) {
        Ok(code) => {
            let svg = code
                .render::<qrcode::render::svg::Color>()
                .min_dimensions(240, 240)
                .quiet_zone(true)
                .dark_color(qrcode::render::svg::Color("#000000"))
                .light_color(qrcode::render::svg::Color("#ffffff"))
                .build();
            ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "no-store")], svg).into_response()
        }
        Err(_) => api_error(StatusCode::BAD_REQUEST, "สร้าง QR ไม่ได้"),
    }
}

async fn login_page(State(app): State<Shared>) -> Response {
    if !app.auth.enabled() {
        return Redirect::to("/").into_response();
    }
    html(LOGIN_HTML)
}

#[derive(Deserialize)]
struct LoginForm {
    password: String,
}

async fn login_submit(
    State(app): State<Shared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    if !app.auth.enabled() {
        return Redirect::to("/").into_response();
    }
    let ip = auth::client_ip(&headers, &addr.ip().to_canonical().to_string());
    if app.auth.locked_out(&ip) {
        return Redirect::to("/login?e=locked").into_response();
    }
    if !app.auth.check_password(&form.password) {
        app.auth.record_fail(&ip);
        eprintln!("⚠ ล็อกอินไม่สำเร็จจาก {ip}");
        tokio::time::sleep(Duration::from_millis(600)).await;
        return Redirect::to("/login?e=1").into_response();
    }
    app.auth.clear_fails(&ip);
    let (value, max_age) = app.auth.new_session();
    let c = auth::set_cookie(auth::SESSION_COOKIE, &value, max_age, auth::is_https(&headers));
    let mut res = Redirect::to("/").into_response();
    if let Ok(v) = HeaderValue::from_str(&c) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

async fn logout(headers: HeaderMap) -> Response {
    let c = auth::set_cookie(auth::SESSION_COOKIE, "", 0, auth::is_https(&headers));
    let mut res = Redirect::to("/login").into_response();
    if let Ok(v) = HeaderValue::from_str(&c) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

/// Header ความปลอดภัย + กันคำสั่งข้ามเว็บ (CSRF) สำหรับ POST/PATCH/DELETE
async fn security(req: Request, next: Next) -> Response {
    let mutating = matches!(*req.method(), Method::POST | Method::PATCH | Method::DELETE | Method::PUT);
    if mutating && !auth::same_origin(req.headers()) {
        return api_error(StatusCode::FORBIDDEN, "คำขอมาจากเว็บอื่น");
    }
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    res
}

async fn api_upload(
    State(app): State<Shared>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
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
            videos: vec![],
            warnings: vec![], notes: vec![],
            playlist: None,
            link: None,
            rev: 0,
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
    // แปลงลงโฟลเดอร์ชั่วคราวก่อน แล้วค่อยสลับ เพื่อให้ไฟล์เดิมยังใช้ได้ระหว่างแปลง (สำคัญตอนอัปเดตจากลิงก์)
    let next = dir.join("next");
    let _ = tokio::fs::remove_dir_all(&next).await;
    let result = app.conv.convert(&source, &next, app.cfg.slide_width).await;
    if result.is_ok() {
        let slides = dir.join("slides");
        let old = dir.join("slides-old");
        let _ = tokio::fs::remove_dir_all(&old).await;
        if slides.exists() {
            let _ = tokio::fs::rename(&slides, &old).await;
        }
        if let Err(e) = tokio::fs::rename(next.join("slides"), &slides).await {
            eprintln!("สลับไฟล์ไม่สำเร็จ: {e}");
        }
        let _ = tokio::fs::remove_dir_all(&old).await;
    }
    let _ = tokio::fs::remove_dir_all(&next).await;
    let (meta, state_changed) = {
        let mut studio = app.studio.lock().unwrap();
        let Some(meta) = studio.library.get_mut(&id) else { return }; // ถูกลบระหว่างแปลง
        let had_content = meta.pages > 0;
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
                meta.videos = r.videos;
                meta.notes = r.notes;
                meta.rev += 1;
                if convert::VIDEO_EXT.contains(&meta.kind.as_str()) {
                    for v in &mut meta.videos {
                        v.name = meta.name.clone();
                    }
                }
                for w in &r.warnings {
                    eprintln!("  ⚠ {w}");
                }
                meta.warnings = r.warnings;
                println!("✔ แปลง \"{}\" สำเร็จ {} หน้า ({} ms)", meta.original_name, meta.pages, started.elapsed().as_millis());
            }
            Err(e) if had_content => {
                // อัปเดตไม่สำเร็จ: ใช้เวอร์ชันเดิมต่อ
                eprintln!("✘ อัปเดต \"{}\" ไม่สำเร็จ: {e}", meta.original_name);
                meta.status = "ready".into();
                meta.warnings.retain(|w| !w.starts_with("อัปเดตจากต้นทางไม่สำเร็จ"));
                meta.warnings.push(format!("อัปเดตจากต้นทางไม่สำเร็จ: {e}"));
            }
            Err(e) => {
                eprintln!("✘ แปลง \"{}\" ล้มเหลว: {e}", meta.original_name);
                meta.status = "error".into();
                meta.error = Some(e);
            }
        }
        let meta = meta.clone();
        (meta, studio.revalidate(now_ms() as i64))
    };
    app.save_meta(&meta).await;
    app.broadcast_library();
    if state_changed {
        app.persist();
        app.broadcast_state();
    }
}

// ---------------------------------------------------------------------------
// ลิงก์จากแหล่งอื่น
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
struct LinkBody {
    url: String,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    sync: Option<bool>,
}

async fn api_link_inspect(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap, Json(body): Json<LinkBody>) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    match links::classify(&body.url) {
        Ok(mut info) => {
            if info.needs_ytdlp && app.conv.ytdlp.is_none() {
                info.can_copy = false;
                info.recommended = "live".into();
                info.note = Some("ดึงมาเก็บต้องติดตั้ง yt-dlp บนเครื่องเซิร์ฟเวอร์ (ใช้ได้เฉพาะคลิปที่มีสิทธิ์ใช้)".into());
            }
            Json(json!(info)).into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, e),
    }
}

fn new_meta(id: &str, name: &str, kind: &str, status: &str, link: Option<links::LinkInfo>) -> Meta {
    Meta {
        id: id.into(),
        name: name.chars().take(200).collect(),
        original_name: name.chars().take(200).collect(),
        kind: kind.into(),
        size: 0,
        status: status.into(),
        pages: 0,
        created_at: now_ms(),
        error: None,
        width: 0,
        height: 0,
        slide_ext: None,
        thumb_ext: None,
        convert_ms: None,
        videos: vec![],
        warnings: vec![], notes: vec![],
        playlist: None,
        link,
        rev: 0,
    }
}

/// ชื่อไฟล์จากท้ายลิงก์ (ไม่มีนามสกุล) ถ้าเป็นไฟล์ที่รู้จัก
fn file_stem_of_url(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let last = u.path_segments()?.filter(|s| !s.is_empty()).next_back()?.to_string();
    let decoded = url::form_urlencoded::parse(format!("x={}", last.replace('+', "%2B")).as_bytes()).next()?.1.to_string();
    links::ext_of_path(&decoded.to_ascii_lowercase())?;
    Path::new(&decoded).file_stem().map(|s| s.to_string_lossy().to_string()).filter(|s| !s.is_empty())
}

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "ลิงก์".into())
}

async fn api_link_add(State(app): State<Shared>, Query(q): Query<KeyQuery>, headers: HeaderMap, Json(body): Json<LinkBody>) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    let info = match links::classify(&body.url) {
        Ok(i) => i,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e),
    };
    let url = body.url.trim().to_string();
    let mode = body.mode.clone().unwrap_or_else(|| info.recommended.clone());
    let given_name = body.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(String::from);
    let id = rand_hex(6);
    if tokio::fs::create_dir_all(app.cfg.pres_dir.join(&id)).await.is_err() {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "สร้างโฟลเดอร์ไม่สำเร็จ");
    }

    let meta = if mode == "live" {
        if !info.can_live {
            return api_error(StatusCode::BAD_REQUEST, format!("{} แสดงสดไม่ได้ — ใช้โหมดดึงมาเก็บ", info.source));
        }
        let link = links::LinkInfo {
            url: url.clone(), mode: "live".into(), source: info.source.clone(), live_kind: Some(info.live_kind.clone()),
            embed_url: info.embed_url.clone(), sync: false, last_checked: 0, hash: None, update_pending: false,
        };
        let mut m = new_meta(&id, &given_name.unwrap_or_else(|| format!("{} · {}", info.source, host_of(&url))), &info.live_kind, "ready", Some(link));
        m.pages = 1;
        m
    } else {
        if !info.can_copy {
            return api_error(StatusCode::BAD_REQUEST, info.note.clone().unwrap_or_else(|| format!("{} ดึงมาเก็บไม่ได้ — ใช้โหมดแสดงสด", info.source)));
        }
        if info.needs_ytdlp && app.conv.ytdlp.is_none() {
            return api_error(StatusCode::BAD_REQUEST, "ต้องติดตั้ง yt-dlp บนเครื่องเซิร์ฟเวอร์ก่อน");
        }
        let link = links::LinkInfo {
            url: url.clone(), mode: "copy".into(), source: info.source.clone(), live_kind: None, embed_url: None,
            sync: body.sync.unwrap_or(true) && !info.is_playlist && !info.needs_ytdlp,
            last_checked: now_ms(), hash: None, update_pending: false,
        };
        let name = given_name.clone().or_else(|| file_stem_of_url(&url)).unwrap_or_else(|| format!("{} · {}", info.source, host_of(&url)));
        let mut m = new_meta(&id, &name, if info.is_playlist { "playlist" } else { "link" }, "processing", Some(link));
        if info.is_playlist {
            m.playlist = Some(model::PlaylistDef::default());
        }
        let app2 = app.clone();
        let (id2, name_given) = (id.clone(), given_name.is_some());
        tokio::spawn(async move {
            if info.is_playlist {
                fetch_playlist(app2, id2, url, info).await;
            } else {
                fetch_link(app2, id2, info.download_url.clone().unwrap_or(url), info.needs_ytdlp, !name_given).await;
            }
        });
        m
    };
    app.studio.lock().unwrap().library.insert(id.clone(), meta.clone());
    app.save_meta(&meta).await;
    app.broadcast_library();
    Json(json!(meta)).into_response()
}

fn set_error(app: &Shared, id: &str, e: String) {
    eprintln!("✘ ลิงก์ {id}: {e}");
    let mut studio = app.studio.lock().unwrap();
    if let Some(m) = studio.library.get_mut(id) {
        m.status = "error".into();
        m.error = Some(e);
    }
}

/// ดาวน์โหลดลิงก์ (หรือใช้ yt-dlp) แล้วแปลงเป็นสไลด์/วิดีโอ
async fn fetch_link(app: Shared, id: String, download_url: String, use_ytdlp: bool, rename: bool) {
    let dir = app.cfg.pres_dir.join(&id);
    let result: Result<(String, Option<String>, String, u64), String> = async {
        if use_ytdlp {
            let ytdlp = app.conv.ytdlp.clone().ok_or("ไม่พบ yt-dlp")?;
            let tmp = dir.join("yt");
            let files = convert::ytdlp_download(&ytdlp, &download_url, &tmp, 1).await?;
            let (file, title) = files.into_iter().next().ok_or("ไม่พบไฟล์")?;
            let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_ascii_lowercase();
            let size = tokio::fs::metadata(&file).await.map(|m| m.len()).unwrap_or(0);
            tokio::fs::rename(&file, dir.join(format!("source.{ext}"))).await.map_err(|e| e.to_string())?;
            let _ = tokio::fs::remove_dir_all(&tmp).await;
            Ok((ext, Some(title), String::new(), size))
        } else {
            let d = links::download(&app.http, &download_url, &dir, app.cfg.max_upload_bytes as u64).await?;
            if !convert::is_accepted(&d.ext) {
                return Err(format!("ไฟล์ .{} ไม่รองรับ", d.ext));
            }
            Ok((d.ext, d.name, d.hash, d.size))
        }
    }
    .await;
    match result {
        Ok((ext, fname, hash, size)) => {
            {
                let mut studio = app.studio.lock().unwrap();
                let Some(m) = studio.library.get_mut(&id) else { return };
                m.kind = ext.clone();
                m.size = size;
                if let Some(f) = fname.filter(|f| !f.is_empty()) {
                    m.original_name = f.clone();
                    if rename {
                        m.name = Path::new(&f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(f);
                    }
                }
                if let Some(l) = m.link.as_mut() {
                    l.hash = Some(hash).filter(|h| !h.is_empty());
                    l.last_checked = now_ms();
                }
            }
            process_presentation(app.clone(), id.clone(), dir.join(format!("source.{ext}"))).await;
        }
        Err(e) => set_error(&app, &id, e),
    }
    app.save_meta_bg(&id);
    app.broadcast_library();
}

/// ลิงก์ที่มีหลายคลิป (YouTube playlist, Vimeo showcase, .m3u) → คลิปละรายการ + Playlist
async fn fetch_playlist(app: Shared, pl_id: String, url: String, info: links::Inspect) {
    let pl_dir = app.cfg.pres_dir.join(&pl_id);
    // งานแต่ละคลิป: (ลิงก์ดาวน์โหลด หรือ ไฟล์ที่ดาวน์โหลดแล้ว, ชื่อ)
    let jobs: Result<Vec<(Result<String, PathBuf>, String)>, String> = async {
        if info.needs_ytdlp {
            let ytdlp = app.conv.ytdlp.clone().ok_or("ไม่พบ yt-dlp")?;
            let files = convert::ytdlp_download(&ytdlp, &url, &pl_dir.join("yt"), 100).await?;
            Ok(files.into_iter().map(|(f, t)| (Err(f), t)).collect())
        } else {
            let d = links::download(&app.http, info.download_url.as_deref().unwrap_or(&url), &pl_dir, 1024 * 1024).await?;
            let text = tokio::fs::read_to_string(pl_dir.join(format!("source.{}", d.ext))).await.map_err(|e| e.to_string())?;
            let urls = links::parse_m3u(&text, &url);
            if urls.is_empty() {
                return Err("ไม่พบลิงก์คลิปในไฟล์ .m3u".into());
            }
            Ok(urls.into_iter().map(|u| {
                let name = file_stem_of_url(&u).unwrap_or_default();
                (Ok(u), name)
            }).collect())
        }
    }
    .await;
    let jobs = match jobs {
        Ok(j) => j,
        Err(e) => {
            set_error(&app, &pl_id, e);
            app.save_meta_bg(&pl_id);
            app.broadcast_library();
            return;
        }
    };
    let total = jobs.len();
    for (n, (job, title)) in jobs.into_iter().enumerate() {
        let id = rand_hex(6);
        let dir = app.cfg.pres_dir.join(&id);
        if tokio::fs::create_dir_all(&dir).await.is_err() {
            continue;
        }
        let name = if title.is_empty() { format!("คลิป {}", n + 1) } else { title.clone() };
        let (src_url, local) = match &job {
            Ok(u) => (u.clone(), None),
            Err(p) => (url.clone(), Some(p.clone())),
        };
        let link = links::LinkInfo {
            url: src_url.clone(), mode: "copy".into(), source: info.source.clone(), live_kind: None, embed_url: None,
            sync: false, last_checked: now_ms(), hash: None, update_pending: false,
        };
        {
            let mut studio = app.studio.lock().unwrap();
            studio.library.insert(id.clone(), new_meta(&id, &name, "link", "processing", Some(link)));
            if let Some(pl) = studio.library.get_mut(&pl_id) {
                pl.warnings = vec![format!("กำลังดึงคลิป {}/{}", n + 1, total)];
            }
        }
        app.broadcast_library();
        match local {
            Some(file) => {
                let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("mp4").to_ascii_lowercase();
                let size = tokio::fs::metadata(&file).await.map(|m| m.len()).unwrap_or(0);
                if tokio::fs::rename(&file, dir.join(format!("source.{ext}"))).await.is_ok() {
                    if let Some(m) = app.studio.lock().unwrap().library.get_mut(&id) {
                        m.kind = ext.clone();
                        m.size = size;
                    }
                    process_presentation(app.clone(), id.clone(), dir.join(format!("source.{ext}"))).await;
                }
            }
            None => fetch_link(app.clone(), id.clone(), src_url, false, title.is_empty()).await,
        }
        // ต่อท้าย Playlist เมื่อพร้อม
        {
            let mut studio = app.studio.lock().unwrap();
            let ready = studio.library.get(&id).is_some_and(|m| m.is_ready());
            if let (true, Some(pl)) = (ready, studio.library.get_mut(&pl_id)) {
                if let Some(def) = pl.playlist.as_mut() {
                    def.items.push(model::PlaylistItem { pid: id.clone() });
                    pl.pages = def.items.len() as u32;
                }
            }
        }
        app.save_meta_bg(&id);
    }
    let _ = tokio::fs::remove_dir_all(pl_dir.join("yt")).await;
    {
        let mut studio = app.studio.lock().unwrap();
        if let Some(pl) = studio.library.get_mut(&pl_id) {
            pl.warnings.clear();
            if pl.pages == 0 {
                pl.status = "error".into();
                pl.error = Some("ดึงคลิปไม่สำเร็จสักคลิป".into());
            } else {
                pl.status = "ready".into();
                if (pl.pages as usize) < total {
                    pl.warnings.push(format!("ดึงได้ {}/{} คลิป", pl.pages, total));
                }
            }
        }
    }
    app.save_meta_bg(&pl_id);
    app.broadcast_library();
}

/// ตรวจลิงก์ว่าต้นทางเปลี่ยนไหม: ไม่ออกอากาศอยู่ = อัปเดตเลย, ออกอากาศอยู่ = รอผู้ควบคุม (หรือ force = อัปเดตเลย)
async fn check_link(app: Shared, id: String, force: bool) {
    let (url, old_hash, pending) = {
        let studio = app.studio.lock().unwrap();
        let Some(m) = studio.library.get(&id) else { return };
        let Some(l) = m.link.as_ref().filter(|l| l.mode == "copy") else { return };
        if m.status == "processing" {
            return;
        }
        let dl = links::classify(&l.url).ok().and_then(|i| i.download_url).unwrap_or_else(|| l.url.clone());
        (dl, l.hash.clone(), l.update_pending)
    };
    let dir = app.cfg.pres_dir.join(&id);
    let check = dir.join("check");
    // มีเวอร์ชันใหม่รออยู่แล้วและผู้ควบคุมกดอัปเดต → ใช้ไฟล์นั้น
    let downloaded = if pending && force && check.exists() {
        None
    } else {
        let _ = tokio::fs::remove_dir_all(&check).await;
        match links::download(&app.http, &url, &check, app.cfg.max_upload_bytes as u64).await {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("ตรวจลิงก์ {id} ไม่สำเร็จ: {e}");
                if let Some(m) = app.studio.lock().unwrap().library.get_mut(&id) {
                    if let Some(l) = m.link.as_mut() { l.last_checked = now_ms(); }
                }
                if force {
                    if let Some(m) = app.studio.lock().unwrap().library.get_mut(&id) {
                        m.warnings.retain(|w| !w.starts_with("อัปเดตจากต้นทางไม่สำเร็จ"));
                        m.warnings.push(format!("อัปเดตจากต้นทางไม่สำเร็จ: {e}"));
                    }
                    app.save_meta_bg(&id);
                    app.broadcast_library();
                }
                return;
            }
        }
    };
    if let Some(d) = &downloaded {
        if !force && old_hash.as_deref() == Some(d.hash.as_str()) {
            let _ = tokio::fs::remove_dir_all(&check).await;
            if let Some(m) = app.studio.lock().unwrap().library.get_mut(&id) {
                if let Some(l) = m.link.as_mut() { l.last_checked = now_ms(); }
            }
            app.save_meta_bg(&id);
            return;
        }
    }
    let on_air = app.studio.lock().unwrap().in_use(&id);
    if on_air && !force {
        if let Some(m) = app.studio.lock().unwrap().library.get_mut(&id) {
            if let Some(l) = m.link.as_mut() {
                l.update_pending = true;
                l.last_checked = now_ms();
            }
        }
        println!("↻ \"{id}\" มีเวอร์ชันใหม่ รอผู้ควบคุมกดอัปเดต (กำลังออกอากาศ)");
        app.save_meta_bg(&id);
        app.broadcast_library();
        return;
    }
    // ใช้ไฟล์ใหม่
    let mut rd = match tokio::fs::read_dir(&check).await { Ok(r) => r, Err(_) => return };
    let mut new_source = None;
    while let Ok(Some(e)) = rd.next_entry().await {
        if e.file_name().to_string_lossy().starts_with("source.") {
            new_source = Some(e.path());
        }
    }
    let Some(new_source) = new_source else { return };
    let ext = new_source.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
    if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            if e.file_name().to_string_lossy().starts_with("source.") {
                let _ = tokio::fs::remove_file(e.path()).await;
            }
        }
    }
    let source = dir.join(format!("source.{ext}"));
    if tokio::fs::rename(&new_source, &source).await.is_err() {
        return;
    }
    let _ = tokio::fs::remove_dir_all(&check).await;
    let new_hash = match downloaded {
        Some(d) => Some(d.hash),
        None => None,
    };
    {
        let mut studio = app.studio.lock().unwrap();
        if let Some(m) = studio.library.get_mut(&id) {
            m.kind = ext;
            m.status = "processing".into();
            if let Some(l) = m.link.as_mut() {
                l.update_pending = false;
                l.last_checked = now_ms();
                if new_hash.is_some() { l.hash = new_hash; }
            }
        }
    }
    app.broadcast_library();
    println!("↻ อัปเดต \"{id}\" จากต้นทาง");
    process_presentation(app.clone(), id, source).await;
}

async fn api_refresh(State(app): State<Shared>, UrlPath(id): UrlPath<String>, Query(q): Query<KeyQuery>, headers: HeaderMap) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    let ok = app.studio.lock().unwrap().library.get(&id).is_some_and(|m| m.link.as_ref().is_some_and(|l| l.mode == "copy"));
    if !ok {
        return api_error(StatusCode::BAD_REQUEST, "รายการนี้ไม่ได้มาจากลิงก์แบบดึงมาเก็บ");
    }
    tokio::spawn(check_link(app.clone(), id, true));
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
struct LinkSettings {
    sync: Option<bool>,
}

async fn api_link_settings(State(app): State<Shared>, UrlPath(id): UrlPath<String>, Query(q): Query<KeyQuery>, headers: HeaderMap, Json(body): Json<LinkSettings>) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    {
        let mut studio = app.studio.lock().unwrap();
        let Some(l) = studio.library.get_mut(&id).and_then(|m| m.link.as_mut()) else { return StatusCode::NOT_FOUND.into_response() };
        if let Some(sync) = body.sync { l.sync = sync && l.mode == "copy"; }
    }
    app.save_meta_bg(&id);
    app.broadcast_library();
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
struct NewPlaylist {
    name: Option<String>,
    #[serde(default)]
    items: Vec<String>,
}

async fn api_create_playlist(
    State(app): State<Shared>,
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
    Json(body): Json<NewPlaylist>,
) -> Response {
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    let id = rand_hex(6);
    if tokio::fs::create_dir_all(app.cfg.pres_dir.join(&id)).await.is_err() {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "สร้างโฟลเดอร์ไม่สำเร็จ");
    }
    let name: String = body.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Playlist ใหม่").chars().take(200).collect();
    let meta = {
        let mut studio = app.studio.lock().unwrap();
        let items: Vec<model::PlaylistItem> = body
            .items
            .iter()
            .filter(|p| studio.library.get(*p).is_some_and(|m| m.playlist.is_none() && m.is_ready() && m.pages >= 1))
            .take(500)
            .map(|p| model::PlaylistItem { pid: p.clone() })
            .collect();
        let meta = Meta {
            id: id.clone(),
            name: name.clone(),
            original_name: name,
            kind: "playlist".into(),
            size: 0,
            status: "ready".into(),
            pages: items.len() as u32,
            created_at: now_ms(),
            error: None,
            width: 0,
            height: 0,
            slide_ext: None,
            thumb_ext: None,
            convert_ms: None,
            videos: vec![],
            warnings: vec![], notes: vec![],
            playlist: Some(model::PlaylistDef { items, ..Default::default() }),
            link: None,
            rev: 0,
        };
        studio.library.insert(id.clone(), meta.clone());
        meta
    };
    app.save_meta(&meta).await;
    app.broadcast_library();
    Json(json!(meta)).into_response()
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
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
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
    if let Some(deny) = app.require(&headers, &q, Access::Admin) {
        return deny;
    }
    let changed = {
        let mut studio = app.studio.lock().unwrap();
        if studio.library.remove(&id).is_none() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let changed_playlists = studio.remove_from_playlists(&id);
        let changed = studio.forget(&id) || !changed_playlists.is_empty();
        if changed {
            studio.sync_media(now_ms() as i64);
        }
        (changed, changed_playlists)
    };
    let (changed, changed_playlists) = changed;
    for pid in &changed_playlists {
        app.save_meta_bg(pid);
    }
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
    Query(q): Query<KeyQuery>,
    headers: HeaderMap,
) -> Response {
    // กันเว็บอื่นเปิด WebSocket โดยอาศัยคุกกี้ของผู้ใช้
    if !auth::same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let access = app.access(&headers, &q);
    if access == Access::None {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let ip = auth::client_ip(&headers, &addr.ip().to_canonical().to_string());
    ws.on_upgrade(move |socket| client_loop(app, socket, ip, access))
}

async fn client_loop(app: Shared, socket: WebSocket, ip: String, access: Access) {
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
            access,
            tx,
            last_call: 0,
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
            let role_name = msg.get("role").and_then(Value::as_str);
            let is_control = role_name == Some("control");
            let is_presenter = role_name == Some("presenter") || role_name == Some("remote");
            let is_remote = role_name == Some("remote");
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
                c.role = if is_control { Role::Control } else if is_remote { Role::Remote } else if is_presenter { Role::Presenter } else { Role::Output };
                c.output = (!is_control && !is_presenter).then(|| output.clone());
                if let Some(given) = msg.get("key").and_then(Value::as_str) {
                    if app.auth.check_password(given) {
                        c.access = Access::Admin;
                    }
                }
                (c.id.clone(), c.access == Access::Admin)
            };
            if !is_control && !is_presenter && model::valid_output_name(&output) {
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
        // ซิงก์นาฬิกา: จอปลายทางวัดเวลาไป-กลับเพื่อหาเวลาเซิร์ฟเวอร์ที่แม่นยำ
        Some("time") => {
            let t0 = msg.get("t0").cloned().unwrap_or(Value::Null);
            send_to(app, key, &json!({ "type": "time", "t0": t0, "server": now_ms() }));
        }
        Some("report") => {
            if let Some(c) = app.clients.lock().unwrap().get_mut(&key) {
                c.size = msg.get("size").and_then(Value::as_str).map(|s| s.chars().take(32).collect());
            }
            app.broadcast_clients();
        }
        Some("cmd") => {
            let (role, access) = {
                let clients = app.clients.lock().unwrap();
                let Some(c) = clients.get(&key) else { return };
                (c.role, c.access)
            };
            let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
            // รีโมตมือถือสั่งได้เฉพาะคำสั่งชุดเล็ก
            if role == Role::Remote {
                if access < Access::Remote || !REMOTE_ACTIONS.contains(&action) {
                    send_to(app, key, &json!({ "type": "error", "error": "รีโมตใช้คำสั่งนี้ไม่ได้" }));
                    return;
                }
                if action == "callTeam" {
                    call_team(app, key, &msg);
                    return;
                }
                if action == "media" && msg.get("op").and_then(Value::as_str) != Some("toggle") {
                    return;
                }
            } else if role != Role::Control {
                return;
            }
            if access != Access::Admin && role == Role::Control {
                send_to(app, key, &json!({ "type": "error", "error": "กรุณาเข้าสู่ระบบ" }));
                return;
            }
            let outcome = app.studio.lock().unwrap().handle_command(&msg, now_ms() as i64);
            match outcome {
                CmdOutcome::Nothing => {}
                CmdOutcome::LibraryChanged(pid) => {
                    app.save_meta_bg(&pid);
                    app.broadcast_library();
                }
                CmdOutcome::LibraryAndState(pid) => {
                    app.save_meta_bg(&pid);
                    app.broadcast_library();
                    app.persist();
                    app.broadcast_state();
                }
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

/// คำสั่งที่รีโมตมือถือใช้ได้
const REMOTE_ACTIONS: [&str; 7] = ["next", "prev", "first", "last", "blackoutAll", "media", "callTeam"];

/// ผู้พูดกด "เรียกทีม" บนรีโมต → แจ้งทุกหน้าควบคุม
fn call_team(app: &Shared, key: u64, msg: &Value) {
    let now = now_ms();
    {
        let mut clients = app.clients.lock().unwrap();
        let Some(c) = clients.get_mut(&key) else { return };
        if now.saturating_sub(c.last_call) < 3000 {
            return;
        }
        c.last_call = now;
    }
    let text: String = msg.get("text").and_then(Value::as_str).unwrap_or("").trim().chars().take(120).collect();
    let text = if text.is_empty() { "ผู้พูดเรียกทีม".to_string() } else { text };
    app.send_where(&json!({ "type": "call", "text": text, "at": now }), |c| c.role == Role::Control);
    send_to(app, key, &json!({ "type": "callSent", "at": now }));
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
    // คอนโซล Windows: ใช้ UTF-8 เพื่อให้ข้อความภาษาไทยแสดงถูกต้อง
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd").args(["/C", "chcp", "65001"]).stdout(std::process::Stdio::null()).status();
    }
    if std::env::args().any(|a| a == "--healthcheck") {
        run_healthcheck();
    }
    let cfg = Config::from_env();
    std::fs::create_dir_all(&cfg.pres_dir).expect("สร้างโฟลเดอร์ข้อมูลไม่สำเร็จ");
    std::fs::create_dir_all(&cfg.upload_dir).ok();

    let mut studio = Studio { library: load_library(&cfg), ..Default::default() };
    load_state(&cfg, &mut studio);

    if cfg.public_url.is_some() && cfg.password.is_none() {
        eprintln!("✘ ตั้ง PUBLIC_URL แล้วต้องตั้ง ADMIN_PASSWORD ด้วย (ไม่อย่างนั้นใครก็ควบคุมจอได้จากอินเทอร์เน็ต)");
        std::process::exit(1);
    }
    let auth = auth::Auth::load(&cfg.data_dir, cfg.password.clone(), cfg.output_token.clone());

    let app: Shared = Arc::new(App {
        auth,
        http: links::client(),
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

    // ตัวจับเวลา Playlist: คลิปจบแล้วไปคลิปถัดไป / หยุดรอ / ตัดดำ
    {
        let app = app.clone();
        tokio::spawn(async move {
            let mut iv = tokio::time::interval(Duration::from_millis(100));
            loop {
                iv.tick().await;
                let changed = app.studio.lock().unwrap().tick(now_ms() as i64);
                if changed {
                    app.persist();
                    app.broadcast_state();
                }
            }
        });
    }

    // ซิงก์ลิงก์จากต้นทาง: ตรวจทุก LINK_SYNC_MINUTES นาที (ค่าเริ่มต้น 5)
    {
        let app = app.clone();
        let every_ms = std::env::var("LINK_SYNC_MINUTES").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0).max(0.1) * 60_000.0;
        tokio::spawn(async move {
            let mut iv = tokio::time::interval(Duration::from_secs(5));
            loop {
                iv.tick().await;
                let due: Vec<String> = {
                    let studio = app.studio.lock().unwrap();
                    studio
                        .library
                        .values()
                        .filter(|m| m.is_ready())
                        .filter(|m| m.link.as_ref().is_some_and(|l| l.mode == "copy" && l.sync && (now_ms().saturating_sub(l.last_checked) as f64) >= every_ms))
                        .map(|m| m.id.clone())
                        .collect()
                };
                for id in due {
                    check_link(app.clone(), id, false).await;
                }
            }
        });
    }

    let upload_limit = app.cfg.max_upload_bytes;
    let router = Router::new()
        .route("/", get(control_page))
        .route("/login", get(login_page).post(login_submit))
        .route("/logout", post(logout))
        .route("/output/{name}", get(output_page))
        .route("/presenter", get(presenter_page))
        .route("/healthz", get(healthz))
        .route("/remote", get(remote_page))
        .route("/lite", get(lite_page))
        .route("/api/qr", get(api_qr))
        .route("/static/{file}", get(static_asset))
        .route("/media/{id}/{file}", get(media))
        .route("/api/info", get(api_info))
        .route("/api/state", get(api_state))
        .route(
            "/api/presentations",
            get(api_list).post(api_upload).layer(DefaultBodyLimit::max(upload_limit)),
        )
        .route("/api/presentations/{id}", patch(api_rename).delete(api_delete))
        .route("/api/playlists", post(api_create_playlist))
        .route("/api/links/inspect", post(api_link_inspect))
        .route("/api/links", post(api_link_add))
        .route("/api/presentations/{id}/refresh", post(api_refresh))
        .route("/api/presentations/{id}/link", patch(api_link_settings))
        .route("/ws", get(ws_upgrade))
        .layer(middleware::from_fn(security))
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
    println!("  pdftoppm (PDF):         {}", mark(app.conv.can_pdf()));
    println!("  ffmpeg (วิดีโอ):         {}", mark(app.conv.can_video()));
    if app.conv.helper.is_some() {
        println!("  ตัวช่วยแปลงไฟล์ของระบบ:  พร้อม (PDF / วิดีโอ mp4 · PowerPoint ต้องส่งออกเป็น PDF ก่อน)");
    }
    println!("  yt-dlp (YouTube):        {}", if app.conv.ytdlp.is_some() { "พร้อม" } else { "ไม่มี (แสดงสดได้)" });
    if app.auth.enabled() {
        println!("  🔒 เปิดระบบล็อกอิน · ลิงก์จอ output ต้องมี ?t={}", app.auth.output_token);
    } else {
        println!("  ⚠ ยังไม่ได้ตั้ง ADMIN_PASSWORD — ใครในวง LAN ก็ควบคุมได้ (ห้ามเปิดออกอินเทอร์เน็ตแบบนี้)");
    }
    if let Some(u) = &app.cfg.public_url {
        println!("  🌐 ลิงก์สาธารณะ: {u}/");
    }
    println!("  ข้อมูลเก็บที่: {}", app.cfg.data_dir.display());
    println!("  กด Ctrl+C เพื่อปิดโปรแกรม");
    println!();
    open_browser(&format!("http://localhost:{port}/"));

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

    // ให้แอปในวง LAN หาเซิร์ฟเวอร์นี้เจอเอง (UDP)
    if std::env::var("DISCOVERY").map(|v| v != "0").unwrap_or(true) {
        let udp = std::env::var("DISCOVERY_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(discovery::DEFAULT_PORT);
        tokio::spawn(discovery::serve(udp, app.cfg.port, app.auth.enabled()));
    }

    let server = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>());
    // WebSocket ของจอปลายทางเปิดค้างไว้ตลอด จึงไม่รอให้ปิดเอง: ได้สัญญาณหยุดแล้วบันทึกสถานะและออกทันที
    tokio::select! {
        r = server => { if let Err(e) = r { eprintln!("server error: {e}"); } }
        _ = shutdown => { println!("กำลังปิด…"); }
    }
    app.write_state_now();
}
