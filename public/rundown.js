/* Presentation Studio — ลำดับรายการ (Rundown)
 * แท็บ Rundown ในแผงสไลด์ + แถบช่วงที่ออกอากาศใต้ปุ่ม TAKE
 * ข้อมูลอยู่ที่เซิร์ฟเวอร์ (state.rundown) ทุกหน้าควบคุมเห็นตรงกัน
 */
window.PSRundown = (() => {
  'use strict';
  const C = () => window.PSControl;
  const $ = (s, el = document) => el.querySelector(s);
  const svg = (d, size = 16) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const ICON = {
    go: svg('<path d="M6 4l13 8-13 8z" fill="currentColor"/>', 14),
    up: svg('<path d="M6 15l6-6 6 6"/>'),
    down: svg('<path d="M6 9l6 6 6-6"/>'),
    del: svg('<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>'),
    hold: svg('<path d="M8 5v14M16 5v14"/>'),
    resume: svg('<path d="M7 5l12 7-12 7z"/>'),
    talk: svg('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>'),
    slides: svg('<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>'),
    video: svg('<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M10 9l5 3-5 3z"/>'),
    playlist: svg('<path d="M3 6h12M3 12h12M3 18h8M17 14l5 3-5 3z"/>'),
    live: svg('<circle cx="12" cy="12" r="3"/><path d="M6.3 6.3a8 8 0 0 0 0 11.4M17.7 6.3a8 8 0 0 1 0 11.4"/>'),
  };

  const rd = () => (C().state() && C().state().rundown) || { items: [], actuals: {} };
  const now = () => PSMedia.serverNow();
  const pad = (n) => String(n).padStart(2, '0');
  /** วินาที → m:ss หรือ h:mm:ss */
  function dur(sec) {
    sec = Math.round(Math.abs(sec));
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
    return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
  }
  /** "5", "5:30", "1:05:00" → วินาที */
  function parseDur(text) {
    const parts = String(text).trim().split(':').map((x) => Number(x));
    if (!parts.length || parts.some((x) => !Number.isFinite(x) || x < 0)) return null;
    if (parts.length === 1) return Math.round(parts[0] * 60); // ตัวเลขเดียว = นาที
    return Math.round(parts.reduce((acc, x) => acc * 60 + x, 0));
  }
  const clock = (ms) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };

  function kindOf(item) {
    const p = item.pid && C().library().get(item.pid);
    if (!p) return 'talk';
    if (p.playlist) return 'playlist';
    if (PSMedia.isLive(p)) return 'live';
    if (p.type === 'video' || (p.pages === 1 && (p.videos || []).length)) return 'video';
    return 'slides';
  }
  const KIND_LABEL = { talk: 'ช่วงพูด ไม่มีสื่อ', slides: 'สไลด์', video: 'วิดีโอ', playlist: 'Playlist', live: 'แสดงสด' };

  /** ms ที่ช่วงปัจจุบันใช้ไปแล้ว (ไม่นับช่วงพัก) */
  const elapsedMs = (r) => Math.max(0, (r.heldAt ?? now()) - r.itemStarted);
  const curIndex = (r) => (r.current ? r.items.findIndex((i) => i.id === r.current) : -1);

  /** เวลาจบตามแผน / คาดว่าจบ */
  function forecast(r) {
    const total = r.items.reduce((a, i) => a + i.planned, 0) * 1000;
    let start = null;
    if (r.startTime) {
      const [h, m] = r.startTime.split(':').map(Number);
      const d = new Date(now());
      d.setHours(h, m, 0, 0);
      start = d.getTime();
    } else if (r.showStarted != null) start = r.showStarted;
    const planned = start == null ? null : start + total;
    const ci = curIndex(r);
    let projected = null;
    if (ci >= 0) {
      const cur = r.items[ci];
      const rest = r.items.slice(ci + 1).reduce((a, i) => a + i.planned, 0) * 1000;
      projected = now() + Math.max(0, cur.planned * 1000 - elapsedMs(r)) + rest;
    }
    return { start, planned, projected, total };
  }

  // ---------- คำสั่ง ----------
  const send = (patch) => C().cmd('rundownUpdate', patch);
  const plain = (i) => ({ id: i.id, title: i.title, pid: i.pid, slide: i.slide, presenter: i.presenter, planned: i.planned });
  const items = () => rd().items.map(plain);
  function setItem(id, patch) { send({ items: items().map((i) => (i.id === id ? { ...i, ...patch } : i)) }); }
  function move(id, d) {
    const list = items();
    const i = list.findIndex((x) => x.id === id), j = i + d;
    if (i < 0 || j < 0 || j >= list.length) return;
    [list[i], list[j]] = [list[j], list[i]];
    send({ items: list });
  }
  function remove(id) { send({ items: items().filter((i) => i.id !== id) }); }
  function add(pid) {
    const p = pid && C().library().get(pid);
    const it = { title: p ? p.name : 'ช่วงใหม่', pid: p ? p.id : null, slide: 1, presenter: '', planned: p && p.pages === 1 && p.videos && p.videos[0] && p.videos[0].duration ? Math.ceil(p.videos[0].duration) : 300 };
    send({ items: [...items(), it] });
  }
  const go = (id) => C().cmd('rundownGo', id ? { id } : {});
  const hold = () => C().cmd('rundownHold');

  // ---------- แท็บ สไลด์ / Rundown ----------
  let tab = 'slides';
  try { const t = localStorage.getItem('ps.tab'); if (t === 'rundown' || t === 'graphics') tab = t; } catch { /* ignore */ }
  function setTab(t) {
    tab = t;
    try { localStorage.setItem('ps.tab', t); } catch { /* ignore */ }
    document.querySelectorAll('#panelTabs button').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.tab === t)));
    const panel = $('.slides-panel');
    panel.dataset.tab = t;
    render();
    if (t === 'graphics' && window.PSGraphics) PSGraphics.render();
  }
  document.querySelectorAll('#panelTabs button').forEach((b) => b.addEventListener('click', () => setTab(b.dataset.tab)));

  // ---------- ตัวแก้ไข ----------
  const pane = $('#rundownPane');
  const list = $('#rdList');
  let listSig = '';

  function input(cls, value, attrs, onCommit) {
    const x = C().el('input', { class: cls, value, ...attrs });
    x.addEventListener('change', () => onCommit(x.value, x));
    x.addEventListener('keydown', (e) => { if (e.key === 'Enter') x.blur(); });
    return x;
  }

  function mediaSelect(item) {
    const s = C().el('select', { class: 'rd-media', 'aria-label': 'สื่อของช่วงนี้' });
    s.append(C().el('option', { value: '' }, '— ไม่มีสื่อ (ช่วงพูด) —'));
    for (const p of C().library().values()) {
      if (p.status !== 'ready') continue;
      const o = C().el('option', { value: p.id }, p.playlist ? `▤ ${p.name}` : p.name);
      if (p.id === item.pid) o.selected = true;
      s.append(o);
    }
    s.addEventListener('change', () => {
      const p = C().library().get(s.value);
      const patch = { pid: s.value || null, slide: 1 };
      if (p && (!item.title || item.title === 'ช่วงใหม่')) patch.title = p.name;
      setItem(item.id, patch);
    });
    return s;
  }

  function buildRow(item, idx, r) {
    const el = C().el;
    const kind = kindOf(item);
    const p = item.pid && C().library().get(item.pid);
    const row = el('li', { class: 'rd-row', 'data-id': item.id });
    const ic = el('span', { class: 'rd-kind', title: KIND_LABEL[kind] });
    ic.innerHTML = ICON[kind]; // ไอคอนคงที่ในโค้ด
    const num = el('span', { class: 'rd-num' }, String(idx + 1));
    const goBtn = el('button', { class: 'rd-go', type: 'button', title: 'GO ช่วงนี้', 'aria-label': `GO ช่วงที่ ${idx + 1}`, onclick: () => go(item.id) });
    goBtn.innerHTML = ICON.go;

    const title = input('rd-title', item.title, { maxlength: 200, placeholder: 'ชื่อช่วง', 'aria-label': 'ชื่อช่วง' }, (v) => setItem(item.id, { title: v }));
    const presenter = input('rd-presenter', item.presenter, { maxlength: 100, placeholder: 'ผู้พูด', 'aria-label': 'ผู้พูด' }, (v) => setItem(item.id, { presenter: v }));
    const planned = input('rd-planned', dur(item.planned), { inputmode: 'numeric', 'aria-label': 'เวลาตามแผน (นาที:วินาที)', title: 'เวลาตามแผน เช่น 5 = 5 นาที, 1:30' }, (v, x) => {
      const sec = parseDur(v);
      if (sec === null) { x.value = dur(item.planned); return; }
      setItem(item.id, { planned: sec });
    });
    const media = el('div', { class: 'rd-mediabox' }, mediaSelect(item));
    if (p && !p.playlist && p.pages > 1) {
      media.append(input('rd-slide', String(item.slide), { type: 'number', min: 1, max: p.pages, 'aria-label': 'เริ่มที่หน้า', title: 'เริ่มที่หน้า' }, (v) => setItem(item.id, { slide: Math.max(1, Math.min(p.pages, Math.round(Number(v)) || 1)) })));
    }
    const status = el('span', { class: 'rd-status' });
    const time = el('span', { class: 'rd-time' });
    const tools = el('div', { class: 'rd-tools' },
      C().iconBtn('rd-up', 'เลื่อนขึ้น', ICON.up, () => move(item.id, -1)),
      C().iconBtn('rd-down', 'เลื่อนลง', ICON.down, () => move(item.id, 1)),
      C().iconBtn('rd-del', 'ลบช่วงนี้', ICON.del, () => remove(item.id)));
    tools.children[0].disabled = idx === 0;
    tools.children[1].disabled = idx === r.items.length - 1;
    row.append(
      el('div', { class: 'rd-lead' }, goBtn, num, ic),
      el('div', { class: 'rd-main' }, el('div', { class: 'rd-line' }, title, status), el('div', { class: 'rd-line sub' }, presenter, media)),
      el('div', { class: 'rd-side' }, planned, time),
      tools);
    return row;
  }

  function renderList(r) {
    const libSig = [...C().library().values()].map((p) => `${p.id}:${p.status}:${p.name}:${p.pages}`).join('|');
    const sig = JSON.stringify([r.items, libSig]);
    // กำลังพิมพ์อยู่: ไม่สร้างแถวใหม่จนกว่าจะออกจากช่อง (กันข้อความหาย)
    if (sig === listSig || pane.contains(document.activeElement) && document.activeElement.matches('input, select')) return;
    listSig = sig;
    list.replaceChildren(...r.items.map((it, i) => buildRow(it, i, r)));
    $('#rdEmpty').hidden = r.items.length > 0;
  }

  function renderHead(r) {
    const t = $('#rdTitle'), st = $('#rdStart');
    if (document.activeElement !== t) t.value = r.title || '';
    if (document.activeElement !== st) st.value = r.startTime || '';
    $('#rdReset').disabled = !r.current && !Object.keys(r.actuals || {}).length;
    const p = C().browseId() && C().library().get(C().browseId());
    const addSel = $('#rdAddSel');
    addSel.disabled = !(p && p.status === 'ready');
    addSel.title = addSel.disabled ? 'เลือกงานในคลังก่อน' : `เพิ่ม “${p.name}” เป็นช่วงใหม่`;
  }

  // ---------- อัปเดตทุก 250ms: เวลา สถานะ แถบออกอากาศ ----------
  function tick() {
    const st = C().state();
    if (!st) return;
    const r = rd();
    const ci = curIndex(r);
    const el_ = elapsedMs(r);
    // แถวในรายการ
    for (const row of list.children) {
      const id = row.dataset.id;
      const i = r.items.findIndex((x) => x.id === id);
      const it = r.items[i];
      if (!it) continue;
      const done = r.actuals[id] != null && i !== ci;
      const state = i === ci ? 'onair' : done ? 'done' : ci >= 0 && i === ci + 1 ? 'next' : '';
      row.className = 'rd-row' + (state ? ' ' + state : '') + (i === ci && r.heldAt != null ? ' held' : '');
      const status = $('.rd-status', row);
      const label = state === 'onair' ? (r.heldAt != null ? 'พักอยู่' : 'ON AIR') : state === 'done' ? 'จบแล้ว' : state === 'next' ? 'ถัดไป' : '';
      if (status.textContent !== label) status.textContent = label;
      const time = $('.rd-time', row);
      let txt = '', cls = 'rd-time';
      if (i === ci) {
        const left = it.planned * 1000 - el_;
        txt = left >= 0 ? `เหลือ ${dur(left / 1000)}` : `เกิน +${dur(-left / 1000)}`;
        cls += left < 0 ? ' over' : left <= 120000 && it.planned ? ' warn' : '';
      } else if (done) {
        const diff = r.actuals[id] / 1000 - it.planned;
        txt = `ใช้ ${dur(r.actuals[id] / 1000)}`;
        cls += diff > 5 ? ' over' : '';
      }
      if (time.textContent !== txt) time.textContent = txt;
      time.className = cls;
    }
    // สรุปเวลาทั้งงาน
    const f = forecast(r);
    const sum = $('#rdSummary');
    const parts = [`รวม ${dur(f.total / 1000)}`];
    if (f.planned != null) parts.push(`จบตามแผน ${clock(f.planned)}`);
    let diffCls = '';
    if (f.projected != null) {
      let s = `คาดว่าจบ ${clock(f.projected)}`;
      if (f.planned != null) {
        const d = Math.round((f.projected - f.planned) / 1000);
        if (Math.abs(d) >= 30) { s += ` (${d > 0 ? '+' : '−'}${dur(d)})`; diffCls = d > 0 ? 'late' : 'early'; }
      }
      parts.push(s);
    }
    const sumTxt = parts.join(' · ');
    if (sum.textContent !== sumTxt) sum.textContent = sumTxt;
    sum.className = 'rd-summary ' + diffCls;
    renderBar(r, ci, el_);
  }

  // แถบใต้ปุ่ม TAKE
  const bar = $('#rdBar');
  function renderBar(r, ci, el_) {
    bar.hidden = !r.items.length;
    if (!r.items.length) return;
    const cur = r.items[ci];
    const next = r.items[ci + 1];
    $('#rdBarNow').textContent = cur ? cur.title || `ช่วงที่ ${ci + 1}` : 'ยังไม่เริ่ม';
    $('#rdBarWho').textContent = cur ? cur.presenter : r.title || `${r.items.length} ช่วง`;
    const timer = $('#rdBarTimer');
    if (cur) {
      const left = cur.planned * 1000 - el_;
      timer.textContent = left >= 0 ? dur(left / 1000) : `+${dur(-left / 1000)}`;
      timer.className = 'rd-timer' + (left < 0 ? ' over' : left <= 120000 && cur.planned ? ' warn' : '') + (r.heldAt != null ? ' held' : '');
    } else {
      timer.textContent = '--:--';
      timer.className = 'rd-timer idle';
    }
    const nx = ci < 0 ? r.items[0] : next;
    $('#rdBarNext').textContent = nx ? `ถัดไป: ${nx.title || 'ช่วงถัดไป'}${nx.planned ? ` · ${dur(nx.planned)}` : ''}` : 'ช่วงสุดท้าย';
    $('#rdGo').disabled = !nx;
    const h = $('#rdHold');
    h.disabled = !cur;
    const held = r.heldAt != null;
    h.setAttribute('aria-pressed', String(held));
    h.title = held ? 'ต่อเวลา (H)' : 'พักเวลา (H)';
    const sig = held ? 'resume' : 'hold';
    if (h.dataset.icon !== sig) { h.dataset.icon = sig; h.innerHTML = ICON[sig]; }
    $('#rdBarDot').className = 'rd-dot' + (cur ? held ? ' held' : ' live' : '');
  }

  function render() {
    const st = C().state();
    if (!st) return;
    const r = rd();
    if (tab === 'rundown') { renderList(r); renderHead(r); }
    tick();
  }

  // ---------- ปุ่มต่าง ๆ ----------
  $('#rdGo').addEventListener('click', () => go());
  $('#rdHold').addEventListener('click', hold);
  $('#rdBarNow').closest('.rd-bar-info').addEventListener('click', () => setTab('rundown'));
  $('#rdAddBlank').addEventListener('click', () => add(null));
  $('#rdAddSel').addEventListener('click', () => add(C().browseId()));
  $('#rdReset').addEventListener('click', () => { if (confirm('เริ่มนับเวลาใหม่ทั้งงาน? (รายการยังอยู่)')) C().cmd('rundownReset'); });
  $('#rdTitle').addEventListener('change', (e) => send({ title: e.target.value }));
  $('#rdStart').addEventListener('change', (e) => send({ startTime: e.target.value }));
  pane.addEventListener('focusout', () => setTimeout(() => { if (!pane.contains(document.activeElement)) { listSig = ''; render(); } }, 0));
  setInterval(tick, 250);
  setTab(tab);

  return { render, go: () => go(), hold, setTab };
})();
