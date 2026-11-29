/* Presentation Studio — รีโมตบนมือถือ (/remote?r=…)
 * ผู้พูดเปลี่ยนสไลด์เอง เห็นสไลด์ปัจจุบัน/ถัดไป โน้ต เวลาที่เหลือ สั่งจอดำ และเรียกทีมผู้ควบคุม
 * สั่งได้เฉพาะคำสั่งชุดเล็ก (เซิร์ฟเวอร์ตรวจอีกชั้น)
 */
(() => {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const pad = (n) => String(n).padStart(2, '0');
  const dur = (sec) => { sec = Math.round(Math.abs(sec)); const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60; return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`; };
  const slideUrl = (p, n, kind = 'slide') => `${PSMedia.base}/media/${p.id}/${kind}-${n}${(kind === 'slide' ? p.slideExt : p.thumbExt) || (kind === 'slide' ? '.png' : '.jpg')}${PSMedia.rev(p)}`;
  let library = new Map(), state = null, ws = null, retry = 0;

  function toast(text) {
    const t = $('toast');
    t.textContent = text;
    t.classList.add('on');
    clearTimeout(toast.timer);
    toast.timer = setTimeout(() => t.classList.remove('on'), 2200);
  }
  const buzz = () => { try { navigator.vibrate && navigator.vibrate(12); } catch { /* ignore */ } };
  function cmd(action, extra = {}) {
    if (ws && ws.readyState === 1) { ws.send(JSON.stringify({ type: 'cmd', action, ...extra })); buzz(); }
    else toast('ยังไม่ได้เชื่อมต่อเซิร์ฟเวอร์');
  }
  const allBlack = () => { const o = state ? Object.values(state.outputs) : []; return o.length > 0 && o.every((x) => x.blackout); };

  // ---------- แสดงผล ----------
  let curKey = '', nextKey = '';
  function render() {
    if (!state) return;
    const ref = state.program;
    const res = ref && PSMedia.resolve(library, ref);
    const p = ref && library.get(ref.pid);
    const black = allBlack();
    const onair = $('onair');
    onair.textContent = black ? 'จอดำ' : p ? 'ON AIR' : 'ว่าง';
    onair.className = 'onair' + (black ? ' black' : p ? ' live' : '');

    // สไลด์ปัจจุบัน
    const screen = $('screen');
    screen.classList.toggle('live', !!p && !black);
    screen.classList.toggle('dark', black);
    const key = res ? `${ref.pid}:${ref.slide}:${res.p.rev || 0}` : '';
    if (key !== curKey) {
      curKey = key;
      const keep = [...screen.querySelectorAll('.blackmark, .counter')];
      if (!res) screen.replaceChildren(Object.assign(document.createElement('div'), { className: 'empty', textContent: 'ยังไม่มีสไลด์ออกอากาศ' }), ...keep);
      else if (PSMedia.isLive(res.p)) screen.replaceChildren(Object.assign(document.createElement('div'), { className: 'empty', textContent: `● แสดงสด\n${res.p.name}` }), ...keep);
      else { const img = new Image(); img.alt = ''; img.src = slideUrl(res.p, res.slide); screen.replaceChildren(img, ...keep); }
    }
    const counter = $('counter');
    counter.hidden = !p;
    if (p) counter.textContent = `${ref.slide} / ${p.pages}`;

    // ถัดไป
    let nref = null;
    if (ref && p) {
      if (state.preview && !(state.preview.pid === ref.pid && state.preview.slide === ref.slide)) nref = state.preview;
      else if (ref.slide < p.pages) nref = { pid: ref.pid, slide: ref.slide + 1 };
    }
    const nres = nref && PSMedia.resolve(library, nref);
    const nkey = nres ? `${nref.pid}:${nref.slide}:${nres.p.rev || 0}` : '';
    if (nkey !== nextKey) {
      nextKey = nkey;
      const th = $('nextThumb');
      if (nres && !PSMedia.isLive(nres.p)) { const img = new Image(); img.alt = ''; img.src = slideUrl(nres.p, nres.slide, 'thumb'); th.replaceChildren(img); }
      else th.replaceChildren();
      const np = nref && library.get(nref.pid);
      $('nextText').textContent = !nres ? (p ? 'จบชุดสไลด์' : '—')
        : np && np.playlist ? `คลิป ${nref.slide}: ${nres.p.name}` : np && np.id === ref.pid ? `หน้า ${nref.slide}` : `${np ? np.name : ''} · หน้า ${nref.slide}`;
    }

    // โน้ต
    const text = (res && res.p.notes && res.p.notes[res.slide - 1]) || '';
    const notes = $('notes');
    if (notes.dataset.text !== text) {
      notes.dataset.text = text;
      notes.textContent = text || 'ไม่มีโน้ตสำหรับสไลด์นี้';
      notes.classList.toggle('none', !text);
      notes.parentElement.scrollTop = 0;
    }

    const b = $('black');
    b.setAttribute('aria-pressed', String(black));
    b.lastChild.textContent = black ? 'แสดงกลับ' : 'จอดำ';
    tick();
  }

  // เวลา: ช่วงใน Rundown + สถานะวิดีโอ
  function tick() {
    if (!state) return;
    const rd = state.rundown;
    const i = rd && rd.current ? rd.items.findIndex((x) => x.id === rd.current) : -1;
    const timer = $('timer');
    const p = state.program && library.get(state.program.pid);
    if (i >= 0) {
      const it = rd.items[i];
      const used = Math.max(0, (rd.heldAt ?? PSMedia.serverNow()) - rd.itemStarted);
      const left = it.planned * 1000 - used;
      timer.textContent = !it.planned ? dur(used / 1000) : left >= 0 ? `-${dur(left / 1000)}` : `+${dur(-left / 1000)}`;
      timer.className = 'timer' + (it.planned && left < 0 ? ' over' : it.planned && left <= 120000 ? ' warn' : '');
      $('who').textContent = [it.presenter, it.title || (p && p.name)].filter(Boolean).join(' · ');
    } else {
      timer.textContent = new Date().toLocaleTimeString('th-TH', { hour: '2-digit', minute: '2-digit', hour12: false });
      timer.className = 'timer';
      $('who').textContent = p ? p.name : (rd && rd.title) || 'รีโมต';
    }
    // วิดีโอบนสไลด์นี้
    const ref = state.program;
    const res = ref && PSMedia.resolve(library, ref);
    const v = res && (res.p.videos || []).find((x) => x.slide === res.slide);
    const box = $('video');
    box.classList.toggle('on', !!v);
    if (v) {
      const ps = PSMedia.playStateFor(state, ref.pid, ref.slide, v.id);
      const pos = ps ? PSMedia.position(ps) : 0;
      const total = v.duration || 0;
      const shown = total ? (v.loop ? pos % total : Math.min(pos, total)) : pos;
      const playing = !!(ps && ps.playing);
      $('videoState').replaceChildren(playing ? 'วิดีโอกำลังเล่น ' : 'วิดีโอหยุดอยู่ ', Object.assign(document.createElement('b'), { textContent: total ? `${PSMedia.fmt(shown)} / ${PSMedia.fmt(total)}` : PSMedia.fmt(shown) }));
      const btn = $('videoBtn');
      const want = playing ? 'pause' : 'play';
      if (btn.dataset.mode !== want) {
        btn.dataset.mode = want;
        btn.innerHTML = playing // ไอคอนคงที่ในโค้ด
          ? '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M8 5v14M16 5v14"/></svg>หยุด'
          : '<svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>เล่น';
      }
    }
  }
  setInterval(tick, 500);

  // ---------- ปุ่ม ----------
  $('next').addEventListener('click', () => cmd('next'));
  $('prev').addEventListener('click', () => cmd('prev'));
  $('black').addEventListener('click', () => cmd('blackoutAll', { value: !allBlack() }));
  $('videoBtn').addEventListener('click', () => cmd('media', { op: 'toggle' }));
  const sheet = $('sheet');
  $('call').addEventListener('click', () => sheet.classList.add('on'));
  $('sheetCancel').addEventListener('click', () => sheet.classList.remove('on'));
  sheet.addEventListener('click', (e) => {
    if (e.target === sheet) sheet.classList.remove('on');
    const reason = e.target.closest('[data-call]');
    if (reason) { cmd('callTeam', { text: reason.dataset.call }); sheet.classList.remove('on'); }
  });
  // ปัดซ้าย/ขวาบนภาพสไลด์ = ถัดไป/ก่อนหน้า
  let sx = null;
  $('screen').addEventListener('touchstart', (e) => { sx = e.touches[0].clientX; }, { passive: true });
  $('screen').addEventListener('touchend', (e) => {
    if (sx === null) return;
    const dx = e.changedTouches[0].clientX - sx;
    sx = null;
    if (Math.abs(dx) > 50) cmd(dx < 0 ? 'next' : 'prev');
  });
  // คีย์บอร์ด / รีโมตพรีเซนเตอร์ที่ต่อกับแท็บเล็ต
  document.addEventListener('keydown', (e) => {
    if (['ArrowRight', 'PageDown', ' '].includes(e.key)) { cmd('next'); e.preventDefault(); }
    else if (['ArrowLeft', 'PageUp'].includes(e.key)) { cmd('prev'); e.preventDefault(); }
  });
  // หน้าจอไม่ดับระหว่างพูด
  let lock = null;
  async function keepAwake() { try { if ('wakeLock' in navigator && !lock) { lock = await navigator.wakeLock.request('screen'); lock.addEventListener('release', () => { lock = null; }); } } catch { /* ignore */ } }
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') keepAwake(); });
  document.addEventListener('click', keepAwake, { once: true });

  // ---------- WebSocket ----------
  function connect() {
    ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
    ws.onopen = () => {
      retry = 0;
      $('conn').classList.remove('off');
      ws.send(JSON.stringify({ type: 'hello', role: 'remote' }));
      PSMedia.startClockSync(() => ws);
    };
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.type === 'library') { library = new Map(msg.items.map((p) => [p.id, p])); curKey = nextKey = ''; render(); }
      else if (msg.type === 'state') { state = msg.state; render(); }
      else if (msg.type === 'time') PSMedia.onTime(msg);
      else if (msg.type === 'callSent') {
        toast('แจ้งทีมผู้ควบคุมแล้ว');
        const c = $('call');
        c.classList.add('sent');
        setTimeout(() => c.classList.remove('sent'), 3000);
      } else if (msg.type === 'error') toast(msg.error);
    };
    ws.onclose = () => {
      $('conn').classList.add('off');
      setTimeout(connect, Math.min(5000, 500 * 2 ** retry++));
    };
  }
  connect();
})();
