/* Presentation Studio — จอผู้พูด (/presenter)
 * แสดงสไลด์ที่ออกอากาศ สไลด์ถัดไป เวลาที่เหลือของช่วง (จาก Rundown) ข้อความจากผู้ควบคุม และโน้ตผู้พูด
 * เป็นจอดูอย่างเดียว ไม่ส่งคำสั่งควบคุม
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const pad = (n) => String(n).padStart(2, '0');
  const dur = (sec) => {
    sec = Math.round(Math.abs(sec));
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
    return h ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
  };
  const hhmm = (d) => `${pad(d.getHours())}:${pad(d.getMinutes())}`;

  let library = new Map();
  let state = null;
  let shown = { key: '', ref: null, videos: [], aspect: 16 / 9 };

  const slideUrl = (p, n) => `${PSMedia.base}/media/${p.id}/slide-${n}${p.slideExt || '.png'}${PSMedia.rev(p)}`;
  const thumbUrl = (p, n) => `${PSMedia.base}/media/${p.id}/thumb-${n}${p.thumbExt || '.jpg'}${PSMedia.rev(p)}`;
  function emptyEl(text) { const d = document.createElement('div'); d.className = 'empty'; d.textContent = text; return d; }
  function allBlack() {
    const outs = state ? Object.values(state.outputs) : [];
    return outs.length > 0 && outs.every((o) => o.blackout);
  }

  // ---------- สไลด์ปัจจุบัน ----------
  const stage = $('stage'), screen = $('screen'), current = stage.parentElement;
  // สไลด์ชิดบน กว้างเต็มคอลัมน์ (ถ้าสูงเกินพื้นที่ให้ย่อตามความสูง) แล้วสถานะวิดีโอต่อท้ายทันที
  function layout() {
    const W = current.clientWidth;
    const stacked = stackedMq.matches; // แนวตั้ง: คอลัมน์สูงตามเนื้อหา ใช้ความกว้างอย่างเดียว
    const h = stacked ? W / shown.aspect : Math.min(Math.max(80, current.clientHeight - 34), W / shown.aspect);
    stage.style.height = h + 'px';
    PSMedia.fitBox(screen, W, h, shown.aspect, 'contain');
  }
  const stackedMq = matchMedia('(max-width: 900px), (orientation: portrait)');
  stackedMq.addEventListener('change', layout);
  new ResizeObserver(layout).observe(current);

  function renderCurrent() {
    const ref = state && state.program;
    const res = ref && PSMedia.resolve(library, ref);
    const key = res ? `${ref.pid}:${ref.slide}:${res.p.rev || 0}` : '';
    if (key === shown.key) return;
    PSMedia.stop(shown.videos);
    shown = { key, ref, videos: [], aspect: res && res.p.width && res.p.height ? res.p.width / res.p.height : 16 / 9 };
    screen.classList.toggle('live', !!res);
    if (!res) { screen.replaceChildren(emptyEl('ยังไม่มีสไลด์ออกอากาศ')); layout(); return; }
    if (PSMedia.isLive(res.p)) {
      screen.replaceChildren(emptyEl(`● แสดงสด · ${res.p.link.source}\n${res.p.name}`));
      layout();
      return;
    }
    const box = document.createElement('div');
    box.className = 'box';
    const img = document.createElement('img');
    img.alt = '';
    img.src = slideUrl(res.p, res.slide);
    img.onload = () => { if (img.naturalWidth) { shown.aspect = img.naturalWidth / img.naturalHeight; layout(); } };
    box.append(img);
    shown.videos = PSMedia.buildVideos(box, res.p, res.slide);
    box.append(...shown.videos);
    screen.replaceChildren(box);
    layout();
  }

  // วิดีโอบนจอผู้พูดเล่นแบบปิดเสียง ตรงกับจอหลัก
  function syncVideos() {
    if (!state || !shown.ref) { $('vstat').replaceChildren(); return; }
    let status = null;
    for (const el of shown.videos) {
      const ps = PSMedia.playStateFor(state, shown.ref.pid, shown.ref.slide, el._info.id);
      PSMedia.sync(el, ps, { audio: false, volume: 0 });
      if (!status) {
        const total = el._info.duration || el.duration || 0;
        const pos = ps ? PSMedia.position(ps) : 0;
        status = { playing: !!(ps && ps.playing), pos: total ? (el._info.loop ? pos % total : Math.min(pos, total)) : pos, total };
      }
    }
    const v = $('vstat');
    if (!status) { if (v.childNodes.length) v.replaceChildren(); return; }
    v.className = 'vstat' + (status.playing ? ' playing' : '');
    const dot = document.createElement('span'); dot.className = 'dot';
    const b = document.createElement('b');
    b.textContent = status.total ? `${PSMedia.fmt(status.pos)} / ${PSMedia.fmt(status.total)}` : PSMedia.fmt(status.pos);
    v.replaceChildren(dot, status.playing ? 'วิดีโอกำลังเล่น ' : status.pos > 0.1 ? 'วิดีโอหยุดอยู่ ' : 'วิดีโอรอเล่น ', b);
  }

  // ---------- ส่วนอื่น ----------
  function nextRef() {
    const st = state;
    if (!st || !st.program) return null;
    if (st.preview && !(st.preview.pid === st.program.pid && st.preview.slide === st.program.slide)) return st.preview;
    const p = library.get(st.program.pid);
    return p && st.program.slide < p.pages ? { pid: p.id, slide: st.program.slide + 1 } : null;
  }

  let nextKey = null;
  function renderNext() {
    const ref = nextRef();
    const res = ref && PSMedia.resolve(library, ref);
    const key = res ? `${ref.pid}:${ref.slide}:${res.p.rev || 0}` : '';
    if (key === nextKey) return;
    nextKey = key;
    const box = $('nextThumb');
    if (!res) {
      box.replaceChildren(emptyEl('จบชุดสไลด์'));
      $('nextText').textContent = state && state.program ? 'สไลด์สุดท้ายแล้ว' : '—';
      return;
    }
    if (PSMedia.isLive(res.p)) box.replaceChildren(emptyEl('● แสดงสด'));
    else {
      const img = document.createElement('img');
      img.alt = '';
      img.src = thumbUrl(res.p, res.slide);
      box.replaceChildren(img);
    }
    const p = library.get(ref.pid);
    const same = state.program && ref.pid === state.program.pid;
    $('nextText').textContent = p && p.playlist ? `คลิป ${ref.slide}: ${res.p.name}` : same ? `หน้า ${ref.slide}` : `${p.name} · หน้า ${ref.slide}`;
  }

  function renderTop() {
    const st = state;
    const p = st && st.program && library.get(st.program.pid);
    const onair = $('onair');
    const black = allBlack();
    onair.textContent = black ? 'BLACKOUT' : p ? 'ON AIR' : 'ว่าง';
    onair.className = 'onair' + (black ? ' black' : p ? ' live' : '');
    const rd = st && st.rundown;
    $('title').textContent = p ? p.name : rd && rd.title ? rd.title : 'จอผู้พูด';
    $('pos').textContent = p ? `${st.program.slide} / ${p.pages}` : '';
    document.title = p ? `จอผู้พูด · ${p.name}` : 'จอผู้พูด';
  }

  function renderNotes() {
    const st = state;
    let text = '';
    const ref = st && st.program;
    const res = ref && PSMedia.resolve(library, ref);
    if (res && res.p.notes) text = res.p.notes[res.slide - 1] || '';
    const el = $('notes');
    if (el.dataset.text === text) return;
    el.dataset.text = text;
    el.textContent = text || 'ไม่มีโน้ตสำหรับสไลด์นี้';
    el.classList.toggle('none', !text);
    el.scrollTop = 0;
  }

  let lastMsg = '';
  function renderMessage() {
    const text = (state && state.message) || '';
    const el = $('msg');
    el.hidden = !text;
    if (text === lastMsg) return;
    lastMsg = text;
    el.textContent = text ? `จากผู้ควบคุม: ${text}` : '';
    el.classList.remove('new');
    if (text) { void el.offsetWidth; el.classList.add('new'); }
  }

  // เวลาที่เหลือของช่วงใน Rundown (ไม่มี Rundown = นาฬิกา)
  function renderTimer() {
    const now = new Date();
    $('clock').textContent = hhmm(now);
    const rd = state && state.rundown;
    const i = rd && rd.current ? rd.items.findIndex((x) => x.id === rd.current) : -1;
    const timer = $('timer');
    if (i < 0) {
      $('timerLabel').textContent = 'เวลาตอนนี้';
      timer.textContent = hhmm(now);
      timer.className = 'timer';
      $('clock').hidden = true;
      const first = rd && rd.items && rd.items[0];
      $('seg').textContent = first ? `ช่วงแรก: ${first.title}` : '';
      return;
    }
    $('clock').hidden = false;
    const it = rd.items[i];
    const used = Math.max(0, (rd.heldAt ?? PSMedia.serverNow()) - rd.itemStarted);
    const left = it.planned * 1000 - used;
    const held = rd.heldAt != null;
    $('timerLabel').textContent = held ? 'พักเวลาอยู่' : it.planned ? (left >= 0 ? 'เหลือเวลาในช่วงนี้' : 'เกินเวลาแล้ว') : 'เวลาที่ใช้ในช่วงนี้';
    timer.textContent = !it.planned ? dur(used / 1000) : left >= 0 ? dur(left / 1000) : `+${dur(-left / 1000)}`;
    timer.className = 'timer' + (it.planned && left < 0 ? ' over' : it.planned && left <= 120000 ? ' warn' : '') + (held ? ' held' : '');
    const seg = $('seg');
    const nx = rd.items[i + 1];
    const b = document.createElement('b');
    b.textContent = it.title || `ช่วงที่ ${i + 1}`;
    seg.replaceChildren(b, it.presenter ? ` · ${it.presenter}` : '', nx ? ` → ถัดไป: ${nx.title}${nx.presenter ? ` (${nx.presenter})` : ''}` : ' · ช่วงสุดท้าย');
  }

  function render() {
    if (!state) return;
    renderTop();
    renderCurrent();
    renderNext();
    renderNotes();
    renderMessage();
    renderTimer();
    syncVideos();
  }
  setInterval(() => { renderTimer(); syncVideos(); }, 250);

  // ---------- ขนาดตัวอักษรโน้ต ----------
  let noteSize = 24;
  try { noteSize = Number(localStorage.getItem('ps.noteSize')) || 24; } catch { /* ignore */ }
  function setNoteSize(n) {
    noteSize = Math.max(16, Math.min(56, n));
    document.documentElement.style.setProperty('--note', noteSize + 'px');
    try { localStorage.setItem('ps.noteSize', String(noteSize)); } catch { /* ignore */ }
  }
  setNoteSize(noteSize);
  $('fontDown').onclick = () => setNoteSize(noteSize - 2);
  $('fontUp').onclick = () => setNoteSize(noteSize + 2);

  // ---------- เต็มจอ / ไม่ให้จอดับ ----------
  const toggleFs = () => (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen?.())?.catch?.(() => {});
  document.addEventListener('dblclick', (e) => { if (!e.target.closest('button')) toggleFs(); });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'f' || e.key === 'F') toggleFs();
    else if (e.key === '+' || e.key === '=') setNoteSize(noteSize + 2);
    else if (e.key === '-') setNoteSize(noteSize - 2);
  });
  setTimeout(() => { $('hint').style.opacity = '0'; }, 4000);
  let wakeLock = null;
  async function keepAwake() {
    try { if ('wakeLock' in navigator && !wakeLock) { wakeLock = await navigator.wakeLock.request('screen'); wakeLock.addEventListener('release', () => { wakeLock = null; }); } } catch { /* ไม่รองรับ */ }
  }
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') keepAwake(); });
  keepAwake();

  // ---------- WebSocket ----------
  let ws, retry = 0;
  function connect() {
    ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
    ws.onopen = () => {
      retry = 0;
      $('conn').classList.remove('off');
      ws.send(JSON.stringify({ type: 'hello', role: 'presenter' }));
      PSMedia.startClockSync(() => ws);
    };
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.type === 'library') { library = new Map(msg.items.map((p) => [p.id, p])); shown.key = '?'; nextKey = null; render(); }
      else if (msg.type === 'state') { state = msg.state; render(); }
      else if (msg.type === 'time') PSMedia.onTime(msg);
    };
    ws.onclose = () => {
      $('conn').classList.add('off');
      setTimeout(connect, Math.min(5000, 500 * 2 ** retry++));
    };
  }
  connect();
})();
