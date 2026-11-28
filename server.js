'use strict';
/**
 * Presentation Studio — เซิร์ฟเวอร์หลัก
 *
 *  /             หน้าควบคุม (Operator)
 *  /output/led   หน้าแสดงผลสำหรับจอ LED (เปิดเต็มจอบนจอที่ต่อกับ LED processor)
 *  /output/stream หน้าแสดงผลสำหรับระบบ Live streaming (OBS Browser Source / vMix Web Input)
 *  /ws           WebSocket สำหรับซิงก์สถานะแบบเรียลไทม์
 */
const express = require('express');
const multer = require('multer');
const http = require('http');
const path = require('path');
const fs = require('fs');
const fsp = fs.promises;
const crypto = require('crypto');
const os = require('os');
const { WebSocketServer } = require('ws');
const converter = require('./lib/converter');

const PORT = parseInt(process.env.PORT || '3000', 10);
const HOST = process.env.HOST || '0.0.0.0';
const DATA_DIR = path.resolve(process.env.DATA_DIR || path.join(__dirname, 'data'));
const PRES_DIR = path.join(DATA_DIR, 'presentations');
const UPLOAD_DIR = path.join(DATA_DIR, 'uploads');
const STATE_FILE = path.join(DATA_DIR, 'state.json');
const SLIDE_WIDTH = parseInt(process.env.SLIDE_WIDTH || '1920', 10);
const MAX_UPLOAD_MB = parseInt(process.env.MAX_UPLOAD_MB || '1024', 10);
const ACCESS_KEY = process.env.ACCESS_KEY || ''; // ถ้ากำหนด หน้าควบคุมต้องใส่ ?key=...

fs.mkdirSync(PRES_DIR, { recursive: true });
fs.mkdirSync(UPLOAD_DIR, { recursive: true });

// ---------------------------------------------------------------------------
// Library (คลังงานนำเสนอ)
// ---------------------------------------------------------------------------
/** @type {Map<string, any>} */
const library = new Map();

function loadLibrary() {
  for (const id of fs.readdirSync(PRES_DIR)) {
    const metaFile = path.join(PRES_DIR, id, 'meta.json');
    try {
      const meta = JSON.parse(fs.readFileSync(metaFile, 'utf8'));
      if (meta.status === 'processing') {
        meta.status = 'error';
        meta.error = 'การแปลงไฟล์ถูกขัดจังหวะ (เซิร์ฟเวอร์รีสตาร์ท) — กรุณาอัปโหลดใหม่';
      }
      library.set(id, meta);
    } catch { /* ข้ามโฟลเดอร์ที่ไม่สมบูรณ์ */ }
  }
}

async function saveMeta(meta) {
  await fsp.writeFile(path.join(PRES_DIR, meta.id, 'meta.json'), JSON.stringify(meta, null, 2));
}

function libraryList() {
  return [...library.values()].sort((a, b) => b.createdAt - a.createdAt);
}

// ---------------------------------------------------------------------------
// State (สถานะ Program / Preview / Outputs)
// ---------------------------------------------------------------------------
const OUTPUT_DEFAULTS = {
  led: {
    label: 'จอ LED',
    fit: 'contain',        // contain | cover | fill
    background: '#000000', // สีพื้นหลัง หรือ 'transparent'
    transition: 'fade',    // fade | cut
    transitionMs: 400,
    scale: 100,            // ขนาดสไลด์ (% ของพื้นที่)
    alignX: 50,            // ตำแหน่งแนวนอน 0-100 (%)
    alignY: 50,            // ตำแหน่งแนวตั้ง 0-100 (%)
    canvasWidth: 0,        // 0 = เต็มหน้าต่าง, หรือกำหนดพิกเซลตาม pixel map ของ LED
    canvasHeight: 0,
    offsetX: 0,
    offsetY: 0,
    radius: 0,
    blackout: false,
    freeze: false,
    frozen: null,
    testPattern: false,
  },
  stream: {
    label: 'Live Stream',
    fit: 'contain',
    background: '#000000',
    transition: 'fade',
    transitionMs: 400,
    scale: 100,
    alignX: 50,
    alignY: 50,
    canvasWidth: 0,
    canvasHeight: 0,
    offsetX: 0,
    offsetY: 0,
    radius: 0,
    blackout: false,
    freeze: false,
    frozen: null,
    testPattern: false,
  },
};

