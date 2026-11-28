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
  const slideUrl = (p, n) => `/media/${p.id}/slide-${n}${p.slideExt || '.png'}`;
  const thumbUrl = (p, n) => `/media/${p.id}/thumb-${n}${p.thumbExt || '.jpg'}`;
  const refLabel = (ref) => {
    const p = ref && library.get(ref.pid);
    return p ? `${p.name} · ${ref.slide}/${p.pages}` : '—';
  };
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
        case 'library': library = new Map(msg.items.map((p) => [p.id, p])); renderLibrary(); renderThumbs(); renderMonitors(); renderOutputs(); renderMedia(); break;
        case 'time': PSMedia.onTime(msg); break;
        case 'state': state = msg.state; renderAll(); break;
        case 'clients': clients = msg.clients; renderOutputs(); break;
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
    const p = ref && library.get(ref.pid);
    if (p && p.status === 'ready') {
      const src = slideUrl(p, ref.slide);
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
    $('#pgmInfo').textContent = refLabel(state.program);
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
    const p = pgm.ref && library.get(pgm.ref.pid);
    const aspect = (p && p.width && p.height) ? p.width / p.height : (img.naturalWidth / img.naturalHeight) || 16 / 9;
    PSMedia.fitBox($('#pgmBox'), screen.clientWidth, screen.clientHeight, aspect, 'contain');
  }
  function updatePgmVideos() {
    const ref = state && state.program;
    const p = ref && library.get(ref.pid);
    const sig = p ? `${ref.pid}:${ref.slide}:${(p.videos || []).length}` : '';
    if (sig === pgm.key) return;
    PSMedia.stop(pgm.videos);
    $('#pgmBox').replaceChildren();
    pgm = { key: sig, ref, videos: p ? PSMedia.buildVideos($('#pgmBox'), p, ref.slide) : [] };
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
    const p = ref && library.get(ref.pid);
    const vids = p ? PSMedia.videosOn(p, ref.slide) : [];
    panel.hidden = !vids.length;
    if (!vids.length) { mediaSig = ''; mediaRows.clear(); return; }
    const sig = JSON.stringify([ref.pid, ref.slide, vids]);
    if (sig !== mediaSig) {
      mediaSig = sig;
      mediaRows.clear();
      $('#mediaTitle').textContent = `วิดีโอ · สไลด์ ${ref.slide}`;
      $('#mediaRows').replaceChildren(...vids.map((v) => {
        const prop = (k) => () => cmd('videoProps', { pid: p.id, vid: v.id, [k]: !v[k] });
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
  function tickMedia() {
    if (!mediaRows.size || !state) return;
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
      PSMedia.sync(v, PSMedia.playStateFor(state, pgm.ref.pid, pgm.ref.slide, v._info.id), { audio: false });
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
      else {
        const nv = (p.videos || []).length;
        meta = el('span', {}, `${p.pages} หน้า${nv ? ` · วิดีโอ ${nv}` : ''} · ${fmtSize(p.size || 0)}`,
          (p.warnings || []).length ? el('span', { class: 'warn', title: p.warnings.join('\n') }, ' ⚠') : null);
      }
      const thumb = el('div', { class: 'lib-thumb' });
      if (p.status === 'ready') thumb.style.backgroundImage = `url("${thumbUrl(p, 1)}")`;
      else thumb.textContent = p.type.toUpperCase();
      return el('li', {
        class: `lib-item${p.id === browseId ? ' active' : ''}${onAir ? ' onair' : ''}`,
        title: p.originalName,
        onclick: () => { browseId = p.id; safeSet('ps.browse', p.id); renderLibrary(); renderThumbs(); },
        ondblclick: () => rename(p),
      },
      thumb,
      el('div', { style: 'min-width:0' },
        el('div', { class: 'lib-name' }, onAir ? el('span', { class: 'badge onair' }, 'ON AIR') : null, p.name),
        el('div', { class: 'lib-meta' }, el('span', { class: 'badge' }, p.type), meta)),
      el('button', { class: 'lib-del', title: 'ลบ', onclick: (e) => { e.stopPropagation(); remove(p); } }, '🗑'));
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
    $('#browseTitle').textContent = `${p.name} (${p.pages || 0} หน้า)`;
    if (p.status !== 'ready') {
      box.replaceChildren(el('div', { class: 'placeholder' }, p.status === 'error' ? `แปลงไฟล์ไม่สำเร็จ: ${p.error}` : 'กำลังแปลงไฟล์ กรุณารอสักครู่…'));
      thumbsFor = '';
      return;
    }
    const key = `${p.id}:${p.pages}:${(p.videos || []).length}`;
    if (thumbsFor !== key) {
      thumbsFor = key;
      const frag = [];
      for (let n = 1; n <= p.pages; n++) {
        frag.push(el('div', {
          class: 'thumb',
          onclick: () => (directMode.checked ? cmd('goto', { pid: p.id, slide: n }) : cmd('cue', { pid: p.id, slide: n })),
          ondblclick: () => cmd('goto', { pid: p.id, slide: n }),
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

  // ---------- Outputs ----------
  function renderOutputs() {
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
    return `${base}/output/${encodeURIComponent(name)}${outputToken ? `?t=${encodeURIComponent(outputToken)}` : ''}`;
  }

  function buildOutputCard(name) {
    const card = $('#outputTpl').content.firstElementChild.cloneNode(true);
    const patch = (p) => cmd('output', { name, patch: p });
    card.addEventListener('click', (e) => {
      const act = e.target.closest('[data-act]')?.dataset.act;
      const o = state.outputs[name];
      if (!act || !o) return;
      if (act === 'blackout' || act === 'freeze' || act === 'testPattern') patch({ [act]: !o[act] });
      if (act === 'identify') cmd('identify', { name });
      if (act === 'copy') {
        const url = $('.url', card).value;
        (navigator.clipboard ? navigator.clipboard.writeText(url) : Promise.reject())
          .then(() => toast('คัดลอกลิงก์แล้ว'), () => { $('.url', card).select(); document.execCommand('copy'); toast('คัดลอกลิงก์แล้ว'); });
      }
    });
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

    // มอนิเตอร์แสดงสิ่งที่ output นี้กำลังออกจริง
    const ref = o.freeze ? o.frozen : state.program;
    const mon = $('.out-mon', card), img = $('img', mon);
    const p = ref && library.get(ref.pid);
    if (p && p.status === 'ready' && !o.blackout) {
      const src = thumbUrl(p, ref.slide);
      if (img.getAttribute('src') !== src) img.src = src;
      mon.classList.add('has');
    } else mon.classList.remove('has');
    const badge = $('.out-badge', mon);
    badge.className = 'out-badge';
    if (o.blackout) { badge.classList.add('on', 'black'); badge.textContent = 'BLACKOUT'; }
    else if (o.testPattern) { badge.classList.add('on', 'test'); badge.textContent = 'TEST'; }
    else if (o.freeze) { badge.classList.add('on', 'freeze'); badge.textContent = 'FREEZE'; }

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
    else handled = false;
    if (handled) e.preventDefault();
  });

  // ---------- Clock ----------
  const clock = $('#clock');
  setInterval(() => { clock.textContent = new Date().toLocaleTimeString('th-TH', { hour12: false }); }, 250);

  // ---------- Server info ----------
  // ถ้าเปิดหน้าควบคุมผ่าน localhost ให้ลิงก์ output ใช้ IP ใน LAN เพื่อให้เครื่องอื่นเปิดได้
  let serverHost = location.host;
  let publicUrl = '';
  let outputToken = '';
  fetch('/api/info').then((r) => { if (r.status === 401) { toLogin(); throw new Error('auth'); } return r.json(); }).then((info) => {
    outputToken = info.outputToken || '';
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

  connect();
})();
