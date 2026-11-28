/* Presentation Studio — วิดีโอในสไลด์ (ใช้ร่วมกันระหว่างหน้าควบคุมและหน้าแสดงผล)
 *
 * เซิร์ฟเวอร์บอก "วิดีโอนี้เริ่มที่เวลา base (เวลาเซิร์ฟเวอร์)" ทุกจอคำนวณตำแหน่งเองจากนาฬิกาที่ซิงก์แล้ว
 * แล้วปรับความเร็วเล่นเล็กน้อย (±10%) ให้ตรงกัน ถ้าคลาดเกิน 0.4 วินาทีจะกระโดดไปตำแหน่งที่ถูกต้อง
 */
window.PSMedia = (() => {
  'use strict';

  // ---------- นาฬิกา: ใช้ตัวอย่างที่ไป-กลับเร็วที่สุดจาก 8 ครั้งล่าสุด ----------
  const samples = [];
  let offset = 0;
  const serverNow = () => Date.now() + offset;
  /** ความคลาดเคลื่อนโดยประมาณของนาฬิกา (ครึ่งหนึ่งของเวลาไป-กลับที่เร็วที่สุด) เป็น ms */
  const syncError = () => (samples.length ? Math.round(Math.min(...samples.map((s) => s.rtt)) / 2) : null);

  function onTime(msg) {
    const t1 = Date.now();
    const rtt = t1 - msg.t0;
    if (!(rtt >= 0 && rtt < 5000)) return;
    samples.push({ rtt, off: msg.server - (msg.t0 + rtt / 2) });
    if (samples.length > 8) samples.shift();
    offset = samples.reduce((a, b) => (a.rtt <= b.rtt ? a : b)).off;
  }

  /** เรียกเมื่อเชื่อมต่อ: ส่งชุดวัดเวลา 5 ครั้ง แล้ววัดซ้ำทุก 30 วินาที */
  function startClockSync(getWs) {
    const ping = () => {
      const ws = getWs();
      if (ws && ws.readyState === 1) ws.send(JSON.stringify({ type: 'time', t0: Date.now() }));
    };
    for (let i = 0; i < 5; i++) setTimeout(ping, i * 150);
    if (!startClockSync.timer) startClockSync.timer = setInterval(ping, 30000);
  }

  // ---------- Playlist: หน้าที่ N ของ Playlist = คลิปที่ N (รายการต้นทางหน้าที่ 1) ----------
  function resolve(library, ref) {
    const p = ref && library.get(ref.pid);
    if (!p) return null;
    if (p.playlist) {
      const item = p.playlist.items[ref.slide - 1];
      const src = item && library.get(item.pid);
      return src && src.status === 'ready' ? { p: src, slide: 1 } : null;
    }
    return p.status === 'ready' ? { p, slide: ref.slide } : null;
  }

  // โฟลเดอร์ฐานของเว็บ ('' บนเซิร์ฟเวอร์จริง, '/ชื่อrepo' บนเว็บเดโม GitHub Pages)
  const base = window.PS_BASE || '';
  const isLive = (p) => !!(p && p.link && p.link.mode === 'live');
  const rev = (p) => (p && p.rev ? `?v=${p.rev}` : '');

  /** ความยาวของรายการต้นทาง (วิดีโอ = ความยาวคลิป, ภาพนิ่ง = imageSeconds) */
  function itemDuration(src, def) {
    const v = (src.videos || []).find((x) => x.slide === 1);
    return v ? (v.duration || 0) : (def ? def.imageSeconds || 10 : 0);
  }

  // ---------- วิดีโอบนสไลด์ ----------
  const videosOn = (p, slide) => ((p && p.videos) || []).filter((v) => v.slide === slide);

  function buildVideos(box, p, slide) {
    return videosOn(p, slide).map((v) => {
      const el = document.createElement('video');
      el.className = 'ps-video';
      el.src = `${base}/media/${p.id}/${v.file}${rev(p)}`;
      el.preload = 'auto';
      el.playsInline = true;
      el.muted = true;
      el.loop = !!v.loop;
      el.disablePictureInPicture = true;
      Object.assign(el.style, {
        position: 'absolute', left: v.x * 100 + '%', top: v.y * 100 + '%',
        width: v.w * 100 + '%', height: v.h * 100 + '%', objectFit: 'fill',
        opacity: '0', transition: 'opacity .15s', background: 'transparent',
      });
      el._info = v;
      box.append(el);
      return el;
    });
  }

  function playStateFor(state, pid, slide, vid) {
    const m = state && state.media;
    if (!m || m.pid !== pid || m.slide !== slide) return null;
    return m.videos[vid] || null;
  }

  const position = (ps) => (ps.playing ? (serverNow() - ps.base) / 1000 : ps.pos);

  /**
   * ทำให้ <video> ตรงกับสถานะจากเซิร์ฟเวอร์
   * opt: { audio: boolean, volume: 0..1, onBlocked: () => void }
   */
  function sync(el, ps, opt) {
    const v = el._info;
    if (!ps) {
      if (!el.paused) el.pause();
      el.style.opacity = '0'; // เห็นภาพปกจากสไลด์แทน
      if (el.readyState > 0 && el.currentTime > 0.05) el.currentTime = 0;
      return;
    }
    el.style.opacity = ps.playing || ps.started || ps.pos > 0 ? '1' : '0';
    el.loop = !!v.loop;
    if (!el._forcedMute) el.muted = !(opt.audio && !v.muted);
    el.volume = Math.max(0, Math.min(1, (v.volume ?? 1) * (opt.volume ?? 1)));
    if (el.readyState < 1) return; // รอข้อมูลวิดีโอ

    const dur = el.duration;
    let t = position(ps);
    let ended = false;
    if (isFinite(dur) && dur > 0) {
      if (v.loop) t = ((t % dur) + dur) % dur;
      else if (t >= dur - 0.03) { t = dur; ended = true; }
    }

    if (ps.playing && t < 0) { // รอเวลาเริ่มพร้อมกันทุกจอ
      if (!el.paused) el.pause();
      if (el.currentTime !== 0) el.currentTime = 0;
      return;
    }
    if (ps.playing && !ended) {
      if (el.paused) {
        el.currentTime = Math.max(0, t);
        el.playbackRate = 1;
        const pr = el.play();
        if (pr) pr.catch((err) => {
          // เบราว์เซอร์ไม่ให้เล่นมีเสียงอัตโนมัติ → เล่นแบบปิดเสียงก่อน รอคลิก
          if (err && err.name === 'NotAllowedError' && !el.muted) {
            el.muted = true;
            el._forcedMute = true;
            el.play().catch(() => {});
            if (opt.onBlocked) opt.onBlocked();
          }
        });
        return;
      }
      let drift = el.currentTime - t;
      if (v.loop && isFinite(dur)) {
        if (drift > dur / 2) drift -= dur;
        else if (drift < -dur / 2) drift += dur;
      }
      if (Math.abs(drift) > 0.4) { el.currentTime = Math.max(0, t); el.playbackRate = 1; }
      else if (Math.abs(drift) > 0.03) el.playbackRate = Math.max(0.9, Math.min(1.1, 1 - drift * 0.5));
      else el.playbackRate = 1;
    } else {
      if (!el.paused) el.pause();
      el.playbackRate = 1;
      const target = Math.max(0, isFinite(dur) ? Math.min(t, dur) : t);
      if (Math.abs(el.currentTime - target) > 0.08) el.currentTime = target;
    }
  }

  /** หลังผู้ใช้คลิก: ให้วิดีโอที่ถูกบังคับปิดเสียงกลับมาตามการตั้งค่า */
  function unlockAudio() {
    document.querySelectorAll('video.ps-video').forEach((el) => { el._forcedMute = false; });
  }

  function stop(els) {
    for (const el of els) {
      el.pause();
      el.removeAttribute('src');
      el.load();
    }
  }

  /** วางกล่องสไลด์ (สัดส่วน aspect) ในพื้นที่ W×H ตามโหมด contain / cover / fill */
  function fitBox(box, W, H, aspect, fit) {
    let w = W, h = H;
    if (fit === 'cover') {
      if (W / H > aspect) h = W / aspect; else w = H * aspect;
    } else if (fit !== 'fill') {
      if (W / H > aspect) w = H * aspect; else h = W / aspect;
    }
    Object.assign(box.style, { width: w + 'px', height: h + 'px', left: (W - w) / 2 + 'px', top: (H - h) / 2 + 'px' });
  }

  function fmt(sec) {
    if (!isFinite(sec) || sec < 0) sec = 0;
    const m = Math.floor(sec / 60), s = Math.floor(sec % 60);
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }

  // ---------- แสดงสด: หน้าเว็บ / YouTube / Vimeo / HLS ----------
  let hlsLoading = null;
  function loadHls() {
    if (window.Hls) return Promise.resolve(window.Hls);
    if (!hlsLoading) {
      hlsLoading = new Promise((ok, fail) => {
        const sc = document.createElement('script');
        sc.src = 'https://cdn.jsdelivr.net/npm/hls.js@1.5.20/dist/hls.min.js';
        sc.onload = () => ok(window.Hls);
        sc.onerror = () => fail(new Error('โหลด hls.js ไม่ได้'));
        document.head.append(sc);
      });
    }
    return hlsLoading;
  }

  /** สร้างเนื้อหาแบบสดใน box คืน element หลัก */
  function buildLive(box, p, opt) {
    const link = p.link;
    const kind = link.liveKind || 'web';
    if (kind === 'hls') {
      const v = document.createElement('video');
      v.className = 'ps-live';
      v.autoplay = true; v.playsInline = true; v.muted = !opt.audio;
      Object.assign(v.style, { position: 'absolute', inset: '0', width: '100%', height: '100%', objectFit: 'contain', background: '#000' });
      const url = link.embedUrl || link.url;
      if (v.canPlayType('application/vnd.apple.mpegurl')) v.src = url;
      else loadHls().then((Hls) => {
        if (!Hls.isSupported()) return;
        const h = new Hls({ lowLatencyMode: true });
        h.loadSource(url); h.attachMedia(v);
        v._hls = h;
      }).catch((e) => console.warn(e));
      v.play().catch(() => { v.muted = true; v.play().catch(() => {}); });
      box.append(v);
      return v;
    }
    let src = link.embedUrl || link.url;
    if (kind === 'youtube') src += `&mute=${opt.audio ? 0 : 1}`;
    if (kind === 'vimeo') src += `&muted=${opt.audio ? 0 : 1}`;
    const f = document.createElement('iframe');
    f.className = 'ps-live';
    f.src = src;
    f.allow = 'autoplay; fullscreen; encrypted-media; picture-in-picture';
    f.referrerPolicy = 'no-referrer';
    f.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-presentation allow-forms');
    Object.assign(f.style, { position: 'absolute', inset: '0', width: '100%', height: '100%', border: '0', background: '#fff' });
    box.append(f);
    return f;
  }

  function stopLive(el) {
    if (!el) return;
    if (el._hls) el._hls.destroy();
    if (el.tagName === 'VIDEO') { el.pause(); el.removeAttribute('src'); el.load(); }
    else el.src = 'about:blank';
  }

  return { base, syncError, resolve, itemDuration, isLive, rev, buildLive, stopLive, serverNow, onTime, startClockSync, videosOn, buildVideos, playStateFor, position, sync, unlockAudio, stop, fitBox, fmt };
})();
