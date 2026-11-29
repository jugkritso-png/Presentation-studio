/* Presentation Studio — เซิร์ฟเวอร์จำลองสำหรับเว็บเดโม (SharedWorker)
 *
 * ทำงานแทนเซิร์ฟเวอร์ Rust ในเบราว์เซอร์: ทุกแท็บ (หน้าควบคุม + หน้าจอ output) เชื่อมมาที่ worker ตัวเดียวกัน
 * ตรรกะคำสั่งเป็นการแปลงจาก src/model.rs แบบตรงตัว (cue/take/goto/next, วิดีโอ, Playlist, Output)
 * คลังไฟล์โหลดจาก demo-data/library.json ซึ่งแปลงไว้ล่วงหน้าด้วยโปรแกรมจริงตอน build เว็บเดโม
 */
(() => {
'use strict';

const START_LEAD_MS = 200;
const now = () => Date.now();
const rand = (n) => Math.floor(Math.random() * n);
const hex = (n) => [...crypto.getRandomValues(new Uint8Array(n))].map((b) => b.toString(16).padStart(2, '0')).join('');

// ---------------------------------------------------------------------------
// ข้อมูล
// ---------------------------------------------------------------------------
const OUTPUT_DEFAULT = {
  label: 'Output', fit: 'contain', background: '#000000', transition: 'fade', transitionMs: 400,
  scale: 100, alignX: 50, alignY: 50, canvasWidth: 0, canvasHeight: 0, offsetX: 0, offsetY: 0, radius: 0,
  blackout: false, freeze: false, frozen: null, testPattern: false, audio: false, volume: 100,
  source: 'pgm', gfx: [],
};
const GFX_DEFAULT = {
  l3Name: '', l3Title: '', l3On: false, l3Since: 0, l3Auto: 8,
  logoPid: null, logoOpacity: 90, logoPos: 'tr', logoSize: 10,
  countTo: '', countLabel: 'เริ่มงานใน', bg: null, loopPid: null, loopSince: 0,
};
const outputFor = (name) => ({ ...OUTPUT_DEFAULT, gfx: [], label: name === 'led' ? 'จอ LED' : name === 'stream' ? 'Live Stream' : name, audio: name === 'stream' });
const validName = (n) => typeof n === 'string' && /^[A-Za-z0-9_-]{1,32}$/.test(n);

let library = new Map();
const state = {
  program: null, preview: null,
  outputs: { led: outputFor('led'), stream: outputFor('stream') },
  media: null, settings: { nextPlaysVideo: true }, playlist: null,
  rundown: { title: '', startTime: '', items: [], current: null, itemStarted: 0, showStarted: null, heldAt: null, actuals: {} },
  message: '',
  graphics: { ...GFX_DEFAULT },
};
const ready = (async () => {
  const items = await (await fetch('demo-data/library.json')).json();
  library = new Map(items.map((p) => [p.id, p]));
  // ตัวอย่างลำดับรายการ จากไฟล์ในคลังเดโม
  const deck = items.find((p) => p.kind !== 'video' && !p.playlist && p.pages > 1);
  const pl = items.find((p) => p.playlist);
  const seg = (title, pid, presenter, planned) => ({ title, pid, slide: 1, presenter, planned });
  const logo = items.find((p) => p.type === 'png');
  Object.assign(state.graphics, { l3Name: 'ธนา วงศ์สวัสดิ์', l3Title: 'ผู้อำนวยการฝ่ายผลิตภัณฑ์', logoPid: logo ? logo.id : null, loopPid: pl ? pl.id : null, loopSince: now() });
  state.outputs.stream.gfx = ['l3', 'logo'];
  rundownUpdate({ title: 'งานเปิดตัวสินค้า', startTime: '', items: [
    seg('เปิดงาน · พิธีกร', null, 'พิธีกร', 120),
    seg(deck ? deck.name : 'นำเสนอ', deck ? deck.id : null, 'ธนา วงศ์สวัสดิ์', 600),
    seg(pl ? pl.name : 'วิดีโอ', pl ? pl.id : null, '', 180),
    seg('ถาม-ตอบ', null, 'วิทยากร', 300),
  ] });
})();

const sameRef = (a, b) => !!(a && b && a.pid === b.pid && a.slide === b.slide);
const clone = (x) => (x ? JSON.parse(JSON.stringify(x)) : x);
const isReady = (p) => p && p.status === 'ready';
const plDef = (pid) => { const p = library.get(pid); return p && p.playlist; };

function clampRef(pid, slide) {
  const p = library.get(pid);
  if (!isReady(p) || !p.pages) return null;
  return { pid, slide: Math.min(Math.max(1, Math.round(slide)), p.pages) };
}
function nextOf(r) {
  const p = library.get(r.pid);
  return p ? { pid: r.pid, slide: Math.min(r.slide + 1, p.pages) } : null;
}
function resolve(r) {
  const p = r && library.get(r.pid);
  if (!p) return null;
  if (p.playlist) {
    const item = p.playlist.items[r.slide - 1];
    const src = item && library.get(item.pid);
    return src ? { p: src, slide: 1 } : null;
  }
  return { p, slide: r.slide };
}
const videosOn = (r) => { const x = resolve(r); return x ? (x.p.videos || []).filter((v) => v.slide === x.slide) : []; };
const position = (ps, t) => (ps.playing ? Math.max(0, (t - ps.base) / 1000) : ps.pos);

// ---------------------------------------------------------------------------
// วิดีโอ
// ---------------------------------------------------------------------------
function syncMedia(t) {
  const r = state.program;
  if (!r) { state.media = null; return; }
  if (state.media && state.media.pid === r.pid && state.media.slide === r.slide) return;
  const vids = videosOn(r);
  if (!vids.length) { state.media = null; return; }
  const videos = {};
  for (const v of vids) {
    videos[v.id] = v.autoplay
      ? { playing: true, base: t + START_LEAD_MS, pos: 0, started: true }
      : { playing: false, base: 0, pos: 0, started: false };
  }
  state.media = { pid: r.pid, slide: r.slide, videos };
}

function mediaOp(op, vid, pos, t) {
  const m = state.media;
  if (!m) return false;
  let targets;
  if (vid) { if (!m.videos[vid]) return false; targets = [vid]; } else targets = Object.keys(m.videos);
  const anyPlaying = targets.some((k) => m.videos[k].playing);
  const play = (st, from) => { st.playing = true; st.started = true; st.base = t + START_LEAD_MS - Math.round(from * 1000); };
  for (const k of targets) {
    const st = m.videos[k];
    if (op === 'play') { if (!st.playing) play(st, st.pos); }
    else if (op === 'pause') { if (st.playing) { st.pos = position(st, t); st.playing = false; } }
    else if (op === 'toggle') {
      if (anyPlaying) { if (st.playing) { st.pos = position(st, t); st.playing = false; } } else play(st, st.pos);
    } else if (op === 'restart') { st.pos = 0; play(st, 0); }
    else if (op === 'seek') { const p = Math.max(0, Number(pos) || 0); st.pos = p; st.started = true; if (st.playing) st.base = t - Math.round(p * 1000); }
    else return false;
  }
  return true;
}

function nextPlaysPendingVideo(t) {
  if (!state.settings.nextPlaysVideo || !state.program || !state.media) return false;
  const pending = videosOn(state.program).find((v) => state.media.videos[v.id] && !state.media.videos[v.id].started);
  return pending ? mediaOp('play', pending.id, null, t) : false;
}

// ---------------------------------------------------------------------------
// Playlist
// ---------------------------------------------------------------------------
function playlistNext(r) {
  const def = plDef(r.pid);
  if (!def) return null;
  const n = def.items.length;
  if (!n) return null;
  if (def.shuffle && n > 1) return ((r.slide - 1 + rand(n - 1) + 1) % n) + 1;
  if (r.slide < n) return r.slide + 1;
  return def.loop ? 1 : null;
}

function syncPlaylist(prev, t) {
  const r = state.program;
  if (!r || !plDef(r.pid)) { state.playlist = null; return; }
  const run = state.playlist && state.playlist.pid === r.pid ? state.playlist : null;
  if (run) {
    if (!sameRef(prev, r)) { run.itemStarted = t; run.handled = null; run.black = false; }
  } else {
    state.playlist = { pid: r.pid, returnRef: prev && prev.pid !== r.pid ? prev : null, black: false, handled: null, itemStarted: t };
  }
}

function playlistAdvance(r, t) {
  const prev = clone(state.program);
  const next = playlistNext(r);
  if (next) {
    const nr = { pid: r.pid, slide: next };
    const after = playlistNext(nr);
    state.preview = after ? { pid: r.pid, slide: after } : null;
    state.program = nr;
  } else {
    const back = state.playlist && state.playlist.returnRef;
    const def = plDef(r.pid);
    if (!(def && def.afterEnd === 'return' && back && isValidRef(back))) return;
    state.preview = nextOf(back);
    state.program = back;
  }
  syncMedia(t);
  syncPlaylist(prev, t);
}

function isValidRef(r) {
  const p = library.get(r.pid);
  return !!(isReady(p) && r.slide >= 1 && r.slide <= p.pages);
}

function tick(t) {
  const g = state.graphics;
  const hid = g.l3On && g.l3Auto > 0 && t - g.l3Since >= g.l3Auto * 1000;
  if (hid) g.l3On = false;
  return tickPlaylist(t) || hid;
}

// กราฟิกซ้อน (ตรงกับ Studio::graphics_update)
const HHMM = /^([01]\d|2[0-3]):[0-5]\d$/;
function graphicsUpdate(msg, t) {
  const g = state.graphics;
  const before = JSON.stringify(g);
  const text = (k, n) => (typeof msg[k] === 'string' ? msg[k].trim().slice(0, n) : null);
  const uint = (k, lo, hi) => (Number.isFinite(Number(msg[k])) && msg[k] !== null && msg[k] !== '' ? Math.min(hi, Math.max(lo, Math.round(Number(msg[k])))) : null);
  const pidOf = (k) => {
    if (!(k in msg)) return undefined;
    if (msg[k] === null || msg[k] === '') return null;
    return typeof msg[k] === 'string' && isReady(library.get(msg[k])) ? msg[k] : undefined;
  };
  let v;
  if ((v = text('l3Name', 120)) !== null) g.l3Name = v;
  if ((v = text('l3Title', 160)) !== null) g.l3Title = v;
  if ((v = uint('l3Auto', 0, 600)) !== null) g.l3Auto = v;
  if ((v = uint('logoOpacity', 10, 100)) !== null) g.logoOpacity = v;
  if ((v = uint('logoSize', 3, 40)) !== null) g.logoSize = v;
  if (['tl', 'tr', 'bl', 'br'].includes(msg.logoPos)) g.logoPos = msg.logoPos;
  if ((v = text('countTo', 5)) !== null && (v === '' || HHMM.test(v))) g.countTo = v;
  if ((v = text('countLabel', 80)) !== null) g.countLabel = v;
  if ((v = pidOf('logoPid')) !== undefined) g.logoPid = v;
  if ((v = pidOf('loopPid')) !== undefined && (v === null || library.get(v).playlist)) {
    if (v !== g.loopPid) g.loopSince = t;
    g.loopPid = v;
  }
  if ('bg' in msg) {
    if (msg.bg === null) g.bg = null;
    else if (msg.bg && typeof msg.bg.pid === 'string') { const r = clampRef(msg.bg.pid, Number(msg.bg.slide) || 1); if (r) g.bg = r; }
  }
  if (g.l3On && !g.l3Name && !g.l3Title) g.l3On = false;
  return JSON.stringify(g) !== before;
}

function tickPlaylist(t) {
  const r = state.program, run = state.playlist;
  const def = r && plDef(r.pid);
  if (!def || !run || run.handled === r.slide || run.black) return false;
  const x = resolve(r);
  if (!x) return false;
  const v = (x.p.videos || []).find((y) => y.slide === x.slide);
  let endAt;
  if (v) {
    const ps = state.media && state.media.videos[v.id];
    if (!ps || !v.duration || !ps.playing || v.loop) return false;
    endAt = ps.base + v.duration * 1000;
  } else endAt = run.itemStarted + Math.max(1, def.imageSeconds || 10) * 1000;
  if (t < endAt) return false;
  run.handled = r.slide;
  if (def.endMode === 'cue') return true;
  if (def.endMode === 'black') { run.black = true; return true; }
  playlistAdvance(r, t);
  return true;
}

function playlistUpdate(pid, msg) {
  const p = library.get(pid);
  if (!p || !p.playlist) return false;
  const def = p.playlist;
  const onAirItem = state.program && state.program.pid === pid ? (def.items[state.program.slide - 1] || {}).pid : null;
  if (Array.isArray(msg.items)) {
    def.items = msg.items
      .map((x) => (typeof x === 'string' ? x : x && x.pid))
      .filter((id) => id && id !== pid && library.has(id) && !library.get(id).playlist && isReady(library.get(id)) && library.get(id).pages >= 1)
      .slice(0, 500)
      .map((id) => ({ pid: id }));
    p.pages = def.items.length;
  }
  if (['continue', 'cue', 'black'].includes(msg.endMode)) def.endMode = msg.endMode;
  if (['hold', 'return'].includes(msg.afterEnd)) def.afterEnd = msg.afterEnd;
  if (typeof msg.loop === 'boolean') def.loop = msg.loop;
  if (typeof msg.shuffle === 'boolean') def.shuffle = msg.shuffle;
  if (onAirItem && state.program) {
    const old = state.program.slide;
    const idx = def.items.findIndex((i) => i.pid === onAirItem);
    state.program.slide = idx >= 0 ? idx + 1 : Math.min(old, Math.max(1, p.pages));
    if (state.media && state.media.pid === pid && state.media.slide === old) state.media.slide = state.program.slide;
    if (state.playlist && state.playlist.pid === pid && state.playlist.handled === old) state.playlist.handled = state.program.slide;
  }
  for (const k of ['program', 'preview']) {
    const r = state[k];
    if (r && r.pid === pid && (!p.pages || r.slide > p.pages)) state[k] = null;
  }
  return true;
}

// ลำดับรายการ (ตรงกับ Studio::rundown_update / rundown_go)
const str = (v, n) => (typeof v === 'string' ? v.trim().slice(0, n) : '');
function rundownUpdate(msg) {
  const rd = state.rundown;
  let changed = false;
  if (typeof msg.title === 'string') { rd.title = str(msg.title, 200); changed = true; }
  if (typeof msg.startTime === 'string') {
    const t = msg.startTime.trim();
    const m = t.match(/^(\d\d):(\d\d)$/);
    if (t && !(m && +m[1] < 24 && +m[2] < 60)) return false;
    rd.startTime = t; changed = true;
  }
  if (Array.isArray(msg.items)) {
    const seen = new Set();
    const items = msg.items.slice(0, 300).map((v) => {
      v = v || {};
      let id = str(v.id, 32);
      if (!id || !/^[\w-]+$/.test(id) || seen.has(id)) id = 'r' + hex(4);
      seen.add(id);
      const n = Number(v.planned);
      return {
        id, title: str(v.title, 200),
        pid: typeof v.pid === 'string' && library.has(v.pid) ? v.pid : null,
        slide: Math.min(100000, Math.max(1, Math.floor(Number(v.slide)) || 1)),
        presenter: str(v.presenter, 100),
        planned: Number.isFinite(n) ? Math.floor(Math.min(86400, Math.max(0, n))) : 0,
      };
    });
    if (rd.current && !items.some((i) => i.id === rd.current)) { rd.current = null; rd.heldAt = null; }
    for (const k of Object.keys(rd.actuals)) if (!items.some((i) => i.id === k)) delete rd.actuals[k];
    rd.items = items; changed = true;
  }
  return changed;
}
function rundownGo(id, t) {
  const rd = state.rundown;
  let idx;
  if (typeof id === 'string') idx = rd.items.findIndex((i) => i.id === id);
  else if (rd.current) { idx = rd.items.findIndex((i) => i.id === rd.current); idx = idx >= 0 && idx + 1 < rd.items.length ? idx + 1 : -1; }
  else idx = rd.items.length ? 0 : -1;
  if (idx < 0) return false;
  const item = rd.items[idx];
  if (rd.current) rd.actuals[rd.current] = Math.max(0, (rd.heldAt ?? t) - rd.itemStarted);
  rd.current = item.id; rd.itemStarted = t; rd.heldAt = null;
  if (rd.showStarted == null) rd.showStarted = t;
  const r = item.pid && clampRef(item.pid, item.slide);
  if (r) {
    if (sameRef(state.program, r)) state.media = null;
    state.preview = nextOf(r);
    state.program = r;
  }
  return true;
}

// ---------------------------------------------------------------------------
// คำสั่งจากหน้าควบคุม (ตรงกับ Studio::handle_command)
// ---------------------------------------------------------------------------
function applyOutputPatch(name, patch) {
  if (!validName(name)) return false;
  const o = state.outputs[name] || (state.outputs[name] = outputFor(name));
  const int = (v) => (Number.isFinite(Number(v)) ? Math.round(Number(v)) : null);
  const clampSet = (k, v, lo, hi) => { const n = int(v); if (n !== null) o[k] = Math.min(hi, Math.max(lo, n)); };
  for (const [k, v] of Object.entries(patch || {})) {
    if (k === 'label' || k === 'background') { if (typeof v === 'string') o[k] = v.slice(0, 64); }
    else if (k === 'fit') { if (['contain', 'cover', 'fill'].includes(v)) o.fit = v; }
    else if (k === 'transition') { if (['fade', 'cut'].includes(v)) o.transition = v; }
    else if (k === 'transitionMs') clampSet(k, v, 0, 5000);
    else if (k === 'scale') clampSet(k, v, 5, 100);
    else if (k === 'alignX' || k === 'alignY') clampSet(k, v, 0, 100);
    else if (k === 'canvasWidth' || k === 'canvasHeight') clampSet(k, v, 0, 32768);
    else if (k === 'offsetX' || k === 'offsetY') clampSet(k, v, -32768, 32768);
    else if (k === 'radius') clampSet(k, v, 0, 1000);
    else if (k === 'volume') clampSet(k, v, 0, 100);
    else if (k === 'blackout' || k === 'testPattern' || k === 'audio') o[k] = !!v;
    else if (k === 'source') { if (['pgm', 'bg', 'loop', 'black'].includes(v)) o.source = v; }
    else if (k === 'gfx') { if (Array.isArray(v)) o.gfx = ['l3', 'logo', 'count'].filter((x) => v.includes(x)); }
    else if (k === 'freeze') { o.freeze = !!v; o.frozen = o.freeze ? clone(state.program) : null; }
  }
  return true;
}

/** คืน 'state' | 'library' | 'both' | {identify} | null */
function handleCommand(msg, t) {
  const prev = clone(state.program);
  const out = handleInner(msg, t);
  if (out === 'state' || out === 'both') {
    if (state.media && !(state.program && state.media.pid === state.program.pid && state.media.slide === state.program.slide)) state.media = null;
    syncMedia(t);
    syncPlaylist(prev, t);
  }
  return out;
}

function handleInner(msg, t) {
  const { action } = msg;
  const pid = typeof msg.pid === 'string' ? msg.pid : '';
  const slide = Number.isFinite(Number(msg.slide)) ? Math.round(Number(msg.slide)) : 1;
  const name = typeof msg.name === 'string' ? msg.name : '';
  switch (action) {
    case 'cue': state.preview = clampRef(pid, slide); return 'state';
    case 'take': {
      if (!state.preview) return null;
      const pv = state.preview;
      state.preview = nextOf(pv);
      state.program = pv;
      return 'state';
    }
    case 'goto': {
      const r = clampRef(pid, slide);
      if (!r) return null;
      if (sameRef(state.program, r) && plDef(pid)) {
        state.media = null;
        if (state.playlist) Object.assign(state.playlist, { black: false, handled: null, itemStarted: t });
      }
      state.preview = nextOf(r);
      state.program = r;
      return 'state';
    }
    case 'next':
      if (nextPlaysPendingVideo(t)) return 'state';
      if (state.program && plDef(state.program.pid)) {
        const r = state.program;
        const n = playlistNext(r);
        if (!n) {
          const before = clone(state.program);
          playlistAdvance(r, t);
          return sameRef(before, state.program) ? null : 'state';
        }
        const nr = { pid: r.pid, slide: n };
        const after = playlistNext(nr);
        state.preview = after ? { pid: r.pid, slide: after } : null;
        state.program = nr;
        if (state.playlist) state.playlist.black = false;
        return 'state';
      }
    // fall through
    case 'prev': case 'first': case 'last': {
      const base = state.program || state.preview;
      if (!base) return null;
      const p = library.get(base.pid);
      if (!p) return null;
      let s = state.program ? base.slide : 0;
      if (action === 'next') s += 1; else if (action === 'prev') s -= 1; else if (action === 'first') s = 1; else s = p.pages;
      state.program = clampRef(base.pid, s);
      state.preview = state.program ? nextOf(state.program) : null;
      return 'state';
    }
    case 'clear': state.program = null; return 'state';
    case 'output': return msg.patch && applyOutputPatch(name, msg.patch) ? 'state' : null;
    case 'blackoutAll': for (const o of Object.values(state.outputs)) o.blackout = !!msg.value; return 'state';
    case 'resetOutput': if (!state.outputs[name]) return null; state.outputs[name] = outputFor(name); return 'state';
    case 'identify': return { identify: name || null };
    case 'media': return mediaOp(msg.op, msg.vid, msg.pos, t) ? 'state' : null;
    case 'settings': if (typeof msg.nextPlaysVideo === 'boolean') state.settings.nextPlaysVideo = msg.nextPlaysVideo; return 'state';
    case 'videoProps': {
      const p = library.get(pid);
      const v = p && (p.videos || []).find((x) => x.id === msg.vid);
      if (!v) return null;
      for (const k of ['autoplay', 'loop', 'muted']) if (typeof msg[k] === 'boolean') v[k] = msg[k];
      return 'library';
    }
    case 'rundownUpdate': return rundownUpdate(msg) ? 'state' : null;
    case 'rundownGo': return rundownGo(msg.id, t) ? 'state' : null;
    case 'rundownHold': {
      const rd = state.rundown;
      if (!rd.current) return null;
      if (rd.heldAt != null) { rd.itemStarted += t - rd.heldAt; rd.heldAt = null; } else rd.heldAt = t;
      return 'state';
    }
    case 'graphics': return graphicsUpdate(msg, t) ? 'state' : null;
    case 'lowerThird': {
      const g = state.graphics;
      const show = typeof msg.show === 'boolean' ? msg.show : !g.l3On;
      if (show && !g.l3Name && !g.l3Title) return null;
      g.l3On = show;
      if (show) g.l3Since = t;
      return 'state';
    }
    case 'presenterMessage': {
      const text = typeof msg.text === 'string' ? msg.text.trim().slice(0, 300) : '';
      if (text === state.message) return null;
      state.message = text;
      return 'state';
    }
    case 'rundownReset': Object.assign(state.rundown, { current: null, heldAt: null, showStarted: null, actuals: {} }); return 'state';
    case 'playlistUpdate': return playlistUpdate(pid, msg) ? 'both' : null;
    default: return null;
  }
}

// ---------------------------------------------------------------------------
// ลิงก์ (เดโม: แสดงสดได้, ดึงมาเก็บต้องใช้โปรแกรมจริง)
// ---------------------------------------------------------------------------
function classify(raw) {
  let u;
  try { u = new URL(String(raw).trim()); } catch { throw new Error('ลิงก์ไม่ถูกต้อง — ต้องขึ้นต้นด้วย https:// หรือ http://'); }
  if (!/^https?:$/.test(u.protocol)) throw new Error('รองรับเฉพาะลิงก์ http:// และ https://');
  const host = u.hostname.toLowerCase();
  const demoNote = 'เว็บเดโมดึงไฟล์มาเก็บไม่ได้ — ติดตั้งโปรแกรมเพื่อใช้โหมดนี้';
  const base = { canCopy: false, canLive: true, recommended: 'live', liveKind: 'web', embedUrl: u.href, isPlaylist: false, needsYtdlp: false, note: demoNote };
  if (host === 'youtu.be' || host.endsWith('youtube.com')) {
    const list = u.searchParams.get('list');
    const vid = host === 'youtu.be' ? u.pathname.slice(1) : (u.searchParams.get('v') || (u.pathname.match(/\/(?:shorts|embed)\/([\w-]+)/) || [])[1]);
    if (!vid && !list) throw new Error('ไม่พบรหัสวิดีโอหรือ playlist ในลิงก์ YouTube');
    const embedUrl = vid
      ? `https://www.youtube.com/embed/${vid}?autoplay=1&controls=0&rel=0&playsinline=1&modestbranding=1`
      : `https://www.youtube.com/embed/videoseries?list=${list}&autoplay=1&controls=0&rel=0&playsinline=1`;
    return { ...base, source: vid ? 'YouTube' : 'YouTube playlist', liveKind: 'youtube', embedUrl, isPlaylist: !vid };
  }
  if (host.endsWith('vimeo.com')) {
    const id = (u.pathname.match(/(\d+)\/?$/) || [])[1];
    if (!id) throw new Error('ไม่พบรหัสวิดีโอในลิงก์ Vimeo');
    return { ...base, source: 'Vimeo', liveKind: 'vimeo', embedUrl: `https://player.vimeo.com/video/${id}?autoplay=1&controls=0&dnt=1` };
  }
  if (host === 'docs.google.com' && u.pathname.startsWith('/presentation/d/')) {
    const id = u.pathname.split('/')[3];
    return { ...base, source: 'Google Slides', embedUrl: `https://docs.google.com/presentation/d/${id}/embed?start=false&loop=false` };
  }
  if (u.pathname.toLowerCase().endsWith('.m3u8')) return { ...base, source: 'สตรีมสด HLS', liveKind: 'hls' };
  return { ...base, source: 'หน้าเว็บ', note: 'บางเว็บไม่ยอมให้ฝังในหน้าอื่น จะเห็นหน้าว่าง · ' + demoNote };
}

// ---------------------------------------------------------------------------
// HTTP จำลอง
// ---------------------------------------------------------------------------
const libraryList = () => [...library.values()].sort((a, b) => b.createdAt - a.createdAt);
const blankMeta = (id, name, kind) => ({
  id, name, originalName: name, type: kind, size: 0, status: 'ready', pages: 0, createdAt: now(), error: null,
  width: 0, height: 0, videos: [], warnings: [], rev: 0,
});

function api(method, path, body) {
  const t = now();
  if (method === 'GET' && path === '/api/info') {
    return [200, { capabilities: { soffice: true, pdftoppm: true, ffmpeg: true, ytdlp: false }, accepted: [], addresses: [], port: 0, authEnabled: false, outputToken: null, publicUrl: null, demo: true }];
  }
  if (method === 'GET' && path === '/api/presentations') return [200, libraryList()];
  if (method === 'GET' && path === '/api/state') return [200, state];
  if (method === 'POST' && path === '/api/playlists') {
    const id = hex(6);
    const meta = blankMeta(id, (body && body.name ? String(body.name).trim() : '') || 'Playlist ใหม่', 'playlist');
    meta.playlist = { items: [], endMode: 'continue', loop: false, shuffle: false, afterEnd: 'hold', imageSeconds: 10 };
    library.set(id, meta);
    broadcastLibrary();
    return [200, meta];
  }
  if (method === 'POST' && path === '/api/links/inspect') {
    try { return [200, classify(body && body.url)]; } catch (e) { return [400, { error: e.message }]; }
  }
  if (method === 'POST' && path === '/api/links') {
    let info;
    try { info = classify(body && body.url); } catch (e) { return [400, { error: e.message }]; }
    if (body.mode === 'copy') return [400, { error: info.note }];
    const id = hex(6);
    const meta = blankMeta(id, (body.name || '').trim() || `${info.source} · ${new URL(body.url).hostname}`, info.liveKind);
    meta.pages = 1;
    meta.link = { url: body.url, mode: 'live', source: info.source, liveKind: info.liveKind, embedUrl: info.embedUrl, sync: false, lastChecked: 0, updatePending: false };
    library.set(id, meta);
    broadcastLibrary();
    return [200, meta];
  }
  let m = path.match(/^\/api\/presentations\/([\w-]+)$/);
  if (m && method === 'PATCH') {
    const p = library.get(m[1]);
    if (!p) return [404, { error: 'ไม่พบ' }];
    if (body && typeof body.name === 'string' && body.name.trim()) p.name = body.name.trim().slice(0, 200);
    broadcastLibrary();
    return [200, p];
  }
  if (m && method === 'DELETE') {
    const id = m[1];
    if (!library.delete(id)) return [404, { error: 'ไม่พบ' }];
    for (const p of library.values()) if (p.playlist) {
      const before = p.playlist.items.length;
      playlistUpdate(p.id, { items: p.playlist.items.filter((i) => i.pid !== id) });
      if (p.playlist.items.length !== before && state.program && state.program.pid === p.id && !resolve(state.program)) state.program = null;
    }
    for (const k of ['program', 'preview']) if (state[k] && state[k].pid === id) state[k] = null;
    for (const it of state.rundown.items) if (it.pid === id) it.pid = null;
    { const g = state.graphics; if (g.logoPid === id) g.logoPid = null; if (g.loopPid === id) g.loopPid = null; if (g.bg && g.bg.pid === id) g.bg = null; }
    if (state.media && state.media.pid === id) state.media = null;
    for (const o of Object.values(state.outputs)) if (o.frozen && o.frozen.pid === id) o.frozen = null;
    syncMedia(t);
    broadcastLibrary();
    broadcastState();
    return [200, { ok: true }];
  }
  if (path.endsWith('/refresh')) return [400, { error: 'เว็บเดโมดึงจากต้นทางไม่ได้' }];
  return [404, { error: 'ไม่มีในเว็บเดโม' }];
}

// ---------------------------------------------------------------------------
// การเชื่อมต่อ (WebSocket จำลอง)
// ---------------------------------------------------------------------------
const clients = new Map(); // key -> { port, sid, role, output, size, since }
let nextKey = 1;

function sendTo(c, msg) { c.port.postMessage({ kind: 'ws', sid: c.sid, data: JSON.stringify(msg) }); }
function broadcast(msg, filter = () => true) { for (const c of clients.values()) if (c.role && filter(c)) sendTo(c, msg); }
function broadcastState() { broadcast({ type: 'state', state }); }
function broadcastLibrary() { broadcast({ type: 'library', items: libraryList() }); }
function broadcastClients() {
  const list = [...clients.values()].filter((c) => c.role).map((c) => ({ id: String(c.key), role: c.role, output: c.output, ip: 'เบราว์เซอร์นี้', since: c.since, size: c.size }));
  broadcast({ type: 'clients', clients: list }, (c) => c.role === 'control');
}

function onWs(c, text) {
  let msg;
  try { msg = JSON.parse(text); } catch { return; }
  if (msg.type === 'hello') {
    c.role = ['control', 'presenter', 'remote'].includes(msg.role) ? msg.role : 'output';
    c.output = c.role === 'output' ? String(msg.output || 'stream').slice(0, 32) : undefined;
    if (c.role === 'output' && validName(c.output) && !state.outputs[c.output]) {
      state.outputs[c.output] = outputFor(c.output);
      broadcastState();
    }
    sendTo(c, { type: 'welcome', id: String(c.key), authed: true });
    sendTo(c, { type: 'library', items: libraryList() });
    sendTo(c, { type: 'state', state });
    broadcastClients();
  } else if (msg.type === 'time') {
    sendTo(c, { type: 'time', t0: msg.t0, server: now() });
  } else if (msg.type === 'report') {
    c.size = String(msg.size || '').slice(0, 32);
    broadcastClients();
  } else if (msg.type === 'cmd' && c.role === 'remote') {
    // รีโมตมือถือ: คำสั่งชุดเล็กเหมือนเซิร์ฟเวอร์จริง
    const allowed = ['next', 'prev', 'first', 'last', 'blackoutAll', 'media', 'callTeam'];
    if (!allowed.includes(msg.action) || (msg.action === 'media' && msg.op !== 'toggle')) { sendTo(c, { type: 'error', error: 'รีโมตใช้คำสั่งนี้ไม่ได้' }); return; }
    if (msg.action === 'callTeam') {
      const t = now();
      if (t - (c.lastCall || 0) < 3000) return;
      c.lastCall = t;
      const text = (typeof msg.text === 'string' && msg.text.trim().slice(0, 120)) || 'ผู้พูดเรียกทีม';
      broadcast({ type: 'call', text, at: t }, (x) => x.role === 'control');
      sendTo(c, { type: 'callSent', at: t });
      return;
    }
    const out = handleCommand(msg, now());
    if (out === 'state' || out === 'both') broadcastState();
  } else if (msg.type === 'cmd' && c.role === 'control') {
    const out = handleCommand(msg, now());
    if (!out) return;
    if (out.identify !== undefined) { broadcast({ type: 'identify', name: out.identify }, (x) => x.role === 'output'); return; }
    if (out === 'library' || out === 'both') broadcastLibrary();
    if (out === 'state' || out === 'both') broadcastState();
  }
}

setInterval(() => { if (tick(now())) broadcastState(); }, 100);

/** เชื่อม "พอร์ต" หนึ่งตัว (MessagePort ของ SharedWorker หรือตัวแทนที่ส่งผ่าน BroadcastChannel) */
function connectPort(port) {
  port.onmessage = async (ev) => {
    await ready;
    const m = ev.data;
    if (m.kind === 'open') {
      const key = nextKey++;
      clients.set(key, { key, port, sid: m.sid, role: null, since: now() });
      port.postMessage({ kind: 'open', sid: m.sid });
    } else if (m.kind === 'ws') {
      const c = [...clients.values()].find((x) => x.port === port && x.sid === m.sid);
      if (c) onWs(c, m.data);
    } else if (m.kind === 'close') {
      for (const [k, c] of clients) if (c.port === port && (m.sid == null || c.sid === m.sid)) clients.delete(k);
      broadcastClients();
    } else if (m.kind === 'api') {
      const [status, body] = api(m.method, m.path, m.body);
      port.postMessage({ kind: 'api', id: m.id, status, body });
    }
  };
  if (port.start) port.start();
}

// SharedWorker: แต่ละแท็บที่เชื่อมเข้ามา / ในหน้าเว็บ (เบราว์เซอร์ที่ไม่มี SharedWorker): ให้ demo.js เรียกใช้เอง
self.onconnect = (e) => connectPort(e.ports[0]);
self.PSDemoServer = { connectPort };
})();