function defaultOutput(name) {
  return { ...(OUTPUT_DEFAULTS[name] || { ...OUTPUT_DEFAULTS.stream, label: name }) };
}

let state = {
  program: null, // { pid, slide }  slide เริ่มที่ 1
  preview: null,
  outputs: { led: defaultOutput('led'), stream: defaultOutput('stream') },
};

function loadState() {
  try {
    const saved = JSON.parse(fs.readFileSync(STATE_FILE, 'utf8'));
    state.program = saved.program || null;
    state.preview = saved.preview || null;
    for (const [name, o] of Object.entries(saved.outputs || {})) {
      state.outputs[name] = { ...defaultOutput(name), ...o, testPattern: false };
    }
  } catch { /* ใช้ค่าเริ่มต้น */ }
  // ตรวจว่า presentation ที่อ้างอิงยังอยู่
  for (const key of ['program', 'preview']) {
    if (state[key] && !isValidRef(state[key])) state[key] = null;
  }
}

let saveTimer = null;
function persistState() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    fsp.writeFile(STATE_FILE, JSON.stringify(state, null, 2)).catch((e) => console.error('save state:', e.message));
  }, 300);
}

function isValidRef(ref) {
  const p = ref && library.get(ref.pid);
  return !!(p && p.status === 'ready' && ref.slide >= 1 && ref.slide <= p.pages);
}

function clampRef(pid, slide) {
  const p = library.get(pid);
  if (!p || p.status !== 'ready') return null;
  return { pid, slide: Math.min(Math.max(1, Math.round(slide)), p.pages) };
}

function nextOf(ref) {
  if (!ref) return null;
  const p = library.get(ref.pid);
  if (!p) return null;
  return ref.slide < p.pages ? { pid: ref.pid, slide: ref.slide + 1 } : { ...ref };
}

const ALLOWED_OUTPUT_KEYS = {
  label: 'string', fit: ['contain', 'cover', 'fill'], background: 'string',
  transition: ['fade', 'cut'], transitionMs: 'number', scale: 'number', alignX: 'number', alignY: 'number',
  canvasWidth: 'number', canvasHeight: 'number', offsetX: 'number', offsetY: 'number', radius: 'number',
  blackout: 'boolean', freeze: 'boolean', testPattern: 'boolean',
};

function applyOutputPatch(name, patch) {
  if (!/^[a-z0-9_-]{1,32}$/i.test(name)) return;
  const o = state.outputs[name] || (state.outputs[name] = defaultOutput(name));
  for (const [k, v] of Object.entries(patch || {})) {
    const rule = ALLOWED_OUTPUT_KEYS[k];
    if (!rule) continue;
    if (Array.isArray(rule)) { if (rule.includes(v)) o[k] = v; continue; }
    if (rule === 'number') { const n = Number(v); if (Number.isFinite(n)) o[k] = n; continue; }
    if (rule === 'boolean') { o[k] = !!v; continue; }
    if (rule === 'string' && typeof v === 'string') o[k] = v.slice(0, 64);
  }
  o.scale = Math.min(Math.max(o.scale, 5), 100);
  o.alignX = Math.min(Math.max(o.alignX, 0), 100);
  o.alignY = Math.min(Math.max(o.alignY, 0), 100);
  o.transitionMs = Math.min(Math.max(o.transitionMs, 0), 5000);
  o.canvasWidth = Math.max(0, Math.round(o.canvasWidth));
  o.canvasHeight = Math.max(0, Math.round(o.canvasHeight));
  if ('freeze' in (patch || {})) o.frozen = o.freeze ? (state.program ? { ...state.program } : null) : null;
}

