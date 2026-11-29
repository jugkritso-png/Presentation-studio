/* Presentation Studio — โหมด Lite (/lite)
 * หน้าควบคุมแบบย่อ: งานในคลัง · จอที่ออกอากาศ · ถัดไป / ก่อนหน้า / จอดำ · ภาพย่อ · สไลด์ถัดไป + โน้ต
 * กดภาพย่อ = ออกอากาศทันที (ไม่มี Preview แยก) ส่วนอื่นทั้งหมดอยู่ในโหมดเต็มรูปแบบ
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const DEMO = !!window.PS_DEMO;
  const FULL = DEMO ? 'index.html' : '/';
  $('full').href = FULL;
  $('emptyFull').href = FULL;
  const safeGet = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
  const safeSet = (k, v) => { try { localStorage.setItem(k, v); } catch { /* ignore */ } };
  try { localStorage.setItem('ps.mode', 'lite'); } catch { /* ignore */ }

  let library = new Map(), state = null, clients = [], ws = null, retry = 0;
  let browseId = safeGet('ps.browse');
  let outputToken = '';

  const media = (p, kind, n) => `${PSMedia.base}/media/${p.id}/${kind}-${n}${(kind === 'slide' ? p.slideExt : p.thumbExt) || (kind === 'slide' ? '.png' : '.jpg')}${PSMedia.rev(p)}`;
  const sameRef = (a, b) => !!(a && b && a.pid === b.pid && a.slide === b.slide);
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  function toast(text) {
    const t = $('toast'); t.textContent = text; t.classList.add('on');
    clearTimeout(toast.t); toast.t = setTimeout(() => t.classList.remove('on'), 2400);
  }
  function cmd(action, extra = {}) {
    if (ws && ws.readyState === 1) ws.send(JSON.stringify({ type: 'cmd', action, ...extra }));
    else toast('ยังไม่ได้เชื่อมต่อเซิร์ฟเวอร์');
  }
  const allBlack = () => { const o = state ? Object.values(state.outputs) : []; return o.length > 0 && o.every((x) => x.blackout); };
  const ready = () => [...library.values()].filter((p) => p.status !== 'error');

  // ---------- งานในคลัง ----------
  function metaOf(p) {
    if (p.status === 'processing') return 'กำลังแปลง…';
    if (p.playlist) return `${p.pages || 0} คลิป`;
    if (PSMedia.isLive(p)) return 'สด';
    const v = (p.videos || [])[0];
    if (p.pages === 1 && v && v.duration) return PSMedia.fmt(v.duration);
    return `${p.pages || 0} หน้า`;
  }
  let filesSig = '';
  function renderFiles() {
    const list = ready().sort((a, b) => (b.createdAt || 0) - (a.createdAt || 0));
    const onair = state && state.program && state.program.pid;
    const sig = JSON.stringify([list.map((p) => [p.id, p.name, p.status, p.pages]), onair, browseId]);
    if (sig === filesSig) return;
    filesSig = sig;
    $('files').replaceChildren(...list.map((p) => {
      const b = el('button', 'file' + (p.id === onair ? ' onair' : ''));
      b.type = 'button';
      b.setAttribute('aria-current', String(p.id === browseId));
      b.append(el('span', 'dot'), el('span', 'nm', p.name), el('span', 'mt', metaOf(p)));
      b.title = p.name;
      b.addEventListener('click', () => { browseId = p.id; safeSet('ps.browse', p.id); render(); });
      return b;
    }));
  }

  // ---------- จอที่ออกอากาศ ----------
  let screenKey = null, aspect = 16 / 9;
  const box = $('screenbox'), screen = $('screen');
  function layout() {
    const W = box.clientWidth, H = box.clientHeight;
    if (!W || !H) return;
    PSMedia.fitBox(screen, W, H, aspect, 'contain');
  }
  new ResizeObserver(layout).observe(box);

  function renderScreen() {
    const ref = state && state.program;
    const res = ref && PSMedia.resolve(library, ref);
    const p = ref && library.get(ref.pid);
    const black = allBlack();
    const key = res ? `${ref.pid}:${ref.slide}:${res.p.rev || 0}` : '';
    if (key !== screenKey) {
      screenKey = key;
      const kids = [];
      if (!res) kids.push(el('div', 'msg', 'ยังไม่มีสไลด์ออกอากาศ\nเลือกงานทางซ้ายแล้วกดภาพย่อ'));
      else if (PSMedia.isLive(res.p)) kids.push(el('div', 'msg', `● แสดงสด · ${res.p.link.source}\n${res.p.name}`));
      else {
        const img = new Image();
        img.alt = '';
        img.onload = () => { if (img.naturalWidth) { aspect = img.naturalWidth / img.naturalHeight; layout(); } };
        img.src = media(res.p, 'slide', res.slide);
        kids.push(img);
      }
      kids.push(el('span', 'tag'), el('span', 'counter'));
      const v = el('button', 'vchip'); v.type = 'button'; v.hidden = true; v.addEventListener('click', () => cmd('media', { op: 'toggle' }));
      kids.push(v);
      screen.replaceChildren(...kids);
    }
    screen.classList.toggle('live', !!p && !black);
    screen.classList.toggle('dark', black);
    const tag = screen.querySelector('.tag');
    tag.hidden = !p && !black;
    tag.textContent = black ? 'BLACK' : 'ON AIR';
    tag.classList.toggle('black', black);
    const counter = screen.querySelector('.counter');
    counter.hidden = !p;
    if (p) counter.textContent = `${ref.slide} / ${p.pages}`;
    const b = $('black');
    b.setAttribute('aria-pressed', String(black));
    b.lastChild.textContent = black ? 'แสดงกลับ' : 'จอดำ';
    layout();
    tickVideo();
  }
  // วิดีโอบนสไลด์ที่ออกอากาศ: สถานะ + ปุ่มเล่น/หยุด
  function tickVideo() {
    const chip = screen.querySelector('.vchip');
    if (!chip || !state) return;
    const ref = state.program;
    const res = ref && PSMedia.resolve(library, ref);
    const v = res && (res.p.videos || []).find((x) => x.slide === res.slide);
    chip.hidden = !v;
    if (!v) return;
    const ps = PSMedia.playStateFor(state, ref.pid, ref.slide, v.id);
    const playing = !!(ps && ps.playing);
    const pos = ps ? PSMedia.position(ps) : 0;
    const total = v.duration || 0;
    const shown = total ? (v.loop ? pos % total : Math.min(pos, total)) : pos;
    const mode = playing ? 'pause' : 'play';
    if (chip.dataset.mode !== mode) {
      chip.dataset.mode = mode;
      chip.innerHTML = (playing // ไอคอนคงที่ในโค้ด
        ? '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M8 5v14M16 5v14"/></svg>'
        : '<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>') + '<b></b>';
      chip.title = playing ? 'หยุดวิดีโอ (P)' : 'เล่นวิดีโอ (P)';
    }
    chip.querySelector('b').textContent = total ? `${PSMedia.fmt(shown)} / ${PSMedia.fmt(total)}` : PSMedia.fmt(shown);
  }

  // ---------- ภาพย่อของงานที่เลือก ----------
  let stripKey = '';
  function nextRef() {
    const r = state && state.program;
    if (!r) return null;
    if (state.preview && !sameRef(state.preview, r)) return state.preview;
    const p = library.get(r.pid);
    return p && r.slide < p.pages ? { pid: r.pid, slide: r.slide + 1 } : null;
  }
  function renderStrip() {
    let p = browseId && library.get(browseId);
    if (!p && state && state.program) { p = library.get(state.program.pid); if (p) browseId = p.id; }
    if (!p && ready()[0]) { p = ready()[0]; browseId = p.id; }
    const strip = $('strip');
    if (!p) { strip.replaceChildren(); stripKey = ''; return; }
    const key = `${p.id}:${p.pages}:${p.rev || 0}:${p.status}:${p.playlist ? JSON.stringify(p.playlist.items) : ''}`;
    if (key !== stripKey) {
      stripKey = key;
      const items = [];
      if (p.status === 'processing') items.push(el('div', 'th', null));
      for (let n = 1; p.status === 'ready' && n <= p.pages; n++) {
        const b = el('button', 'th');
        b.type = 'button';
        b.dataset.n = n;
        const res = PSMedia.resolve(library, { pid: p.id, slide: n });
        if (res && !PSMedia.isLive(res.p)) { const img = new Image(); img.alt = ''; img.loading = 'lazy'; img.src = media(res.p, 'thumb', res.slide); b.append(img); }
        else b.append(el('span', 'nm', res ? `● สด · ${res.p.name}` : ''));
        if (p.playlist && res) b.title = res.p.name;
        b.append(el('span', 'n', String(n)));
        b.setAttribute('aria-label', `ออกอากาศ${p.playlist ? 'คลิป' : 'สไลด์'} ${n}`);
        b.addEventListener('click', () => cmd('goto', { pid: p.id, slide: n }));
        items.push(b);
      }
      strip.replaceChildren(...items);
    }
    const nx = nextRef();
    for (const b of strip.querySelectorAll('.th[data-n]')) {
      const ref = { pid: p.id, slide: Number(b.dataset.n) };
      b.classList.toggle('pgm', !!(state && sameRef(state.program, ref)));
      b.classList.toggle('nxt', sameRef(nx, ref));
    }
    const cur = strip.querySelector('.th.pgm');
    if (cur && renderStrip.last !== cur.dataset.n) { renderStrip.last = cur.dataset.n; cur.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }
  }

  // ---------- ถัดไป + โน้ต ----------
  let nextKey = null;
  function renderSide() {
    const nref = nextRef();
    const nres = nref && PSMedia.resolve(library, nref);
    const key = nres ? `${nref.pid}:${nref.slide}:${nres.p.rev || 0}` : (state && state.program ? 'last' : 'none');
    if (key !== nextKey) {
      nextKey = key;
      const bx = $('nextBox');
      if (nres && !PSMedia.isLive(nres.p)) { const img = new Image(); img.alt = ''; img.src = media(nres.p, 'thumb', nres.slide); bx.replaceChildren(img); }
      else bx.replaceChildren(el('div', 'msg', nres ? '● แสดงสด' : key === 'last' ? 'สไลด์สุดท้าย' : '—'));
      const np = nref && library.get(nref.pid);
      $('nextCap').textContent = !nres ? '' : np && np.playlist ? `คลิป ${nref.slide}: ${nres.p.name}` : np && state.program && np.id === state.program.pid ? `หน้า ${nref.slide}` : `${np ? np.name : ''} · หน้า ${nref.slide}`;
    }
    const ref = state && state.program;
    const res = ref && PSMedia.resolve(library, ref);
    const text = (res && res.p.notes && res.p.notes[res.slide - 1]) || '';
    const notes = $('notes');
    if (notes.dataset.text !== text) {
      notes.dataset.text = text;
      notes.textContent = text || 'ไม่มีโน้ตสำหรับสไลด์นี้';
      notes.classList.toggle('none', !text);
      notes.scrollTop = 0;
    }
  }

  // ---------- แถบบน: ชื่องาน + สถานะจอ ----------
  function outputLink(name) {
    if (DEMO) return `${location.origin}${PSMedia.base}/output.html?out=${encodeURIComponent(name)}`;
    return `/output/${encodeURIComponent(name)}${outputToken ? `?t=${encodeURIComponent(outputToken)}` : ''}`;
  }
  let chipsSig = '';
  function renderTop() {
    const p = state && state.program && library.get(state.program.pid);
    const rd = state && state.rundown;
    $('show').textContent = (rd && rd.title) || (p ? p.name : '');
    if (!state) return;
    const rows = Object.entries(state.outputs).map(([name, o]) => {
      const n = clients.filter((c) => c.role === 'output' && c.output === name).length;
      return { name, label: o.label || name, on: n > 0, black: !!o.blackout };
    });
    const pres = clients.filter((c) => c.role === 'presenter').length;
    const sig = JSON.stringify([rows, pres]);
    if (sig === chipsSig) return;
    chipsSig = sig;
    const make = () => [...rows.map((r) => {
      const a = el('a', 'chip' + (r.black ? ' black' : r.on ? ' on' : ' off'));
      a.href = outputLink(r.name); a.target = '_blank'; a.rel = 'noopener';
      a.title = `${r.label}: ${r.black ? 'จอดำอยู่' : r.on ? 'เชื่อมต่อแล้ว' : 'ยังไม่มีจอเชื่อมต่อ'} · คลิกเพื่อเปิด`;
      a.append(el('i'), r.label);
      return a;
    }), (() => {
      const a = el('a', 'chip' + (pres ? ' on' : ' off'));
      a.href = DEMO ? 'presenter.html' : `/presenter${outputToken ? `?t=${encodeURIComponent(outputToken)}` : ''}`;
      a.target = '_blank'; a.rel = 'noopener';
      a.title = pres ? 'จอผู้พูดเชื่อมต่อแล้ว' : 'ยังไม่มีจอผู้พูด · คลิกเพื่อเปิด';
      a.append(el('i'), 'จอผู้พูด');
      return a;
    })()];
    $('chips').replaceChildren(...make());
    $('phoneChips').replaceChildren(...make());
  }

  function render() {
    const has = library.size > 0;
    $('empty').hidden = has || !state;
    $('main').hidden = !has;
    if (!state) return;
    renderTop();
    if (!has) return;
    renderFiles();
    renderScreen();
    renderStrip();
    renderSide();
  }
  setInterval(() => {
    const d = new Date();
    $('clock').textContent = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
    tickVideo();
  }, 500);

  // ---------- ปุ่ม + คีย์ลัด ----------
  $('next').addEventListener('click', () => cmd('next'));
  $('prev').addEventListener('click', () => cmd('prev'));
  const toggleBlack = () => cmd('blackoutAll', { value: !allBlack() });
  $('black').addEventListener('click', toggleBlack);
  document.addEventListener('keydown', (e) => {
    if (e.target.closest('input, textarea, select') || e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key;
    let used = true;
    if (k === 'ArrowRight' || k === 'PageDown' || k === ' ' || k === 'ArrowDown') cmd('next');
    else if (k === 'ArrowLeft' || k === 'PageUp' || k === 'ArrowUp') cmd('prev');
    else if (k === 'b' || k === 'B' || k === '.') toggleBlack();
    else if (k === 'p' || k === 'P') cmd('media', { op: 'toggle' });
    else used = false;
    if (used) e.preventDefault();
  });
  $('callOk').addEventListener('click', () => { $('call').hidden = true; });

  // ---------- อัปโหลด ----------
  const input = $('fileInput');
  document.querySelectorAll('[data-pick]').forEach((b) => b.addEventListener('click', () => {
    if (DEMO) { toast('เว็บเดโมใช้ไฟล์ตัวอย่างเท่านั้น — ติดตั้งโปรแกรมเพื่ออัปโหลดไฟล์ของคุณ'); return; }
    input.click();
  }));
  input.addEventListener('change', () => { upload(input.files); input.value = ''; });
  function upload(files) {
    files = [...files];
    if (!files.length) return;
    if (DEMO) { toast('เว็บเดโมใช้ไฟล์ตัวอย่างเท่านั้น'); return; }
    const fd = new FormData();
    files.forEach((f) => fd.append('files', f, f.name));
    toast(`กำลังอัปโหลด ${files.length} ไฟล์…`);
    fetch('/api/presentations', { method: 'POST', body: fd }).then(async (r) => {
      if (r.status === 401) { location.href = '/login'; return; }
      const body = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(body.error || r.statusText);
      if (body[0]) { browseId = body[0].id; safeSet('ps.browse', browseId); }
      toast('อัปโหลดแล้ว กำลังแปลงไฟล์…');
      render();
    }).catch((e) => toast('อัปโหลดไม่สำเร็จ: ' + e.message));
  }
  let depth = 0;
  document.addEventListener('dragenter', (e) => { if (e.dataTransfer && [...e.dataTransfer.types].includes('Files')) { depth++; document.body.classList.add('dragging'); } });
  document.addEventListener('dragleave', () => { if (--depth <= 0) { depth = 0; document.body.classList.remove('dragging'); } });
  document.addEventListener('dragover', (e) => e.preventDefault());
  document.addEventListener('drop', (e) => { e.preventDefault(); depth = 0; document.body.classList.remove('dragging'); if (e.dataTransfer) upload(e.dataTransfer.files); });

  // ---------- เซิร์ฟเวอร์ ----------
  if (!DEMO) {
    fetch('/api/info').then((r) => { if (r.status === 401) { location.href = '/login'; throw new Error('auth'); } return r.json(); })
      .then((info) => { outputToken = info.outputToken || ''; chipsSig = ''; render(); }).catch(() => {});
  }
  function connect() {
    ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
    ws.onopen = () => { retry = 0; document.body.classList.remove('conn-off'); ws.send(JSON.stringify({ type: 'hello', role: 'control' })); PSMedia.startClockSync(() => ws); };
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.type === 'library') { library = new Map(msg.items.map((p) => [p.id, p])); screenKey = null; stripKey = ''; nextKey = null; render(); }
      else if (msg.type === 'state') { state = msg.state; render(); }
      else if (msg.type === 'clients') { clients = msg.clients; renderTop(); }
      else if (msg.type === 'time') PSMedia.onTime(msg);
      else if (msg.type === 'call') {
        $('callText').textContent = msg.text || 'ผู้พูดเรียกทีม';
        $('callTime').textContent = `จากรีโมตผู้พูด · ${new Date(msg.at || Date.now()).toLocaleTimeString('th-TH', { hour12: false })}`;
        $('call').hidden = false;
      } else if (msg.type === 'error') toast(msg.error);
    };
    ws.onclose = (e) => {
      document.body.classList.add('conn-off');
      if (e.code === 1008 || e.code === 4001) { location.href = '/login'; return; }
      setTimeout(connect, Math.min(5000, 500 * 2 ** retry++));
    };
  }
  connect();
})();
