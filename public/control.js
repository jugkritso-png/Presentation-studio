/* Presentation Studio — หน้าควบคุม */
(() => {
  'use strict';
  const $ = (s, el = document) => el.querySelector(s);
  const $$ = (s, el = document) => [...el.querySelectorAll(s)];

  const toLogin = () => { location.href = '/login'; };

  let library = new Map();
  let state = null;
  let clients = [];
  let browseId = safeGet('ps.browse') || null;
  const outputCards = new Map();

  function safeGet(k) { try { return localStorage.getItem(k); } catch { return null; } }
  function safeSet(k, v) { try { localStorage.setItem(k, v); } catch { /* ignore */ } }

  // ---------- Helpers ----------
  const slideUrl = (p, n) => (PSMedia.isLive(p) ? '' : `${PSMedia.base}/media/${p.id}/slide-${n}${p.slideExt || '.png'}${PSMedia.rev(p)}`);
  const thumbUrl = (p, n) => (PSMedia.isLive(p) ? '' : `${PSMedia.base}/media/${p.id}/thumb-${n}${p.thumbExt || '.jpg'}${PSMedia.rev(p)}`);
  const liveLabel = (p) => `● แสดงสด · ${p.link.source}`;
  const refLabel = (ref) => {
    const p = ref && library.get(ref.pid);
    if (!p) return '—';
    if (p.playlist) {
      const r = PSMedia.resolve(library, ref);
      return `${p.name} · คลิป ${ref.slide}/${p.pages}${r ? ' · ' + r.p.name : ''}`;
    }
    return `${p.name} · ${ref.slide}/${p.pages}`;
  };
  // ภาพของหน้าใดก็ได้ (รวมหน้าใน Playlist)
  const refSlideUrl = (ref) => { const r = PSMedia.resolve(library, ref); return r ? slideUrl(r.p, r.slide) : ''; };
  const refThumbUrl = (ref) => { const r = PSMedia.resolve(library, ref); return r ? thumbUrl(r.p, r.slide) : ''; };
  const playlistBlack = () => !!(state && state.playlist && state.playlist.black && state.program && state.playlist.pid === state.program.pid);
  const sameRef = (a, b) => a && b && a.pid === b.pid && a.slide === b.slide;
  const fmtSize = (b) => b > 1e6 ? (b / 1e6).toFixed(1) + ' MB' : Math.round(b / 1e3) + ' KB';
  function toast(text) {
    const t = document.createElement('div');
    t.className = 'toast'; t.textContent = text;
    document.body.append(t);
    setTimeout(() => t.remove(), 2200);
  }
  function el(tag, props = {}, ...children) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === 'class') e.className = v;
      else if (k === 'style') e.setAttribute('style', v);
      else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
      else if (k.includes('-') || k === 'role') e.setAttribute(k, v);
      else e[k] = v;
    }
    e.append(...children.filter((c) => c != null));
    return e;
  }

  // ---------- WebSocket ----------
  let ws, retry = 0;
  const conn = $('#conn'), connText = $('#connText');
  function connect() {
    ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
    ws.onopen = () => {
      retry = 0;
      conn.className = 'conn ok'; connText.textContent = 'เชื่อมต่อแล้ว';
      ws.send(JSON.stringify({ type: 'hello', role: 'control' }));
      PSMedia.startClockSync(() => ws);
    };
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      switch (msg.type) {
        case 'welcome':
          if (!msg.authed) toLogin();
          break;
        case 'library': library = new Map(msg.items.map((p) => [p.id, p])); renderLibrary(); renderThumbs(); renderMonitors(); renderOutputs(); renderMedia(); if (window.PSRundown) PSRundown.render(); if (window.PSGraphics) PSGraphics.render(); break;
        case 'time': PSMedia.onTime(msg); break;
        case 'state': state = msg.state; renderAll(); if (window.PSRundown) PSRundown.render(); if (window.PSGraphics) PSGraphics.render(); break;
        case 'clients': clients = msg.clients; renderOutputs(); break;
        case 'call': showCall(msg); break;
        case 'error': toast(msg.error); break;
      }
    };
    ws.onclose = () => {
      conn.className = 'conn bad'; connText.textContent = 'ขาดการเชื่อมต่อ — กำลังเชื่อมต่อใหม่…';
      // session หมดอายุ → กลับไปหน้าเข้าสู่ระบบ
      fetch('/api/info').then((r) => { if (r.status === 401) toLogin(); }).catch(() => {});
      setTimeout(connect, Math.min(5000, 500 * 2 ** retry++));
    };
  }
  function cmd(action, extra = {}) {
    if (ws && ws.readyState === 1) ws.send(JSON.stringify({ type: 'cmd', action, ...extra }));
    else toast('ยังไม่ได้เชื่อมต่อเซิร์ฟเวอร์');
  }

  // ---------- แตะ/คลิกสไลด์: ครั้งเดียว = เตรียม (Preview), สองครั้งติดกัน = ออกอากาศ ----------
  // ใช้ได้ทั้งเมาส์และนิ้ว (มือถือไม่มี dblclick ที่เชื่อถือได้)
  let lastTap = { key: '', t: 0 };
  function pickSlide(pid, n) {
    const key = `${pid}:${n}`, t = Date.now();
    const second = lastTap.key === key && t - lastTap.t < 450;
    lastTap = second ? { key: '', t: 0 } : { key, t };
    cmd($('#directMode').checked || second ? 'goto' : 'cue', { pid, slide: n });
  }

  // ---------- มุมมองบนมือถือ: คลัง / ควบคุม / จอ ----------
  const phoneMq = matchMedia('(max-width: 760px), (max-height: 500px) and (pointer: coarse)');
  const isPhone = () => phoneMq.matches;
  function setView(v) {
    document.body.dataset.view = v;
    $$('.tabbar button').forEach((b) => {
      if (b.dataset.view === v) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
    });
    safeSet('ps.view', v);
    if (isPhone()) window.scrollTo({ top: 0 });
  }
  $$('.tabbar button').forEach((b) => b.addEventListener('click', () => setView(b.dataset.view)));
  setView(safeGet('ps.view') || 'control');
  if (matchMedia('(hover: none)').matches) {
    const h = document.getElementById('thumbHint');
    if (h) h.textContent = 'แตะ = เตรียม (Preview) · แตะสองครั้ง = ออกอากาศ';
  }

  // ---------- Render ----------
  function renderAll() {
    renderMonitors();
    renderThumbs();
    renderLibrary();
    renderOutputs();
    renderMedia();
    $('#btnVideoFirst').setAttribute('aria-pressed', String(!!(state && state.settings && state.settings.nextPlaysVideo)));
    const allBlack = state && Object.values(state.outputs).length && Object.values(state.outputs).every((o) => o.blackout);
    $('#btnBlackAll').classList.toggle('on', !!allBlack);
  }

  function setScreen(screen, img, ref) {
    const r = PSMedia.resolve(library, ref);
    const empty = $('.empty', screen);
    if (!empty.dataset.text) empty.dataset.text = empty.textContent;
    empty.textContent = r && PSMedia.isLive(r.p) ? liveLabel(r.p) : empty.dataset.text;
    const src = refSlideUrl(ref);
    if (src) {
      if (img.getAttribute('src') !== src) img.src = src;
      screen.classList.add('has');
    } else {
      screen.classList.remove('has');
      img.removeAttribute('src');
    }
  }

  function renderMonitors() {
    if (!state) return;
    setScreen($('#pvImg').parentElement, $('#pvImg'), state.preview);
    setScreen($('#pgmImg').parentElement, $('#pgmImg'), state.program);
    $('#pvInfo').textContent = refLabel(state.preview);
    $('#pgmInfo').textContent = refLabel(state.program) + (playlistBlack() ? ' · ตัดดำ (กดถัดไป)' : '');
    const p = state.program && library.get(state.program.pid);
    $('#btnPrev').disabled = !p || state.program.slide <= 1;
    $('#btnFirst').disabled = !p;
    $('#btnLast').disabled = !p;
    $('#btnNext').disabled = !(p ? state.program.slide < p.pages : state.preview);
    $('#btnTake').disabled = !state.preview;
    updatePgmVideos();
  }

  // ---------- วิดีโอบนจอ Program (ปิดเสียง ซิงก์กับทุกจอ) ----------
  let pgm = { key: '', videos: [], ref: null };
  function fitPgmBox() {
    const screen = $('#pgmScreen'), img = $('#pgmImg');
    const p = pgm.res && pgm.res.p;
    const aspect = (p && p.width && p.height) ? p.width / p.height : (img.naturalWidth / img.naturalHeight) || 16 / 9;
    PSMedia.fitBox($('#pgmBox'), screen.clientWidth, screen.clientHeight, aspect, 'contain');
  }
  function updatePgmVideos() {
    const ref = state && state.program;
    const r = PSMedia.resolve(library, ref);
    const sig = r ? `${ref.pid}:${ref.slide}:${r.p.id}:${(r.p.videos || []).length}` : '';
    if (sig === pgm.key) return;
    PSMedia.stop(pgm.videos);
    $('#pgmBox').replaceChildren();
    pgm = { key: sig, ref, res: r, videos: r ? PSMedia.buildVideos($('#pgmBox'), r.p, r.slide) : [] };
    fitPgmBox();
  }
  new ResizeObserver(fitPgmBox).observe($('#pgmScreen'));
  $('#pgmImg').addEventListener('load', fitPgmBox);

  // ---------- แผงควบคุมวิดีโอ ----------
  const ICON = {
    play: '<svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>',
    pause: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M8 5v14M16 5v14"/></svg>',
    restart: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 5v14"/><path d="M19 5L9 12l10 7z"/></svg>',
    auto: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 2L4 14h8l-1 8 9-12h-8z"/></svg>',
    loop: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M17 2l4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3"/></svg>',
    sound: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 5L6 9H2v6h4l5 4z"/><path d="M15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"/></svg>',
    mute: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11 5L6 9H2v6h4l5 4z"/><path d="M22 9l-6 6M16 9l6 6"/></svg>',
  };
  function iconBtn(cls, label, icon, onclick) {
    const b = el('button', { class: 'ibtn ' + cls, title: label, type: 'button', onclick });
    b.setAttribute('aria-label', label);
    b.innerHTML = icon; // ไอคอนเป็นค่าคงที่ในโค้ด ไม่ใช่ข้อมูลจากผู้ใช้
    return b;
  }
  let mediaSig = '';
  const mediaRows = new Map();
  function durationOf(v) {
    if (v.duration) return v.duration;
    const vel = pgm.videos.find((e) => e._info.id === v.id);
    return vel && isFinite(vel.duration) ? vel.duration : 0;
  }
  function renderMedia() {
    const panel = $('#mediaPanel');
    const ref = state && state.program;
    const r = PSMedia.resolve(library, ref);
    const p = r && r.p;
    const vids = r ? PSMedia.videosOn(r.p, r.slide) : [];
    const pl = ref && library.get(ref.pid);
    const isPlaylist = !!(pl && pl.playlist);
    panel.hidden = !vids.length && !isPlaylist;
    if (panel.hidden) { mediaSig = ''; mediaRows.clear(); return; }
    const sig = JSON.stringify([ref.pid, ref.slide, p && p.id, vids]);
    if (sig !== mediaSig) {
      mediaSig = sig;
      mediaRows.clear();
      $('#mediaTitle').textContent = isPlaylist ? `Playlist · ${pl.name} · คลิป ${ref.slide}/${pl.pages}` : `วิดีโอ · สไลด์ ${ref.slide}`;
      if (!vids.length) $('#mediaRows').replaceChildren(el('div', { class: 'hint', style: 'padding:4px 2px' }, `ภาพนิ่ง · แสดง ${pl.playlist.imageSeconds || 10} วินาที`));
      else $('#mediaRows').replaceChildren(...vids.map((v) => {
        const prop = (k) => () => cmd('videoProps', { pid: p.id, vid: v.id, [k]: !v[k] }); // แก้ที่รายการต้นทาง
        const playBtn = iconBtn('play', 'เล่น/หยุด', ICON.play, () => cmd('media', { op: 'toggle', vid: v.id }));
        const fill = el('i');
        const track = el('div', { class: 'mtrack', title: 'คลิกเพื่อเลื่อนตำแหน่ง', onclick: (e) => {
          const d = durationOf(v);
          if (!d) return;
          const r = track.getBoundingClientRect();
          cmd('media', { op: 'seek', vid: v.id, pos: Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * d });
        } }, fill);
        const cur = el('b'), total = el('span');
        const stateTag = el('span', { class: 'mstate' });
        const muteBtn = iconBtn(v.muted ? 'on' : '', v.muted ? 'วิดีโอนี้ปิดเสียง' : 'วิดีโอนี้มีเสียง', v.muted ? ICON.mute : ICON.sound, prop('muted'));
        mediaRows.set(v.id, { v, playBtn, fill, cur, total, stateTag });
        return el('div', { class: 'mrow' },
          el('div', { class: 'mname' }, el('b', { title: v.name }, v.name), stateTag),
          iconBtn('', 'เริ่มใหม่', ICON.restart, () => cmd('media', { op: 'restart', vid: v.id })),
          playBtn,
          el('div', { class: 'mbar' }, track, el('div', { class: 'mtime' }, cur, total)),
          iconBtn(v.autoplay ? 'on' : '', 'เล่นอัตโนมัติเมื่อสไลด์ขึ้นจอ', ICON.auto, prop('autoplay')),
          iconBtn(v.loop ? 'on' : '', 'วนซ้ำ', ICON.loop, prop('loop')),
          muteBtn);
      }));
    }
    tickMedia();
  }
  // เวลาที่เหลือของ Playlist (คลิปปัจจุบัน + คลิปที่เหลือ เมื่อไม่สุ่ม)
  function playlistRemaining() {
    const ref = state && state.program;
    const pl = ref && library.get(ref.pid);
    if (!pl || !pl.playlist) return null;
    const def = pl.playlist;
    let total = 0;
    for (let i = ref.slide; i < def.items.length; i++) {
      const src = library.get(def.items[i].pid);
      if (src) total += PSMedia.itemDuration(src, def);
    }
    const r = PSMedia.resolve(library, ref);
    const v = r && (r.p.videos || []).find((x) => x.slide === 1);
    let cur = 0;
    if (v) {
      const ps = PSMedia.playStateFor(state, ref.pid, ref.slide, v.id);
      const d = durationOf(v);
      cur = d ? Math.max(0, d - Math.min(d, ps ? PSMedia.position(ps) : 0)) : 0;
    } else if (state.playlist) {
      cur = Math.max(0, (def.imageSeconds || 10) - (PSMedia.serverNow() - state.playlist.itemStarted) / 1000);
    }
    const nextItem = def.shuffle ? null : (def.items[ref.slide] || (def.loop ? def.items[0] : null));
    const next = nextItem && library.get(nextItem.pid);
    return { left: cur + (def.shuffle ? 0 : total), next: next ? next.name : (def.shuffle ? 'สุ่ม' : 'จบลิสต์'), shuffle: def.shuffle };
  }
  function tickMedia() {
    if (!state) return;
    const rem = playlistRemaining();
    const hint = $('#mediaHint');
    if (!hint.dataset.html) hint.dataset.html = hint.innerHTML;
    if (rem) hint.textContent = `ถัดไป: ${rem.next}${rem.shuffle ? '' : ` · เหลือทั้งลิสต์ ${PSMedia.fmt(rem.left)}`}`;
    else if (hint.innerHTML !== hint.dataset.html) hint.innerHTML = hint.dataset.html; // ไอคอนเป็นค่าคงที่ใน HTML
    if (!mediaRows.size) return;
    const ref = state.program;
    for (const [vid, r] of mediaRows) {
      const ps = PSMedia.playStateFor(state, ref.pid, ref.slide, vid);
      const d = durationOf(r.v);
      let t = ps ? PSMedia.position(ps) : 0;
      if (d) t = r.v.loop ? ((t % d) + d) % d : Math.min(Math.max(t, 0), d);
      const playing = !!(ps && ps.playing) && !(d && !r.v.loop && t >= d);
      r.fill.style.width = d ? `${(t / d) * 100}%` : '0';
      r.cur.textContent = PSMedia.fmt(t);
      r.total.textContent = d ? PSMedia.fmt(d) : '--:--';
      if (r.playBtn._playing !== playing) {
        r.playBtn._playing = playing;
        r.playBtn.innerHTML = playing ? ICON.pause : ICON.play;
      }
      r.stateTag.className = 'mstate ' + (playing ? 'playing' : 'paused');
      r.stateTag.textContent = playing ? 'กำลังเล่น' : (d && t >= d ? 'จบแล้ว' : (ps && ps.started ? 'หยุดอยู่' : 'รอเล่น'));
    }
  }
  setInterval(() => {
    tickMedia();
    if (state) for (const v of pgm.videos) {
      PSMedia.sync(v, playlistBlack() ? null : PSMedia.playStateFor(state, pgm.ref.pid, pgm.ref.slide, v._info.id), { audio: false });
    }
  }, 250);
  $('#btnVideoFirst').onclick = () => cmd('settings', { nextPlaysVideo: !(state && state.settings && state.settings.nextPlaysVideo) });

  function renderLibrary() {
    const list = $('#libList');
    const items = [...library.values()];
    if (!browseId && state && state.program) browseId = state.program.pid;
    list.replaceChildren(...items.map((p) => {
      const onAir = state && state.program && state.program.pid === p.id;
      let meta;
      if (p.status === 'processing') meta = el('span', {}, el('span', { class: 'spin' }), ' กำลังแปลงไฟล์…');
      else if (p.status === 'error') meta = el('span', { class: 'err', title: p.error }, '✘ ' + (p.error || 'ผิดพลาด'));
      else if (p.playlist) {
        const total = p.playlist.items.reduce((a, it) => { const src = library.get(it.pid); return a + (src ? PSMedia.itemDuration(src, p.playlist) : 0); }, 0);
        meta = el('span', {}, `${p.pages} คลิป · ${PSMedia.fmt(total)}`);
      } else if (PSMedia.isLive(p)) {
        meta = el('span', {}, `แสดงสด · ${p.link.source}`);
      } else {
        const nv = (p.videos || []).length;
        meta = el('span', {}, `${p.pages} หน้า${nv ? ` · วิดีโอ ${nv}` : ''} · ${fmtSize(p.size || 0)}`,
          (p.warnings || []).length ? el('span', { class: 'warn', title: p.warnings.join('\n') }, ' ⚠') : null);
      }
      const thumb = el('div', { class: 'lib-thumb' });
      const t1 = p.playlist ? (p.pages ? refThumbUrl({ pid: p.id, slide: 1 }) : '') : (p.status === 'ready' ? thumbUrl(p, 1) : '');
      if (t1) thumb.style.backgroundImage = `url("${t1}")`;
      else thumb.textContent = p.playlist ? '▶≡' : PSMedia.isLive(p) ? '● สด' : p.type.toUpperCase();
      const link = p.link && p.link.mode === 'copy' ? p.link : null;
      const linkActions = link ? el('span', { class: 'lib-link' },
        el('span', { class: 'badge link', title: link.url }, link.source),
        link.updatePending ? el('button', { class: 'btn tiny update', type: 'button', title: 'ต้นทางมีเวอร์ชันใหม่ กดเพื่อใช้ (กำลังออกอากาศอยู่)',
          onclick: (e) => { e.stopPropagation(); refreshLink(p); } }, 'อัปเดตใหม่') : null,
        !p.playlist ? el('button', { class: 'lib-act', type: 'button', title: 'ดึงจากต้นทางใหม่ตอนนี้', 'aria-label': 'ดึงจากต้นทางใหม่',
          onclick: (e) => { e.stopPropagation(); refreshLink(p); } }, '↻') : null) : null;
      return el('li', {
        class: `lib-item${p.id === browseId ? ' active' : ''}${onAir ? ' onair' : ''}`,
        title: p.originalName,
        draggable: !p.playlist && p.status === 'ready',
        ondragstart: (e) => { e.dataTransfer.setData('application/x-ps-pid', p.id); e.dataTransfer.effectAllowed = 'copy'; },
        onclick: () => { browseId = p.id; safeSet('ps.browse', p.id); renderLibrary(); renderThumbs(); if (window.PSRundown) PSRundown.render(); if (isPhone()) setView('control'); },
        ondblclick: () => rename(p),
      },
      thumb,
      el('div', { style: 'min-width:0' },
        el('div', { class: 'lib-name' }, onAir ? el('span', { class: 'badge onair' }, 'ON AIR') : null, p.name),
        el('div', { class: 'lib-meta' }, el('span', { class: 'badge' }, PSMedia.isLive(p) ? 'สด' : p.type), meta),
        linkActions),
      el('span', { class: 'lib-actions' },
        el('button', { class: 'lib-act', type: 'button', title: 'เปลี่ยนชื่อ', 'aria-label': `เปลี่ยนชื่อ ${p.name}`, onclick: (e) => { e.stopPropagation(); rename(p); } }, '✎'),
        el('button', { class: 'lib-del', type: 'button', title: 'ลบ', 'aria-label': `ลบ ${p.name}`, onclick: (e) => { e.stopPropagation(); remove(p); } }, '🗑')));
    }));
    if (!items.length) list.replaceChildren(el('li', { class: 'lib-meta', style: 'padding:12px;text-align:center' }, 'ยังไม่มีไฟล์ — อัปโหลด PPT/PPTX/PDF เพื่อเริ่มต้น'));
  }

  let thumbsFor = '';
  function renderThumbs() {
    const box = $('#thumbs');
    const p = browseId && library.get(browseId);
    if (!p) {
      $('#browseTitle').textContent = 'สไลด์';
      box.replaceChildren(el('div', { class: 'placeholder' }, 'เลือกงานนำเสนอจากคลังทางซ้าย'));
      thumbsFor = '';
      return;
    }
    $('#browseTitle').textContent = p.playlist ? `${p.name} (Playlist · ${p.pages || 0} คลิป)` : `${p.name} (${p.pages || 0} หน้า)`;
    renderPlaylistBar(p);
    if (p.status !== 'ready') {
      box.replaceChildren(el('div', { class: 'placeholder' }, p.status === 'error' ? `แปลงไฟล์ไม่สำเร็จ: ${p.error}` : 'กำลังแปลงไฟล์ กรุณารอสักครู่…'));
      thumbsFor = '';
      return;
    }
    const key = `${p.id}:${p.pages}:${p.rev || 0}:${(p.videos || []).length}:${p.playlist ? JSON.stringify(p.playlist.items) : ''}`;
    if (PSMedia.isLive(p) && thumbsFor !== key) {
      thumbsFor = key;
      box.replaceChildren(el('div', {
        class: 'thumb live-thumb', title: p.link.url,
        onclick: () => pickSlide(p.id, 1),
      }, el('span', { class: 'live-label' }, liveLabel(p)), el('span', { class: 'num' }, '1')));
    } else if (p.playlist && thumbsFor !== key) {
      thumbsFor = key;
      box.replaceChildren(...playlistThumbs(p));
    } else if (thumbsFor !== key) {
      thumbsFor = key;
      const frag = [];
      for (let n = 1; n <= p.pages; n++) {
        frag.push(el('div', {
          class: 'thumb',
          onclick: () => pickSlide(p.id, n),
        }, el('img', { src: thumbUrl(p, n), loading: 'lazy', alt: `สไลด์ ${n}` }), el('span', { class: 'num' }, String(n)),
        (p.videos || []).some((v) => v.slide === n) ? el('span', { class: 'vbadge', title: 'มีวิดีโอ' }, '▶ วิดีโอ') : null));
      }
      box.replaceChildren(...frag);
    }
    $$('.thumb', box).forEach((t, i) => {
      const ref = { pid: p.id, slide: i + 1 };
      t.classList.toggle('pgm', !!(state && sameRef(state.program, ref)));
      t.classList.toggle('pv', !!(state && sameRef(state.preview, ref)));
    });
    const live = $('.thumb.pgm', box);
    if (live && document.activeElement?.tagName !== 'INPUT') live.scrollIntoView({ block: 'nearest' });
  }

  // ---------- Playlist editor ----------
  const PL_ICON = {
    continue: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5l7 7-7 7z"/><path d="M13 5l7 7-7 7z"/></svg>',
    cue: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 5l8 7-8 7z"/><path d="M17 5v14"/></svg>',
    black: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2" fill="currentColor"/></svg>',
    shuffle: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M16 3h5v5M4 20L21 3M21 16v5h-5M15 15l6 6M4 4l5 5"/></svg>',
  };
  const plUpdate = (p, patch) => cmd('playlistUpdate', { pid: p.id, ...patch });
  const plItems = (p) => p.playlist.items.map((i) => i.pid);

  function renderPlaylistBar(p) {
    const bar = $('#plBar');
    bar.hidden = !p.playlist;
    if (!p.playlist) return;
    const def = p.playlist;
    const sig = JSON.stringify([p.id, def.endMode, def.loop, def.shuffle, def.afterEnd, [...library.keys()].length]);
    if (bar._sig === sig) return;
    bar._sig = sig;
    const modes = [['continue', 'ต่อเนื่อง', 'จบคลิปแล้วเล่นคลิปถัดไปทันที'], ['cue', 'หยุดรอ', 'จบคลิปแล้วค้างเฟรมสุดท้าย รอกดถัดไป'], ['black', 'ตัดดำ', 'จบคลิปแล้วจอดำ รอกดถัดไป']];
    const seg = el('div', { class: 'seg', role: 'group', 'aria-label': 'เมื่อจบแต่ละคลิป' }, ...modes.map(([m, label, tip]) => {
      const b = el('button', { type: 'button', class: def.endMode === m ? 'on' : '', title: tip, onclick: () => plUpdate(p, { endMode: m }) });
      b.setAttribute('aria-pressed', String(def.endMode === m));
      b.innerHTML = PL_ICON[m];
      b.append(label);
      return b;
    }));
    const after = el('select', { title: 'เมื่อจบคลิปสุดท้าย (ไม่วนซ้ำ)', onchange: (e) => plUpdate(p, { afterEnd: e.target.value }) },
      el('option', { value: 'hold' }, 'จบลิสต์: ค้างคลิปสุดท้าย'),
      el('option', { value: 'return' }, 'จบลิสต์: กลับสไลด์ก่อนหน้า'));
    after.value = def.afterEnd;
    after.disabled = def.loop;
    const videos = [...library.values()].filter((x) => !x.playlist && x.status === 'ready' && x.pages >= 1 && ((x.videos || []).length || /^(png|jpg|jpeg|webp)$/.test(x.type)));
    const pick = el('select', { 'aria-label': 'เลือกคลิปที่จะเพิ่ม' }, el('option', { value: '' }, 'เพิ่มคลิป…'),
      ...videos.map((x) => el('option', { value: x.id }, x.name)));
    pick.onchange = () => { if (pick.value) plUpdate(p, { items: [...plItems(p), pick.value] }); pick.value = ''; };
    const addAll = el('button', { type: 'button', class: 'btn small', title: 'เพิ่มวิดีโอทุกไฟล์ในคลังที่ยังไม่อยู่ในลิสต์',
      onclick: () => plUpdate(p, { items: [...plItems(p), ...videos.filter((x) => (x.videos || []).length && !plItems(p).includes(x.id)).map((x) => x.id)] }) }, 'เพิ่มวิดีโอทั้งหมด');
    bar.replaceChildren(seg,
      iconBtn(def.loop ? 'on' : '', 'วนทั้งลิสต์', ICON.loop, () => plUpdate(p, { loop: !def.loop })),
      iconBtn(def.shuffle ? 'on' : '', 'สุ่มลำดับ', PL_ICON.shuffle, () => plUpdate(p, { shuffle: !def.shuffle })),
      after, el('div', { style: 'flex:1' }), pick, addAll);
  }

  let dragFrom = -1;
  function playlistThumbs(p) {
    const def = p.playlist;
    if (!def.items.length) {
      return [el('div', { class: 'placeholder' }, 'ยังไม่มีคลิป — ลากไฟล์วิดีโอจากคลังมาวางที่นี่ หรือเลือก "เพิ่มคลิป…" ด้านบน')];
    }
    return def.items.map((it, i) => {
      const n = i + 1;
      const src = library.get(it.pid);
      const dur = src ? PSMedia.itemDuration(src, def) : 0;
      const t = el('div', {
        class: 'thumb', draggable: true,
        title: src ? src.name : 'ไม่พบไฟล์',
        onclick: () => pickSlide(p.id, n),
        ondragstart: (e) => { dragFrom = i; e.dataTransfer.setData('application/x-ps-index', String(i)); e.dataTransfer.effectAllowed = 'move'; },
        ondragend: () => { dragFrom = -1; },
        ondragover: (e) => { e.preventDefault(); t.classList.add('dropping'); },
        ondragleave: () => t.classList.remove('dropping'),
        ondrop: (e) => {
          e.preventDefault(); e.stopPropagation(); t.classList.remove('dropping');
          const items = plItems(p);
          const newPid = e.dataTransfer.getData('application/x-ps-pid');
          if (newPid) items.splice(i, 0, newPid);
          else if (dragFrom >= 0 && dragFrom !== i) { const [m] = items.splice(dragFrom, 1); items.splice(i, 0, m); }
          else return;
          plUpdate(p, { items });
        },
      },
      src && !PSMedia.isLive(src) ? el('img', { src: thumbUrl(src, 1), loading: 'lazy', alt: src.name }) : el('span', { class: 'live-label' }, src ? liveLabel(src) : ''),
      el('span', { class: 'num' }, String(n)),
      el('span', { class: 'clipname' }, `${src ? src.name : '?'} · ${PSMedia.fmt(dur)}`),
      el('span', { class: 'clip-tools' },
        i > 0 ? el('button', { class: 'clip-btn', type: 'button', title: 'เลื่อนขึ้นก่อน', 'aria-label': 'เลื่อนคลิปขึ้น',
          onclick: (e) => { e.stopPropagation(); const items = plItems(p); [items[i - 1], items[i]] = [items[i], items[i - 1]]; plUpdate(p, { items }); } }, '◀') : null,
        i < def.items.length - 1 ? el('button', { class: 'clip-btn', type: 'button', title: 'เลื่อนลงทีหลัง', 'aria-label': 'เลื่อนคลิปลง',
          onclick: (e) => { e.stopPropagation(); const items = plItems(p); [items[i + 1], items[i]] = [items[i], items[i + 1]]; plUpdate(p, { items }); } }, '▶') : null,
        el('button', { class: 'clip-btn del', type: 'button', title: 'เอาออกจาก Playlist', 'aria-label': 'เอาออกจาก Playlist',
          onclick: (e) => { e.stopPropagation(); const items = plItems(p); items.splice(i, 1); plUpdate(p, { items }); } }, '✕')));
      return t;
    });
  }
  // วางรายการจากคลังลงพื้นที่ว่างของ Playlist = ต่อท้าย
  $('#thumbs').addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('application/x-ps-pid')) e.preventDefault(); });
  $('#thumbs').addEventListener('drop', (e) => {
    const pid = e.dataTransfer.getData('application/x-ps-pid');
    const p = browseId && library.get(browseId);
    if (!pid || !p || !p.playlist) return;
    e.preventDefault(); e.stopPropagation();
    plUpdate(p, { items: [...plItems(p), pid] });
  });

  function refreshLink(p) {
    api('POST', `/api/presentations/${p.id}/refresh`).then(() => toast('กำลังดึงจากต้นทาง…'), (e) => toast(e.message));
  }

  // ---------- เพิ่มลิงก์ ----------
  const linkDlg = $('#linkDialog');
  let inspectTimer = 0, inspected = null;
  function openLinkDialog(url = '') {
    $('#linkUrl').value = url;
    $('#linkName').value = '';
    inspected = null;
    renderInspect(null, '');
    linkDlg.showModal();
    if (url) inspectNow(); else $('#linkUrl').focus();
  }
  function renderInspect(info, err) {
    const box = $('#linkDetect');
    box.className = 'detect' + (err ? ' bad' : info ? ' ok' : '');
    box.textContent = err || (info ? `พบ ${info.source}${info.isPlaylist ? ' · จะสร้างเป็น Playlist' : ''}` : 'วางลิงก์ Google Slides, Drive, Dropbox, OneDrive, YouTube, หน้าเว็บ, .m3u8 …');
    if (info && info.note) box.append(el('small', {}, info.note));
    const copy = $('#linkModeCopy'), live = $('#linkModeLive');
    copy.disabled = !info || !info.canCopy;
    live.disabled = !info || !info.canLive;
    if (info) (info.recommended === 'live' || !info.canCopy ? live : copy).checked = true;
    $('#linkSyncRow').hidden = !info || !copy.checked || info.isPlaylist;
    $('#linkAdd').disabled = !info || (!info.canCopy && !info.canLive);
  }
  async function inspectNow() {
    const url = $('#linkUrl').value.trim();
    if (!url) { renderInspect(null, ''); return; }
    try { inspected = await api('POST', '/api/links/inspect', { url }); renderInspect(inspected, ''); }
    catch (e) { inspected = null; renderInspect(null, e.message); }
  }
  $('#linkUrl').addEventListener('input', () => { clearTimeout(inspectTimer); inspectTimer = setTimeout(inspectNow, 300); });
  linkDlg.addEventListener('change', (e) => { if (e.target.name === 'linkMode') $('#linkSyncRow').hidden = !$('#linkModeCopy').checked || (inspected && inspected.isPlaylist); });
  $('#linkCancel').onclick = () => linkDlg.close();
  $('#linkForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    const btn = $('#linkAdd');
    btn.disabled = true;
    try {
      const meta = await api('POST', '/api/links', {
        url: $('#linkUrl').value.trim(),
        mode: $('#linkModeLive').checked ? 'live' : 'copy',
        name: $('#linkName').value.trim() || undefined,
        sync: $('#linkSync').checked,
      });
      linkDlg.close();
      browseId = meta.id; safeSet('ps.browse', meta.id);
      renderLibrary(); renderThumbs();
      toast(meta.status === 'processing' ? 'กำลังดึงไฟล์จากลิงก์…' : 'เพิ่มลิงก์แล้ว');
    } catch (err) { renderInspect(inspected, err.message); }
    finally { btn.disabled = false; }
  });
  $('#btnAddLink').onclick = () => openLinkDialog();
  // วางลิงก์ (Ctrl+V) ที่ไหนก็ได้ในหน้า = เปิดหน้าต่างเพิ่มลิงก์
  document.addEventListener('paste', (e) => {
    if (e.target.closest('input, textarea, select') || linkDlg.open) return;
    const text = (e.clipboardData.getData('text') || '').trim();
    if (/^https?:\/\/\S+$/i.test(text)) { e.preventDefault(); openLinkDialog(text); }
  });

  async function createPlaylist() {
    const name = prompt('ชื่อ Playlist', 'Playlist ใหม่');
    if (name === null) return;
    try {
      const meta = await api('POST', '/api/playlists', { name });
      browseId = meta.id; safeSet('ps.browse', meta.id);
      renderLibrary(); renderThumbs();
    } catch (e) { toast('สร้าง Playlist ไม่สำเร็จ: ' + e.message); }
  }
  $('#btnNewPlaylist').onclick = createPlaylist;

  // ---------- Outputs ----------
  function renderOutputs() {
    renderPresenter();
    const n = clients.filter((c) => c.role === 'output').length;
    const badge = $('#tabOutCount');
    badge.hidden = !n;
    badge.textContent = n;
    if (conn.classList.contains('ok')) connText.textContent = n ? `เชื่อมต่อแล้ว · ${n} จอ` : 'เชื่อมต่อแล้ว';
    if (!state) return;
    const wrap = $('#outputs');
    for (const [name, o] of Object.entries(state.outputs)) {
      let card = outputCards.get(name);
      if (!card) { card = buildOutputCard(name); outputCards.set(name, card); wrap.append(card); }
      updateOutputCard(card, name, o);
    }
    for (const [name, card] of outputCards) {
      if (!state.outputs[name]) { card.remove(); outputCards.delete(name); }
    }
  }

  function outputUrl(name) {
    const base = publicUrl || `${location.protocol}//${serverHost}`;
    if (window.PS_DEMO) return `${location.origin}${PSMedia.base}/output.html?out=${encodeURIComponent(name)}`;
    return `${base}/output/${encodeURIComponent(name)}${outputToken ? `?t=${encodeURIComponent(outputToken)}` : ''}`;
  }

  // ---------- จอผู้พูด ----------
  function presenterUrl() {
    if (window.PS_DEMO) return `${location.origin}${PSMedia.base}/presenter.html`;
    const base = publicUrl || `${location.protocol}//${serverHost}`;
    return `${base}/presenter${outputToken ? `?t=${encodeURIComponent(outputToken)}` : ''}`;
  }
  function renderPresenter() {
    renderRemote();
    const url = presenterUrl();
    if ($('#presUrl').value !== url) { $('#presUrl').value = url; $('#presOpen').href = url; }
    const n = clients.filter((c) => c.role === 'presenter').length;
    $('#presClients').textContent = n ? `${n} จอเชื่อมต่อ` : 'ยังไม่มีจอเชื่อมต่อ';
    $('#presDot').classList.toggle('on', n > 0);
    const msg = (state && state.message) || '';
    $('#presCard').classList.toggle('has-msg', !!msg);
    $('#presClear').disabled = !msg;
    const input = $('#presMsg');
    if (document.activeElement !== input && input.dataset.sent !== msg) { input.value = msg; input.dataset.sent = msg; }
    for (const b of $$('#presPresets .chip')) b.setAttribute('aria-pressed', String(b.textContent === msg));
  }
  // ---------- รีโมตมือถือ ----------
  function remoteUrl() {
    if (window.PS_DEMO) return `${location.origin}${PSMedia.base}/remote.html`;
    const base = publicUrl || `${location.protocol}//${serverHost}`;
    return `${base}/remote${remoteToken ? `?r=${encodeURIComponent(remoteToken)}` : ''}`;
  }
  function renderRemote() {
    const url = remoteUrl();
    if ($('#remoteUrl').value !== url) { $('#remoteUrl').value = url; $('#remoteOpen').href = url; }
    const n = clients.filter((c) => c.role === 'remote').length;
    $('#remoteClients').textContent = n ? `${n} เครื่องเชื่อมต่อ` : '';
  }
  $('#remoteCopy').addEventListener('click', () => {
    const url = $('#remoteUrl').value;
    (navigator.clipboard ? navigator.clipboard.writeText(url) : Promise.reject())
      .then(() => toast('คัดลอกลิงก์แล้ว'), () => { $('#remoteUrl').select(); document.execCommand('copy'); toast('คัดลอกลิงก์แล้ว'); });
  });
  const qrDlg = $('#qrDialog');
  $('#remoteQr').addEventListener('click', () => {
    const url = $('#remoteUrl').value;
    $('#qrImg').src = window.PS_DEMO ? `${PSMedia.base}/demo-data/remote-qr.svg` : `/api/qr?text=${encodeURIComponent(url)}`;
    $('#qrUrl').textContent = url;
    qrDlg.showModal();
  });
  $('#qrClose').addEventListener('click', () => qrDlg.close());
  qrDlg.addEventListener('click', (e) => { if (e.target === qrDlg) qrDlg.close(); });

  // ผู้พูดกดเรียกทีมจากรีโมต
  function beep() {
    try {
      const ac = new (window.AudioContext || window.webkitAudioContext)();
      [0, 0.22].forEach((t) => {
        const o = ac.createOscillator(), g = ac.createGain();
        o.frequency.value = 880; g.gain.setValueAtTime(0.0001, ac.currentTime + t);
        g.gain.exponentialRampToValueAtTime(0.2, ac.currentTime + t + 0.02);
        g.gain.exponentialRampToValueAtTime(0.0001, ac.currentTime + t + 0.18);
        o.connect(g).connect(ac.destination); o.start(ac.currentTime + t); o.stop(ac.currentTime + t + 0.2);
      });
      setTimeout(() => ac.close(), 800);
    } catch { /* ไม่มีเสียงก็ยังเห็นแถบแจ้งเตือน */ }
  }
  function showCall(msg) {
    $('#callText').textContent = msg.text || 'ผู้พูดเรียกทีม';
    $('#callTime').textContent = `จากรีโมตผู้พูด · ${new Date(msg.at || Date.now()).toLocaleTimeString('th-TH', { hour12: false })}`;
    const b = $('#callBanner');
    b.hidden = false;
    b.classList.remove('flash'); void b.offsetWidth; b.classList.add('flash');
    beep();
  }
  $('#callDismiss').addEventListener('click', () => { $('#callBanner').hidden = true; });

  const sendMessage = (text) => { cmd('presenterMessage', { text }); $('#presMsg').dataset.sent = ''; };
  $('#presForm').addEventListener('submit', (e) => { e.preventDefault(); sendMessage($('#presMsg').value); $('#presMsg').blur(); });
  $('#presClear').addEventListener('click', () => { $('#presMsg').value = ''; sendMessage(''); });
  $$('#presPresets .chip').forEach((b) => b.addEventListener('click', () => sendMessage(b.getAttribute('aria-pressed') === 'true' ? '' : b.textContent)));
  $('#presCopy').addEventListener('click', () => {
    const url = $('#presUrl').value;
    (navigator.clipboard ? navigator.clipboard.writeText(url) : Promise.reject())
      .then(() => toast('คัดลอกลิงก์แล้ว'), () => { $('#presUrl').select(); document.execCommand('copy'); toast('คัดลอกลิงก์แล้ว'); });
  });

  function buildOutputCard(name) {
    const card = $('#outputTpl').content.firstElementChild.cloneNode(true);
    const patch = (p) => cmd('output', { name, patch: p });
    card.addEventListener('click', (e) => {
      const act = e.target.closest('[data-act]')?.dataset.act;
      const o = state.outputs[name];
      if (!act || !o) return;
      if (act === 'blackout' || act === 'freeze' || act === 'testPattern' || act === 'audio') patch({ [act]: !o[act] });
      if (act === 'identify') cmd('identify', { name });
      if (act === 'gfxTab' && window.PSGraphics) PSGraphics.open();
      if (act === 'copy') {
        const url = $('.url', card).value;
        (navigator.clipboard ? navigator.clipboard.writeText(url) : Promise.reject())
          .then(() => toast('คัดลอกลิงก์แล้ว'), () => { $('.url', card).select(); document.execCommand('copy'); toast('คัดลอกลิงก์แล้ว'); });
      }
    });
    $$('[data-src]', card).forEach((b) => b.addEventListener('click', () => patch({ source: b.dataset.src })));
    $$('[data-gfx]', card).forEach((b) => b.addEventListener('click', () => {
      const cur = new Set((state.outputs[name] || {}).gfx || []);
      if (cur.has(b.dataset.gfx)) cur.delete(b.dataset.gfx); else cur.add(b.dataset.gfx);
      patch({ gfx: [...cur] });
    }));
    $$('[data-k]', card).forEach((input) => {
      const k = input.dataset.k;
      const evt = input.type === 'range' || input.type === 'color' ? 'input' : 'change';
      input.addEventListener(evt, () => {
        const o = state.outputs[name];
        if (k === 'transparent') return patch({ background: input.checked ? 'transparent' : ($('[data-k=background]', card).value || '#000000') });
        if (k === 'background') return patch({ background: input.value });
        if (input.type === 'checkbox') return patch({ [k]: input.checked });
        const v = input.type === 'number' || input.type === 'range' ? Number(input.value) : input.value;
        if (o && o[k] !== v) patch({ [k]: v });
      });
    });
    $$('[data-preset]', card).forEach((b) => b.addEventListener('click', () => {
      const pr = b.dataset.preset;
      if (pr === 'full') patch({ scale: 100, alignX: 50, alignY: 50, radius: 0 });
      if (pr === 'pipR') patch({ scale: 62, alignX: 92, alignY: 50, radius: 12 });
      if (pr === 'pipL') patch({ scale: 62, alignX: 8, alignY: 50, radius: 12 });
      if (pr === 'reset' && confirm(`รีเซ็ตค่าการแสดงผลของ "${state.outputs[name]?.label || name}"?`)) cmd('resetOutput', { name });
    }));
    return card;
  }

  function updateOutputCard(card, name, o) {
    const conns = clients.filter((c) => c.role === 'output' && c.output === name);
    card.classList.toggle('live', conns.length > 0);
    card.classList.toggle('black', !!o.blackout);
    $('.out-label', card).textContent = o.label || name;
    $('.out-clients', card).textContent = conns.length
      ? `${conns.length} จอ · ${[...new Set(conns.map((c) => c.size).filter(Boolean))].join(', ')}`
      : 'ยังไม่มีจอเชื่อมต่อ';
    const url = outputUrl(name);
    const urlInput = $('.url', card);
    if (urlInput.value !== url) urlInput.value = url;
    $('[data-act=open]', card).href = url;

    // มอนิเตอร์แสดงสิ่งที่ output นี้กำลังออกจริง (ตามแหล่งภาพที่เลือก)
    const g = state.graphics || {};
    const source = o.source || 'pgm';
    const ref = source === 'bg' ? g.bg : source === 'loop' ? (g.loopPid ? { pid: g.loopPid, slide: 1 } : null)
      : source === 'black' ? null : o.freeze ? o.frozen : state.program;
    const mon = $('.out-mon', card), img = $('img', mon);
    const src = refThumbUrl(ref);
    for (const b of $$('[data-src]', card)) b.setAttribute('aria-pressed', String(b.dataset.src === source));
    const on = new Set(o.gfx || []);
    for (const b of $$('[data-gfx]', card)) {
      b.setAttribute('aria-pressed', String(on.has(b.dataset.gfx)));
      b.classList.toggle('on', on.has(b.dataset.gfx));
    }
    const marks = [];
    if (on.has('l3') && g.l3On) marks.push('ชื่อ');
    if (on.has('logo') && g.logoPid) marks.push('โลโก้');
    if (on.has('count') && g.countTo) marks.push(`นับถึง ${g.countTo}`);
    $('.out-gfxmarks', mon).textContent = marks.join(' · ');
    if (src && !o.blackout && !(source === 'pgm' && playlistBlack() && !o.freeze)) {
      if (img.getAttribute('src') !== src) img.src = src;
      mon.classList.add('has');
    } else mon.classList.remove('has');
    const badge = $('.out-badge', mon);
    badge.className = 'out-badge';
    if (o.blackout) { badge.classList.add('on', 'black'); badge.textContent = 'BLACKOUT'; }
    else if (o.testPattern) { badge.classList.add('on', 'test'); badge.textContent = 'TEST'; }
    else if (o.freeze && source === 'pgm') { badge.classList.add('on', 'freeze'); badge.textContent = 'FREEZE'; }
    else if (source === 'bg') { badge.classList.add('on', 'src'); badge.textContent = g.bg ? 'ฉากหลัง' : 'ยังไม่ได้เลือกฉากหลัง'; }
    else if (source === 'loop') { badge.classList.add('on', 'src'); badge.textContent = g.loopPid ? 'PLAYLIST วน' : 'ยังไม่ได้เลือก Playlist'; }
    else if (source === 'black') { badge.classList.add('on', 'src'); badge.textContent = 'จอดำ'; }

    $('[data-act=audio]', card).setAttribute('aria-checked', String(!!o.audio));
    for (const act of ['blackout', 'freeze', 'testPattern']) {
      $(`[data-act=${act}]`, card).classList.toggle('on', !!o[act]);
    }

    const transparent = String(o.background).toLowerCase() === 'transparent';
    $$('[data-k]', card).forEach((input) => {
      if (input === document.activeElement) return;
      const k = input.dataset.k;
      if (k === 'transparent') input.checked = transparent;
      else if (input.type === 'checkbox') input.checked = !!o[k];
      else if (k === 'background') { if (!transparent) input.value = o.background; input.disabled = transparent; }
      else if (input.value !== String(o[k] ?? '')) input.value = o[k] ?? '';
    });
    $$('[data-o]', card).forEach((out) => { out.textContent = o[out.dataset.o]; });
  }

  // ---------- Library actions ----------
  async function api(method, url, body) {
    const res = await fetch(url, {
      method,
      headers: body ? { 'content-type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined,
    });
    if (res.status === 401) toLogin();
    if (!res.ok) throw new Error((await res.json().catch(() => ({}))).error || res.statusText);
    return res.json();
  }
  function remove(p) {
    if (!confirm(`ลบ "${p.name}" ออกจากคลัง?`)) return;
    api('DELETE', `/api/presentations/${p.id}`).catch((e) => toast('ลบไม่สำเร็จ: ' + e.message));
    if (browseId === p.id) browseId = null;
  }
  function rename(p) {
    const name = prompt('เปลี่ยนชื่องานนำเสนอ', p.name);
    if (name && name.trim() && name !== p.name) api('PATCH', `/api/presentations/${p.id}`, { name }).catch((e) => toast(e.message));
  }

  function uploadFiles(files) {
    if (window.PS_DEMO) { toast('เว็บเดโมใช้ไฟล์ตัวอย่างเท่านั้น — ติดตั้งโปรแกรมเพื่ออัปโหลดไฟล์ของคุณ'); return; }
    files = [...files];
    if (!files.length) return;
    const row = el('div', { class: 'upload-row' }, `กำลังอัปโหลด ${files.length} ไฟล์…`);
    const bar = el('i');
    row.append(el('div', { class: 'bar' }, bar));
    $('#uploads').append(row);
    const fd = new FormData();
    files.forEach((f) => fd.append('files', f, f.name));
    const xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/presentations');
    xhr.upload.onprogress = (e) => { if (e.lengthComputable) bar.style.width = (e.loaded / e.total * 100) + '%'; };
    xhr.onload = () => {
      row.remove();
      if (xhr.status === 401) return toLogin();
      if (xhr.status >= 200 && xhr.status < 300) {
        const created = JSON.parse(xhr.responseText);
        if (created[0]) { browseId = created[0].id; safeSet('ps.browse', browseId); renderLibrary(); renderThumbs(); }
        toast('อัปโหลดแล้ว กำลังแปลงไฟล์…');
      } else {
        let err = xhr.statusText;
        try { err = JSON.parse(xhr.responseText).error; } catch { /* ignore */ }
        toast('อัปโหลดไม่สำเร็จ: ' + err);
      }
    };
    xhr.onerror = () => { row.remove(); toast('อัปโหลดไม่สำเร็จ'); };
    xhr.send(fd);
  }

  $('#fileInput').addEventListener('change', (e) => { uploadFiles(e.target.files); e.target.value = ''; });
  let dragDepth = 0;
  window.addEventListener('dragenter', (e) => { if (e.dataTransfer?.types.includes('Files')) { dragDepth++; document.body.classList.add('dragging'); } });
  window.addEventListener('dragleave', () => { if (--dragDepth <= 0) { dragDepth = 0; document.body.classList.remove('dragging'); } });
  window.addEventListener('dragover', (e) => e.preventDefault());
  window.addEventListener('drop', (e) => {
    e.preventDefault(); dragDepth = 0; document.body.classList.remove('dragging');
    if (e.dataTransfer?.files?.length) uploadFiles(e.dataTransfer.files);
  });

  // ---------- Transport ----------
  const directMode = $('#directMode');
  directMode.checked = safeGet('ps.direct') === '1';
  directMode.addEventListener('change', () => safeSet('ps.direct', directMode.checked ? '1' : '0'));
  $('#btnPrev').onclick = () => cmd('prev');
  $('#btnNext').onclick = () => cmd('next');
  $('#btnFirst').onclick = () => cmd('first');
  $('#btnLast').onclick = () => cmd('last');
  $('#btnTake').onclick = () => cmd('take');
  $('#btnClear').onclick = () => cmd('clear');
  const toggleBlackAll = () => {
    const all = state && Object.values(state.outputs).every((o) => o.blackout);
    cmd('blackoutAll', { value: !all });
  };
  $('#btnBlackAll').onclick = toggleBlackAll;

  // คีย์ลัด (รองรับรีโมตพรีเซนเตอร์ที่ส่ง PageUp/PageDown/B/.)
  document.addEventListener('keydown', (e) => {
    if (e.target.closest('input, select, textarea') || e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key;
    let handled = true;
    if (k === 'ArrowRight' || k === 'PageDown' || k === ' ' || k === 'ArrowDown') cmd('next');
    else if (k === 'ArrowLeft' || k === 'PageUp' || k === 'ArrowUp') cmd('prev');
    else if (k === 'Enter') cmd('take');
    else if (k === 'Home') cmd('first');
    else if (k === 'End') cmd('last');
    else if (k === 'b' || k === 'B' || k === '.') toggleBlackAll();
    else if (k === 'p' || k === 'P') cmd('media', { op: 'toggle' });
    else if ((k === 'g' || k === 'G') && window.PSRundown) PSRundown.go();
    else if ((k === 'h' || k === 'H') && window.PSRundown) PSRundown.hold();
    else if ((k === 'l' || k === 'L') && window.PSGraphics) PSGraphics.toggleL3();
    else handled = false;
    if (handled) e.preventDefault();
  });

  // ---------- Clock ----------
  const clock = $('#clock');
  setInterval(() => { clock.textContent = new Date().toLocaleTimeString('th-TH', { hour12: false }); }, 250);
  setInterval(() => {
    const e = PSMedia.syncError();
    $('#syncInfo').textContent = e === null ? '' : `ซิงก์ ±${e} ms`;
  }, 1000);

  // ---------- Server info ----------
  // ถ้าเปิดหน้าควบคุมผ่าน localhost ให้ลิงก์ output ใช้ IP ใน LAN เพื่อให้เครื่องอื่นเปิดได้
  let serverHost = location.host;
  let publicUrl = '';
  let outputToken = '';
  let remoteToken = '';
  fetch('/api/info').then((r) => { if (r.status === 401) { toLogin(); throw new Error('auth'); } return r.json(); }).then((info) => {
    outputToken = info.outputToken || '';
    remoteToken = info.remoteToken || '';
    // เปิดจากลิงก์สาธารณะอยู่แล้วให้ใช้โดเมนนั้น ถ้าเปิดใน LAN ใช้ IP ในวง LAN
    if (info.publicUrl && !/^(localhost|127\.|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(location.hostname)) publicUrl = info.publicUrl;
    document.getElementById('logoutForm').hidden = !info.authEnabled;
    renderOutputs();
    if (/^(localhost|127\.)/.test(location.hostname) && info.addresses.length) {
      serverHost = `${info.addresses[0]}:${location.port || info.port}`;
      renderOutputs();
    }
    const c = info.capabilities;
    $('#caps').replaceChildren(
      el('span', { class: c.soffice ? '' : 'no' }, `PPT/PPTX: ${c.soffice ? '✔ LibreOffice' : '✘ ไม่พบ LibreOffice'}`), ' · ',
      el('span', { class: c.pdftoppm ? '' : 'no' }, `PDF: ${c.pdftoppm ? '✔ poppler' : '✘ ไม่พบ pdftoppm'}`), ' · ',
      el('span', { class: c.ffmpeg ? '' : 'no' }, `วิดีโอ: ${c.ffmpeg ? '✔ ffmpeg' : '✘ ไม่พบ ffmpeg'}`));
  }).catch(() => {});

  // โหมด Lite (เว็บเดโมเป็นไฟล์ lite.html)
  if (window.PS_DEMO) $('#liteLink').href = 'lite.html';
  try { localStorage.setItem('ps.mode', 'full'); } catch { /* ignore */ }

  // ให้ rundown.js ใช้ร่วม
  window.PSControl = {
    cmd, el, iconBtn, toast, setView,
    state: () => state, library: () => library, browseId: () => browseId,
  };

  connect();
})();