function handleCommand(msg) {
  const { action } = msg;
  switch (action) {
    case 'cue': { // เลือกสไลด์ไว้ที่ Preview
      state.preview = clampRef(msg.pid, msg.slide || 1);
      break;
    }
    case 'take': { // ส่ง Preview ขึ้น Program
      if (!state.preview) return;
      state.program = { ...state.preview };
      state.preview = nextOf(state.program);
      break;
    }
    case 'goto': { // ส่งขึ้น Program ทันที
      const ref = clampRef(msg.pid, msg.slide || 1);
      if (!ref) return;
      state.program = ref;
      state.preview = nextOf(ref);
      break;
    }
    case 'next':
    case 'prev':
    case 'first':
    case 'last': {
      const base = state.program || state.preview;
      if (!base) return;
      const p = library.get(base.pid);
      if (!p) return;
      let slide = state.program ? base.slide : 0;
      if (action === 'next') slide += 1;
      if (action === 'prev') slide -= 1;
      if (action === 'first') slide = 1;
      if (action === 'last') slide = p.pages;
      state.program = clampRef(base.pid, slide);
      state.preview = nextOf(state.program);
      break;
    }
    case 'clear': {
      state.program = null;
      break;
    }
    case 'output': {
      applyOutputPatch(String(msg.name || ''), msg.patch);
      break;
    }
    case 'blackoutAll': {
      for (const o of Object.values(state.outputs)) o.blackout = !!msg.value;
      break;
    }
    case 'resetOutput': {
      const name = String(msg.name || '');
      if (state.outputs[name]) state.outputs[name] = defaultOutput(name);
      break;
    }
    case 'identify': {
      broadcast({ type: 'identify', name: msg.name }, (c) => c.role === 'output');
      return;
    }
    default:
      return;
  }
  persistState();
  broadcastState();
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------
const app = express();
app.disable('x-powered-by');

function requireKey(req, res, next) {
  if (!ACCESS_KEY) return next();
  const key = req.get('x-access-key') || req.query.key;
  if (key === ACCESS_KEY) return next();
  res.status(401).json({ error: 'ต้องใช้ access key' });
}

const PUBLIC = path.join(__dirname, 'public');
app.get('/', (req, res) => res.sendFile(path.join(PUBLIC, 'control.html')));
app.get('/output/:name', (req, res) => res.sendFile(path.join(PUBLIC, 'output.html')));
app.use('/static', express.static(PUBLIC, { maxAge: '1h' }));

// ภาพสไลด์ (เปิดเฉพาะโฟลเดอร์ slides)
app.get('/media/:id/:file', (req, res) => {
  const { id, file } = req.params;
  if (!library.has(id) || !/^(slide|thumb)-\d+\.(png|jpg|webp)$/.test(file)) return res.sendStatus(404);
  res.sendFile(path.join(PRES_DIR, id, 'slides', file), { maxAge: '7d', immutable: true });
});

app.get('/api/info', (req, res) => {
  res.json({ capabilities: converter.capabilities(), accepted: converter.ACCEPTED_EXT, addresses: lanAddresses(), port: PORT, keyRequired: !!ACCESS_KEY });
});

app.get('/api/presentations', (req, res) => res.json(libraryList()));
app.get('/api/state', (req, res) => res.json(state));

const upload = multer({
  dest: UPLOAD_DIR,
  limits: { fileSize: MAX_UPLOAD_MB * 1024 * 1024, files: 20 },
  fileFilter: (req, file, cb) => {
    const ext = path.extname(fixName(file.originalname)).toLowerCase();
    cb(null, converter.ACCEPTED_EXT.includes(ext));
  },
});

// multer ถอดรหัสชื่อไฟล์เป็น latin1 — แปลงกลับเป็น UTF-8 เพื่อให้ชื่อภาษาไทยถูกต้อง
function fixName(name) {
  try {
    const utf8 = Buffer.from(name, 'latin1').toString('utf8');
    return utf8.includes('�') ? name : utf8;
  } catch { return name; }
}

app.post('/api/presentations', requireKey, upload.array('files'), async (req, res) => {
  const files = req.files || [];
  if (!files.length) return res.status(400).json({ error: 'ไม่มีไฟล์ หรือชนิดไฟล์ไม่รองรับ (รองรับ ' + converter.ACCEPTED_EXT.join(', ') + ')' });
  const created = [];
  for (const file of files) {
    const originalName = fixName(file.originalname);
    const ext = path.extname(originalName).toLowerCase();
    const id = crypto.randomBytes(6).toString('hex');
    const dir = path.join(PRES_DIR, id);
    await fsp.mkdir(dir, { recursive: true });
    const source = path.join(dir, 'source' + ext);
    await fsp.rename(file.path, source).catch(async () => {
      await fsp.copyFile(file.path, source);
      await fsp.unlink(file.path);
    });
    const meta = {
      id,
      name: path.basename(originalName, ext),
      originalName,
      type: ext.slice(1),
      size: file.size,
      status: 'processing',
      pages: 0,
      createdAt: Date.now(),
    };
    library.set(id, meta);
    await saveMeta(meta);
    created.push(meta);
    processPresentation(meta, source);
  }
  broadcastLibrary();
  res.json(created);
});

async function processPresentation(meta, source) {
  const started = Date.now();
  try {
    const result = await converter.convert(source, path.join(PRES_DIR, meta.id), { width: SLIDE_WIDTH });
    Object.assign(meta, result, { status: 'ready', error: null, convertMs: Date.now() - started });
    console.log(`✔ แปลง "${meta.originalName}" สำเร็จ ${meta.pages} หน้า (${meta.convertMs} ms)`);
  } catch (e) {
    meta.status = 'error';
    meta.error = e.message;
    console.error(`✘ แปลง "${meta.originalName}" ล้มเหลว:`, e.message);
  }
  if (!library.has(meta.id)) return; // ถูกลบระหว่างแปลง
  await saveMeta(meta).catch(() => {});
  broadcastLibrary();
}

app.patch('/api/presentations/:id', requireKey, express.json(), async (req, res) => {
  const meta = library.get(req.params.id);
  if (!meta) return res.sendStatus(404);
  if (typeof req.body.name === 'string' && req.body.name.trim()) meta.name = req.body.name.trim().slice(0, 200);
  await saveMeta(meta);
  broadcastLibrary();
  res.json(meta);
});

app.delete('/api/presentations/:id', requireKey, async (req, res) => {
  const { id } = req.params;
  if (!library.has(id)) return res.sendStatus(404);
  library.delete(id);
  await fsp.rm(path.join(PRES_DIR, id), { recursive: true, force: true });
  let changed = false;
  for (const key of ['program', 'preview']) {
    if (state[key] && state[key].pid === id) { state[key] = null; changed = true; }
  }
  for (const o of Object.values(state.outputs)) {
    if (o.frozen && o.frozen.pid === id) { o.frozen = null; changed = true; }
  }
  broadcastLibrary();
  if (changed) { persistState(); broadcastState(); }
  res.json({ ok: true });
});

app.use((err, req, res, next) => {
  if (err instanceof multer.MulterError) return res.status(413).json({ error: err.message });
  console.error(err);
  res.status(500).json({ error: err.message });
});

// ---------------------------------------------------------------------------
// WebSocket
// ---------------------------------------------------------------------------
const server = http.createServer(app);
const wss = new WebSocketServer({ server, path: '/ws' });
/** @type {Map<import('ws').WebSocket, {id:string, role:string, output?:string, ip:string, since:number, size?:string, authed:boolean}>} */
const clients = new Map();

function send(ws, msg) {
  if (ws.readyState === 1) ws.send(JSON.stringify(msg));
}

function broadcast(msg, filter = () => true) {
  const data = JSON.stringify(msg);
  for (const [ws, info] of clients) if (ws.readyState === 1 && filter(info)) ws.send(data);
}

function broadcastState() { broadcast({ type: 'state', state }); }
function broadcastLibrary() { broadcast({ type: 'library', items: libraryList() }); }
function broadcastClients() {
  const list = [...clients.values()].map(({ id, role, output, ip, since, size }) => ({ id, role, output, ip, since, size }));
  broadcast({ type: 'clients', clients: list }, (c) => c.role === 'control');
}

wss.on('connection', (ws, req) => {
  const info = {
    id: crypto.randomBytes(4).toString('hex'),
    role: 'unknown',
    ip: (req.headers['x-forwarded-for'] || req.socket.remoteAddress || '').toString().replace('::ffff:', ''),
    since: Date.now(),
    authed: !ACCESS_KEY,
  };
  clients.set(ws, info);
  ws.isAlive = true;
  ws.on('pong', () => { ws.isAlive = true; });

  ws.on('message', (raw) => {
    let msg;
    try { msg = JSON.parse(raw); } catch { return; }
    if (msg.type === 'hello') {
      info.role = msg.role === 'control' ? 'control' : 'output';
      info.output = info.role === 'output' ? String(msg.output || 'stream').slice(0, 32) : undefined;
      if (ACCESS_KEY && msg.key === ACCESS_KEY) info.authed = true;
      if (info.role === 'output' && !state.outputs[info.output] && /^[a-z0-9_-]{1,32}$/i.test(info.output)) {
        state.outputs[info.output] = defaultOutput(info.output);
        persistState();
        broadcastState();
      }
      send(ws, { type: 'welcome', id: info.id, authed: info.authed });
      send(ws, { type: 'library', items: libraryList() });
      send(ws, { type: 'state', state });
      broadcastClients();
      return;
    }
    if (msg.type === 'report') { // output แจ้งขนาดหน้าจอ
      info.size = String(msg.size || '').slice(0, 32);
      broadcastClients();
      return;
    }
    if (msg.type === 'cmd') {
      if (info.role !== 'control') return;
      if (!info.authed) return send(ws, { type: 'error', error: 'ต้องใช้ access key' });
      handleCommand(msg);
    }
  });

  ws.on('close', () => {
    clients.delete(ws);
    broadcastClients();
  });
});

// ตรวจการเชื่อมต่อที่หลุด
setInterval(() => {
  for (const ws of wss.clients) {
    if (!ws.isAlive) { ws.terminate(); continue; }
    ws.isAlive = false;
    ws.ping();
  }
}, 15000);

function lanAddresses() {
  const out = [];
  for (const list of Object.values(os.networkInterfaces())) {
    for (const a of list || []) if (a.family === 'IPv4' && !a.internal) out.push(a.address);
  }
  return out;
}

// ---------------------------------------------------------------------------
loadLibrary();
loadState();

server.listen(PORT, HOST, () => {
  const caps = converter.capabilities();
  const addrs = ['localhost', ...lanAddresses()];
  console.log('\n🎬 Presentation Studio พร้อมใช้งาน\n');
  for (const a of addrs) {
    console.log(`  หน้าควบคุม     http://${a}:${PORT}/`);
  }
  console.log(`  จอ LED         http://${addrs[addrs.length - 1]}:${PORT}/output/led`);
  console.log(`  Live Stream    http://${addrs[addrs.length - 1]}:${PORT}/output/stream\n`);
  console.log(`  LibreOffice (PPT/PPTX): ${caps.soffice ? 'พร้อม' : 'ไม่พบ ✘'}`);
  console.log(`  pdftoppm (PDF):         ${caps.pdftoppm ? 'พร้อม' : 'ไม่พบ ✘'}`);
  if (ACCESS_KEY) console.log('  🔒 เปิดใช้ ACCESS_KEY สำหรับหน้าควบคุม');
  console.log('');
});

function shutdown() {
  clearTimeout(saveTimer);
  try { fs.writeFileSync(STATE_FILE, JSON.stringify(state, null, 2)); } catch { /* ignore */ }
  process.exit(0);
}
process.on('SIGINT', shutdown);
process.on('SIGTERM', shutdown);
