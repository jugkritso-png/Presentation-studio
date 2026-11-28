/* Presentation Studio — หน้าแสดงผล (LED / Live Stream)
 * URL:  /output/<name>   เช่น /output/led, /output/stream
 * พารามิเตอร์เสริม (override ค่าจากหน้าควบคุม): ?background=transparent&scale=60&alignX=100 ...
 */
(() => {
  'use strict';
  const params0 = new URLSearchParams(location.search);
  // /output/<name> บนเซิร์ฟเวอร์จริง หรือ output.html?out=<name> บนเว็บเดโม
  const NAME = params0.get('out') || decodeURIComponent(location.pathname.split('/').filter(Boolean)[1] || 'stream');
  const params = new URLSearchParams(location.search);
  const overrides = {};
  for (const [k, v] of params) {
    if (k === 'clean' || k === 't' || k === 'key' || k === 'out') continue; // ไม่ใช่ค่าการแสดงผล
    overrides[k] = v === 'true' ? true : v === 'false' ? false : (v !== '' && !isNaN(v) ? Number(v) : v);
  }
  document.title = `Output: ${NAME}`;

  const $ = (id) => document.getElementById(id);
  const root = $('root'), canvas = $('canvas'), area = $('area'), black = $('black');
  const unmute = $('unmute');
  const test = $('test'), ident = $('ident'), status = $('status'), hint = $('hint');
  let current = null;      // layer ที่กำลังแสดง { key, el, box, img, videos }
  let wantedKey = '';
  let settings = {};
  let library = new Map();
  let lastState = null;
  let slideAspect = 16 / 9;

  // ---------- UI เล็กน้อย ----------
  const inObs = !!window.obsstudio;
  if (inObs || params.has('clean')) hint.remove();
  else setTimeout(() => { hint.style.opacity = '0'; setTimeout(() => hint.remove(), 600); }, 4000);
  function toggleFullscreen() {
    if (document.fullscreenElement) document.exitFullscreen();
    else document.documentElement.requestFullscreen().catch(() => {});
  }
  document.addEventListener('dblclick', toggleFullscreen);
  document.addEventListener('keydown', (e) => { if (e.key === 'f' || e.key === 'F') toggleFullscreen(); });

  // ---------- Layout ----------
  let areaSize = { w: 0, h: 0 };
  const transitionMs = () => (settings.transition === 'cut' ? 0 : (settings.transitionMs ?? 400));
  const fitMode = () => (settings.fit === 'fill' ? 'fill' : settings.fit === 'cover' ? 'cover' : 'contain');
  // กล่องสไลด์ในแต่ละ layer มีสัดส่วนเท่าสไลด์ วิดีโอจึงวางตามตำแหน่งเดิมใน PowerPoint ได้ทุกโหมด
  function fitLayer(l) {
    const box = l.firstElementChild;
    if (box) PSMedia.fitBox(box, areaSize.w, areaSize.h, slideAspect, l._live ? 'fill' : fitMode());
  }

  function layout() {
    const s = settings;
    const dpr = window.devicePixelRatio || 1;
    const transparent = String(s.background).toLowerCase() === 'transparent';
    document.body.style.background = transparent ? 'transparent' : '#000';
    root.style.background = transparent ? 'transparent' : '#000';
    canvas.style.background = transparent ? 'transparent' : (s.background || '#000');

    // ขนาด canvas: ถ้ากำหนดพิกเซล (ตาม pixel map ของ LED processor) ใช้ค่าพิกเซลจริงหารด้วย devicePixelRatio
    const cw = s.canvasWidth > 0 ? s.canvasWidth / dpr : window.innerWidth - (s.offsetX || 0) / dpr;
    const ch = s.canvasHeight > 0 ? s.canvasHeight / dpr : window.innerHeight - (s.offsetY || 0) / dpr;
    Object.assign(canvas.style, {
      left: (s.offsetX || 0) / dpr + 'px', top: (s.offsetY || 0) / dpr + 'px',
      width: cw + 'px', height: ch + 'px',
    });

    // ขนาดพื้นที่สไลด์
    const k = (s.scale || 100) / 100;
    let aw = cw * k, ah = ch * k;
    if (s.fit === 'contain' || !s.fit) {
      if (aw / ah > slideAspect) aw = ah * slideAspect; else ah = aw / slideAspect;
    }
    const ax = (cw - aw) * ((s.alignX ?? 50) / 100);
    const ay = (ch - ah) * ((s.alignY ?? 50) / 100);
    Object.assign(area.style, {
      left: ax + 'px', top: ay + 'px', width: aw + 'px', height: ah + 'px',
      borderRadius: (s.radius || 0) + 'px',
    });
    areaSize = { w: aw, h: ah };
    area.querySelectorAll('.layer').forEach(fitLayer);

    const ms = transitionMs();
    area.querySelectorAll('.layer').forEach((l) => { l.style.transition = `opacity ${ms}ms ease`; });
    black.style.transition = area.style.transition = `opacity ${Math.max(ms, 250)}ms ease`;

    if (s.testPattern) drawTestPattern(cw, ch, dpr);
    test.classList.toggle('on', !!s.testPattern);

    report();
  }
  window.addEventListener('resize', layout);

  function drawTestPattern(cw, ch, dpr) {
    const W = Math.round(cw * dpr), H = Math.round(ch * dpr);
    test.width = W; test.height = H;
    test.style.width = cw + 'px'; test.style.height = ch + 'px';
    const g = test.getContext('2d');
    g.fillStyle = '#111'; g.fillRect(0, 0, W, H);
    // แถบสี
    const bars = ['#fff', '#ff0', '#0ff', '#0f0', '#f0f', '#f00', '#00f', '#000'];
    const bh = H * 0.18;
    bars.forEach((c, i) => { g.fillStyle = c; g.fillRect((W / bars.length) * i, H - bh, W / bars.length + 1, bh); });
    // ตาราง
    const step = Math.max(32, Math.round(Math.min(W, H) / 12));
    g.strokeStyle = 'rgba(255,255,255,.35)'; g.lineWidth = 1;
    for (let x = 0; x <= W; x += step) { g.beginPath(); g.moveTo(x + .5, 0); g.lineTo(x + .5, H - bh); g.stroke(); }
    for (let y = 0; y <= H - bh; y += step) { g.beginPath(); g.moveTo(0, y + .5); g.lineTo(W, y + .5); g.stroke(); }
    // ขอบและเส้นทแยง
    g.strokeStyle = '#f00'; g.lineWidth = 2; g.strokeRect(1, 1, W - 2, H - 2);
    g.strokeStyle = 'rgba(255,255,255,.6)';
    g.beginPath(); g.moveTo(0, 0); g.lineTo(W, H); g.moveTo(W, 0); g.lineTo(0, H); g.stroke();
    // วงกลม
    g.beginPath(); g.arc(W / 2, H / 2, Math.min(W, H) * 0.3, 0, Math.PI * 2); g.stroke();
    // ข้อความ
    const fs = Math.max(14, Math.round(Math.min(W, H) / 14));
    g.fillStyle = '#fff'; g.textAlign = 'center'; g.textBaseline = 'middle';
    g.font = `700 ${fs}px system-ui, sans-serif`;
    g.fillText(`${settings.label || NAME}`, W / 2, H / 2 - fs * 0.7);
    g.font = `400 ${Math.round(fs * 0.7)}px system-ui, sans-serif`;
    g.fillText(`${W} × ${H} px`, W / 2, H / 2 + fs * 0.5);
  }

  // ---------- การแสดงสไลด์ ----------
  function srcFor(ref) {
    const r = PSMedia.resolve(library, ref);
    return r && !PSMedia.isLive(r.p) ? `${PSMedia.base}/media/${r.p.id}/slide-${r.slide}${r.p.slideExt || '.png'}${PSMedia.rev(r.p)}` : '';
  }

  function preload(ref) {
    const p = library.get(ref.pid);
    if (!p || ref.slide < 1 || ref.slide > p.pages) return;
    const src = srcFor(ref);
    if (src) { const i = new Image(); i.src = src; }
  }

  function retire(layer) {
    if (!layer) return;
    layer.el.classList.remove('on');
    layer.videos.forEach((v) => v.pause()); // ค้างเฟรมไว้ระหว่าง fade
    setTimeout(() => { PSMedia.stop(layer.videos); PSMedia.stopLive(layer.live); layer.el.remove(); }, transitionMs() + 100);
  }

  function show(ref) {
    const src = srcFor(ref);
    const res = PSMedia.resolve(library, ref);
    const live = !!(res && PSMedia.isLive(res.p));
    const key = (src || live) ? `${ref.pid}:${ref.slide}:${res.p.id}:${res.p.rev || 0}` : '';
    wantedKey = key;
    if (current && current.key === key) return;
    if (!key) { retire(current); current = null; return; }

    if (live) { // หน้าเว็บ / สตรีม: แสดงทันที ไม่ต้องรอภาพ
      const el = document.createElement('div');
      el.className = 'layer';
      el._live = true;
      el.style.transition = `opacity ${transitionMs()}ms ease`;
      const box = document.createElement('div');
      box.className = 'box';
      el.append(box);
      area.append(el);
      fitLayer(el);
      const layer = { key, el, box, ref, videos: [], live: PSMedia.buildLive(box, res.p, { audio: settings.audio === true && !settings.blackout }) };
      const old = current;
      current = layer;
      requestAnimationFrame(() => el.classList.add('on'));
      retire(old);
      return;
    }

    const el = document.createElement('div');
    el.className = 'layer';
    el.style.transition = `opacity ${transitionMs()}ms ease`;
    const box = document.createElement('div');
    box.className = 'box';
    const img = document.createElement('img');
    img.alt = '';
    box.append(img);
    el.append(box);
    const layer = { key, el, box, img, ref, videos: PSMedia.buildVideos(box, res.p, res.slide) };
    area.append(el);

    img.onload = () => {
      if (wantedKey !== key) { PSMedia.stop(layer.videos); el.remove(); return; } // มีคำสั่งใหม่ระหว่างโหลด
      const aspect = img.naturalWidth / img.naturalHeight;
      if (aspect && Math.abs(aspect - slideAspect) > 0.001) { slideAspect = aspect; layout(); }
      fitLayer(el);
      const swap = () => {
        if (wantedKey !== key) { PSMedia.stop(layer.videos); el.remove(); return; }
        const old = current;
        current = layer;
        el.classList.add('on');
        retire(old);
        syncMedia();
      };
      if (img.decode) img.decode().then(swap, swap); else swap();
    };
    img.onerror = () => console.warn('โหลดภาพไม่สำเร็จ', src);
    img.src = src;
  }

  // Playlist ตั้งให้ "ตัดดำ" หลังจบคลิป
  function playlistBlack() {
    const st = lastState;
    return !!(st && st.playlist && st.playlist.black && st.program && st.playlist.pid === st.program.pid);
  }

  // ---------- วิดีโอ ----------
  let audioBlocked = false;
  function syncMedia() {
    if (!current || !lastState) return;
    const audio = settings.audio === true && !settings.blackout && !playlistBlack();
    if (current.live && current.live.tagName === 'VIDEO') current.live.muted = !audio;
    const volume = Math.max(0, Math.min(100, Number(settings.volume ?? 100))) / 100;
    for (const el of current.videos) {
      const ps = PSMedia.playStateFor(lastState, current.ref.pid, current.ref.slide, el._info.id);
      PSMedia.sync(el, ps, {
        audio, volume,
        onBlocked: () => {
          audioBlocked = true;
          if (!inObs && !params.has('clean')) unmute.classList.add('on');
        },
      });
    }
  }
  setInterval(syncMedia, 250);
  unmute.addEventListener('click', () => {
    audioBlocked = false;
    unmute.classList.remove('on');
    PSMedia.unlockAudio();
    syncMedia();
  });
  document.addEventListener('click', () => { if (audioBlocked) unmute.click(); });

  function render() {
    if (!lastState) return;
    const s = lastState.outputs[NAME] || {};
    settings = { ...s, ...overrides };
    layout();
    const ref = settings.freeze ? settings.frozen : lastState.program;
    const blackout = !!settings.blackout || (!settings.freeze && playlistBlack());
    const transparent = String(settings.background).toLowerCase() === 'transparent';
    area.style.opacity = blackout ? '0' : '1';
    black.classList.toggle('on', blackout && !transparent);
    show(ref);
    syncMedia();
    // โหลดล่วงหน้า 2 สไลด์ถัดไปและ 1 สไลด์ก่อนหน้า (ช่วยมากเมื่อใช้ผ่านอินเทอร์เน็ต)
    if (ref) [1, 2, -1].forEach((d) => preload({ pid: ref.pid, slide: ref.slide + d }));
  }

  // ---------- Identify ----------
  let identTimer;
  function identify() {
    const dpr = window.devicePixelRatio || 1;
    ident.innerHTML = '';
    const t = document.createElement('div');
    t.textContent = `${settings.label || NAME}`;
    const sm = document.createElement('small');
    sm.textContent = `/output/${NAME} · ${Math.round(innerWidth * dpr)}×${Math.round(innerHeight * dpr)} px`;
    ident.append(t, sm);
    ident.classList.add('on');
    clearTimeout(identTimer);
    identTimer = setTimeout(() => ident.classList.remove('on'), 4000);
  }

  // ---------- WebSocket ----------
  let ws, retry = 0;
  function report() {
    if (ws && ws.readyState === 1) {
      const dpr = window.devicePixelRatio || 1;
      ws.send(JSON.stringify({ type: 'report', size: `${Math.round(innerWidth * dpr)}×${Math.round(innerHeight * dpr)}` }));
    }
  }
  function connect() {
    ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
    ws.onopen = () => {
      retry = 0;
      status.classList.remove('on');
      ws.send(JSON.stringify({ type: 'hello', role: 'output', output: NAME }));
      report();
      PSMedia.startClockSync(() => ws);
    };
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.type === 'library') { library = new Map(msg.items.map((p) => [p.id, p])); render(); }
      else if (msg.type === 'state') { lastState = msg.state; render(); }
      else if (msg.type === 'identify' && (!msg.name || msg.name === NAME)) identify();
      else if (msg.type === 'time') { PSMedia.onTime(msg); syncMedia(); }
    };
    ws.onclose = () => {
      if (!inObs && !params.has('clean')) status.classList.add('on'); // ภาพล่าสุดยังค้างอยู่บนจอ ไม่ดับ
      setTimeout(connect, Math.min(5000, 500 * 2 ** retry++));
    };
  }
  connect();
})();
