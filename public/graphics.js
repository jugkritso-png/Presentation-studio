/* Presentation Studio — แท็บกราฟิก: ชื่อผู้พูด (Lower third), โลโก้, นับถอยหลัง, ฉากหลัง และ Playlist วน
 * ค่าทั้งหมดอยู่ที่เซิร์ฟเวอร์ (state.graphics) ส่วนการเลือกว่าจอไหนแสดงอะไรอยู่ที่การ์ดของแต่ละ Output
 */
window.PSGraphics = (() => {
  'use strict';
  const C = () => window.PSControl;
  const $ = (s, el = document) => el.querySelector(s);
  const $$ = (s, el = document) => [...el.querySelectorAll(s)];
  const pane = $('#gfxPane');
  const IMAGE = ['png', 'jpg', 'jpeg', 'webp'];
  const g = () => (C().state() && C().state().graphics) || {};
  const send = (patch) => C().cmd('graphics', patch);
  const pad = (n) => String(n).padStart(2, '0');

  /** จอที่เปิดกราฟิก/แหล่งภาพนี้อยู่ */
  function usedBy(test) {
    const st = C().state();
    if (!st) return [];
    return Object.entries(st.outputs).filter(([, o]) => test(o)).map(([n, o]) => o.label || n);
  }
  function usage(el, names, what) {
    el.textContent = names.length ? `แสดงบน: ${names.join(', ')}` : `ยังไม่มีจอที่เปิด${what} — เปิดที่การ์ดของจอในแผง Outputs`;
    el.classList.toggle('warn', !names.length);
  }

  function setOptions(select, items, value, empty) {
    const sig = JSON.stringify([items, empty]);
    if (select.dataset.sig !== sig) {
      select.dataset.sig = sig;
      select.replaceChildren(new Option(empty, ''), ...items.map(([v, label]) => new Option(label, v)));
    }
    if (document.activeElement !== select) select.value = value || '';
  }
  const syncInput = (el, v) => { if (document.activeElement !== el && el.value !== String(v ?? '')) el.value = v ?? ''; };

  function render() {
    const st = C().state();
    if (!st) return;
    const gr = g();
    const lib = [...C().library().values()].filter((p) => p.status === 'ready');

    // ชื่อผู้พูด
    syncInput($('#l3Name'), gr.l3Name);
    syncInput($('#l3Title'), gr.l3Title);
    syncInput($('#l3Auto'), String(gr.l3Auto ?? 8));
    const on = !!gr.l3On;
    const chip = $('#l3State');
    chip.textContent = on ? 'ON AIR' : 'ซ่อนอยู่';
    chip.className = 'gfx-state' + (on ? ' on' : '');
    const btn = $('#l3Toggle');
    btn.lastChild.textContent = on ? 'ซ่อนชื่อ' : 'แสดงชื่อ';
    btn.classList.toggle('danger', on);
    btn.disabled = !on && !(gr.l3Name || gr.l3Title);
    usage($('#l3Use'), usedBy((o) => (o.gfx || []).includes('l3')), 'ชื่อผู้พูด');
    // รายชื่อจาก Rundown
    const rd = st.rundown || { items: [] };
    const cur = rd.items.find((i) => i.id === rd.current);
    const names = [...new Set(rd.items.map((i) => i.presenter).filter(Boolean))];
    const chips = $('#l3People');
    const sig = JSON.stringify([names, cur && cur.presenter, gr.l3Name]);
    if (chips.dataset.sig !== sig) {
      chips.dataset.sig = sig;
      chips.replaceChildren(...names.map((n) => {
        const b = C().el('button', { type: 'button', class: 'person' + (cur && cur.presenter === n ? ' current' : ''), title: cur && cur.presenter === n ? 'ผู้พูดช่วงปัจจุบัน' : '' }, n);
        b.setAttribute('aria-pressed', String(gr.l3Name === n));
        b.addEventListener('click', () => send({ l3Name: n }));
        return b;
      }));
      $('#l3PeopleRow').hidden = !names.length;
    }

    // โลโก้
    setOptions($('#logoPid'), lib.filter((p) => IMAGE.includes(p.type)).map((p) => [p.id, p.name]), gr.logoPid, '— เลือกภาพโลโก้จากคลัง —');
    syncInput($('#logoOpacity'), gr.logoOpacity ?? 90);
    $('#logoOpacityOut').textContent = `${gr.logoOpacity ?? 90}%`;
    syncInput($('#logoSize'), gr.logoSize ?? 10);
    $('#logoSizeOut').textContent = `${gr.logoSize ?? 10}%`;
    for (const b of $$('#logoPos button')) b.setAttribute('aria-pressed', String(b.dataset.pos === (gr.logoPos || 'tr')));
    $('#logoEmpty').hidden = lib.some((p) => IMAGE.includes(p.type));
    usage($('#logoUse'), usedBy((o) => (o.gfx || []).includes('logo')), 'โลโก้');

    // นับถอยหลัง
    syncInput($('#countTo'), gr.countTo);
    syncInput($('#countLabel'), gr.countLabel);
    usage($('#countUse'), usedBy((o) => (o.gfx || []).includes('count')), 'นับถอยหลัง');

    // แหล่งภาพเสริม
    setOptions($('#bgPid'), lib.filter((p) => !p.playlist && !PSMedia.isLive(p)).map((p) => [p.id, p.name]), gr.bg && gr.bg.pid, '— ไม่มีฉากหลัง —');
    const bgItem = gr.bg && C().library().get(gr.bg.pid);
    const bgSlide = $('#bgSlide');
    bgSlide.hidden = !(bgItem && bgItem.pages > 1);
    if (bgItem) { bgSlide.max = bgItem.pages; syncInput(bgSlide, gr.bg.slide); }
    usage($('#bgUse'), usedBy((o) => o.source === 'bg'), 'ฉากหลัง');
    setOptions($('#loopPid'), lib.filter((p) => p.playlist).map((p) => [p.id, `${p.name} (${p.pages} คลิป)`]), gr.loopPid, '— ไม่มี Playlist วน —');
    usage($('#loopUse'), usedBy((o) => o.source === 'loop'), 'Playlist วน');
    tick();
  }

  function tick() {
    const gr = g();
    const out = $('#countPreview');
    if (!/^\d\d:\d\d$/.test(gr.countTo || '')) { out.textContent = 'ไม่ได้ตั้งเวลา'; return; }
    const now = new Date(PSMedia.serverNow());
    const t = new Date(now);
    t.setHours(+gr.countTo.slice(0, 2), +gr.countTo.slice(3), 0, 0);
    const left = Math.ceil((t - now) / 1000);
    if (left <= 0) { out.textContent = 'ถึงเวลาแล้ว (ซ่อนจากจอ)'; return; }
    const h = Math.floor(left / 3600), m = Math.floor((left % 3600) / 60), s = left % 60;
    out.textContent = `อีก ${h ? `${h}:${pad(m)}` : m}:${pad(s)}`;
  }
  setInterval(() => { if (pane.offsetParent) tick(); }, 500);

  // ---------- คำสั่ง ----------
  const commit = (el, key, map = (v) => v) => {
    el.addEventListener('change', () => send({ [key]: map(el.value) }));
    if (el.tagName === 'INPUT' && el.type === 'text') el.addEventListener('keydown', (e) => { if (e.key === 'Enter') el.blur(); });
  };
  commit($('#l3Name'), 'l3Name');
  commit($('#l3Title'), 'l3Title');
  commit($('#l3Auto'), 'l3Auto', Number);
  commit($('#logoPid'), 'logoPid', (v) => v || null);
  $('#logoOpacity').addEventListener('input', (e) => send({ logoOpacity: Number(e.target.value) }));
  $('#logoSize').addEventListener('input', (e) => send({ logoSize: Number(e.target.value) }));
  $$('#logoPos button').forEach((b) => b.addEventListener('click', () => send({ logoPos: b.dataset.pos })));
  commit($('#countTo'), 'countTo');
  commit($('#countLabel'), 'countLabel');
  $('#countClear').addEventListener('click', () => send({ countTo: '' }));
  $('#bgPid').addEventListener('change', (e) => send({ bg: e.target.value ? { pid: e.target.value, slide: 1 } : null }));
  $('#bgSlide').addEventListener('change', (e) => { const gr = g(); if (gr.bg) send({ bg: { pid: gr.bg.pid, slide: Number(e.target.value) || 1 } }); });
  commit($('#loopPid'), 'loopPid', (v) => v || null);

  /** แสดง/ซ่อนชื่อผู้พูด (ปุ่มหรือคีย์ L) — ถ้ายังพิมพ์ค้างในช่อง ส่งค่าไปพร้อมกัน */
  function toggleL3() {
    const name = $('#l3Name'), title = $('#l3Title');
    const gr = g();
    if (!gr.l3On && (name.value.trim() !== (gr.l3Name || '') || title.value.trim() !== (gr.l3Title || ''))) {
      send({ l3Name: name.value, l3Title: title.value });
    }
    C().cmd('lowerThird', { show: !gr.l3On });
  }
  $('#l3Toggle').addEventListener('click', toggleL3);

  function open() {
    if (window.PSRundown) PSRundown.setTab('graphics');
    C().setView('control');
    $('.slides-panel').scrollIntoView({ block: 'start', behavior: 'smooth' });
  }

  return { render, toggleL3, open };
})();
