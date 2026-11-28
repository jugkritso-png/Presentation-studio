/* Presentation Studio — ตัวเชื่อมของเว็บเดโม
 * แทน WebSocket และ fetch('/api/…') ด้วยการคุยกับเซิร์ฟเวอร์จำลอง (demo-server.js) ที่รันในเบราว์เซอร์
 *
 * - เบราว์เซอร์ที่มี SharedWorker (คอมพิวเตอร์, iOS 16+): ทุกแท็บใช้ worker ตัวเดียวกัน
 * - เบราว์เซอร์ที่ไม่มี (Chrome บน Android ฯลฯ): แท็บแรกเป็นเซิร์ฟเวอร์ แท็บอื่นคุยผ่าน BroadcastChannel
 *   ถ้าแท็บนั้นปิด แท็บถัดไปรับหน้าที่ต่อเอง
 * โหลดก่อนสคริปต์อื่นทุกตัว
 */
(() => {
  'use strict';
  window.PS_DEMO = true;
  // เว็บอยู่ใต้โฟลเดอร์ เช่น https://user.github.io/Presentation-studio/
  window.PS_BASE = location.pathname.replace(/\/[^/]*$/, '');

  const sockets = new Map();
  const pending = new Map();
  let seq = 0;

  // ---------- รับข้อความจากเซิร์ฟเวอร์จำลอง ----------
  function handle(m) {
    if (m.kind === 'open') {
      const s = sockets.get(m.sid);
      if (s && s.readyState === 0) { s.readyState = 1; s.onopen && s.onopen({}); }
    } else if (m.kind === 'ws') {
      const s = sockets.get(m.sid);
      if (s && s.readyState === 1 && s.onmessage) s.onmessage({ data: m.data });
    } else if (m.kind === 'api') {
      const r = pending.get(m.id);
      pending.delete(m.id);
      if (r) r(new Response(JSON.stringify(m.body), { status: m.status, headers: { 'content-type': 'application/json' } }));
    }
  }

  /** ปิดทุกการเชื่อมต่อในแท็บนี้ (หน้าควบคุม/จอจะเชื่อมใหม่เอง) */
  function resetSockets() {
    for (const s of [...sockets.values()]) s.close();
  }

  // ---------- ช่องทางสื่อสาร ----------
  const forceTab = new URLSearchParams(location.search).get('transport') === 'tab';
  const transport = (typeof SharedWorker !== 'undefined' && !forceTab) ? sharedWorkerTransport() : tabTransport();
  const send = (m) => transport.then((t) => t.postMessage(m));

  function sharedWorkerTransport() {
    const worker = new SharedWorker('demo-server.js', { name: 'presentation-studio-demo' });
    worker.port.onmessage = (e) => handle(e.data);
    worker.port.start();
    return Promise.resolve(worker.port);
  }

  function loadServer() {
    if (window.PSDemoServer) return Promise.resolve(window.PSDemoServer);
    return new Promise((ok, fail) => {
      const sc = document.createElement('script');
      sc.src = 'demo-server.js';
      sc.onload = () => ok(window.PSDemoServer);
      sc.onerror = () => fail(new Error('โหลด demo-server.js ไม่ได้'));
      document.head.append(sc);
    });
  }

  function tabTransport() {
    if (typeof BroadcastChannel === 'undefined' || !navigator.locks) {
      document.addEventListener('DOMContentLoaded', () => {
        document.body.innerHTML = '<p style="font:16px system-ui;color:#ddd;background:#111;padding:24px;margin:0;min-height:100vh">' +
          'เบราว์เซอร์นี้เก่าเกินไปสำหรับเว็บเดโม — ลองใช้ Chrome, Edge, Firefox หรือ Safari รุ่นล่าสุด</p>';
      });
      return new Promise(() => {});
    }
    const myId = Math.random().toString(36).slice(2);
    const bc = new BroadcastChannel('presentation-studio-demo');
    let server = null;              // มีค่าเมื่อแท็บนี้เป็นเซิร์ฟเวอร์
    let local = null;               // พอร์ตของแท็บนี้เองเมื่อเป็นเซิร์ฟเวอร์
    const remotes = new Map();      // แท็บอื่น → พอร์ตจำลอง
    const early = [];               // ข้อความที่มาถึงก่อนเซิร์ฟเวอร์พร้อม

    function remote(id) {
      let p = remotes.get(id);
      if (!p) {
        p = { onmessage: null, postMessage: (m) => bc.postMessage({ to: id, m }) };
        remotes.set(id, p);
        server.connectPort(p);
      }
      return p;
    }
    bc.onmessage = (ev) => {
      const d = ev.data || {};
      if (d.to === myId) handle(d.m);
      else if (d.kind === 'leader' && d.id !== myId && !server) resetSockets(); // เซิร์ฟเวอร์ย้ายแท็บ → เชื่อมใหม่
      else if (d.from && d.from !== myId && d.m) {
        if (server) remote(d.from).onmessage({ data: d.m });
        else if (local === null && early.length < 500) early.push(d);
      }
    };

    async function becomeServer() {
      server = await loadServer();
      const ch = new MessageChannel();
      server.connectPort(ch.port1);
      ch.port2.onmessage = (e) => handle(e.data);
      ch.port2.start();
      local = ch.port2;
      for (const d of early.splice(0)) remote(d.from).onmessage({ data: d.m });
      bc.postMessage({ kind: 'leader', id: myId });
    }

    const port = {
      postMessage(m) {
        if (local) local.postMessage(m);
        else bc.postMessage({ from: myId, m });
      },
    };

    return new Promise((ready) => {
      navigator.locks.request('presentation-studio-demo-server', { ifAvailable: true }, async (lock) => {
        if (!lock) {
          ready(port);
          // รอรับหน้าที่ต่อเมื่อแท็บเซิร์ฟเวอร์ปิด
          navigator.locks.request('presentation-studio-demo-server', async () => {
            await becomeServer();
            resetSockets();
            await new Promise(() => {});
          });
          return;
        }
        await becomeServer();
        ready(port);
        await new Promise(() => {}); // ถือสิทธิ์เป็นเซิร์ฟเวอร์ไว้จนแท็บปิด
      });
    });
  }

  // ---------- WebSocket จำลอง ----------
  class DemoSocket {
    constructor() {
      this.sid = `${Date.now().toString(36)}-${++seq}`;
      this.readyState = 0;
      this.onopen = this.onmessage = this.onclose = this.onerror = null;
      sockets.set(this.sid, this);
      send({ kind: 'open', sid: this.sid });
    }
    send(data) { if (this.readyState === 1) send({ kind: 'ws', sid: this.sid, data }); }
    close() {
      if (this.readyState === 3) return;
      this.readyState = 3;
      sockets.delete(this.sid);
      send({ kind: 'close', sid: this.sid });
      if (this.onclose) this.onclose({});
    }
  }
  window.WebSocket = DemoSocket;
  addEventListener('pagehide', () => send({ kind: 'close', sid: null }));

  // ---------- fetch('/api/…') จำลอง ----------
  const realFetch = window.fetch.bind(window);
  window.fetch = (input, init = {}) => {
    const url = typeof input === 'string' ? input : input.url;
    if (!url.startsWith('/api/')) return realFetch(input, init);
    const id = ++seq;
    let body = null;
    try { body = init.body ? JSON.parse(init.body) : null; } catch { body = null; }
    return new Promise((ok) => {
      pending.set(id, ok);
      send({ kind: 'api', id, method: (init.method || 'GET').toUpperCase(), path: url.split('?')[0], body });
    });
  };

  // ---------- ป้ายบอกว่าเป็นเว็บเดโม ----------
  document.addEventListener('DOMContentLoaded', () => {
    if (!document.querySelector('.topbar')) return; // หน้าจอ output ไม่ต้องมีป้าย
    try { if (sessionStorage.getItem('ps.demoBar') === 'off') return; } catch { /* ignore */ }
    const bar = document.createElement('div');
    bar.className = 'demo-bar';
    bar.innerHTML = '<span><b>เว็บเดโม</b> · ใช้ไฟล์ตัวอย่าง<span class="long"> ระบบจำลองในเบราว์เซอร์นี้</span> · กด <b>เปิด ↗</b> ที่ Output เพื่อเปิดจอในแท็บใหม่ · ' +
      '<a href="https://github.com/jugkritso-png/Presentation-studio#ติดตั้ง" target="_blank" rel="noopener">ติดตั้งตัวจริง</a></span>' +
      '<button type="button" aria-label="ปิดแถบนี้" title="ปิดแถบนี้">×</button>';
    bar.querySelector('button').onclick = () => {
      bar.remove();
      try { sessionStorage.setItem('ps.demoBar', 'off'); } catch { /* ignore */ }
    };
    document.body.prepend(bar);
  });
})();
