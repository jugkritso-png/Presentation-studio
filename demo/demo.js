/* Presentation Studio — ตัวเชื่อมของเว็บเดโม
 * แทน WebSocket และ fetch('/api/…') ด้วยการคุยกับ demo-server.js (SharedWorker) ที่รันในเบราว์เซอร์
 * โหลดก่อนสคริปต์อื่นทุกตัว
 */
(() => {
  'use strict';
  window.PS_DEMO = true;
  // เว็บอยู่ใต้โฟลเดอร์ เช่น https://user.github.io/Presentation-studio/
  window.PS_BASE = location.pathname.replace(/\/[^/]*$/, '');

  if (typeof SharedWorker === 'undefined') {
    document.addEventListener('DOMContentLoaded', () => {
      document.body.innerHTML = '<p style="font:16px system-ui;color:#ddd;background:#111;padding:24px;margin:0;min-height:100vh">' +
        'เว็บเดโมต้องใช้ Chrome, Edge, Firefox หรือ Safari 16+ บนคอมพิวเตอร์ (ต้องรองรับ SharedWorker)</p>';
    });
    return;
  }

  const worker = new SharedWorker('demo-server.js', { name: 'presentation-studio-demo' });
  const port = worker.port;
  const sockets = new Map();
  const pending = new Map();
  let seq = 0;

  port.onmessage = (ev) => {
    const m = ev.data;
    if (m.kind === 'open') {
      const s = sockets.get(m.sid);
      if (s) { s.readyState = 1; s.onopen && s.onopen({}); }
    } else if (m.kind === 'ws') {
      const s = sockets.get(m.sid);
      if (s && s.readyState === 1 && s.onmessage) s.onmessage({ data: m.data });
    } else if (m.kind === 'api') {
      const r = pending.get(m.id);
      pending.delete(m.id);
      if (r) r(new Response(JSON.stringify(m.body), { status: m.status, headers: { 'content-type': 'application/json' } }));
    }
  };
  port.start();

  class DemoSocket {
    constructor() {
      this.sid = ++seq;
      this.readyState = 0;
      this.onopen = this.onmessage = this.onclose = this.onerror = null;
      sockets.set(this.sid, this);
      port.postMessage({ kind: 'open', sid: this.sid });
    }
    send(data) { if (this.readyState === 1) port.postMessage({ kind: 'ws', sid: this.sid, data }); }
    close() {
      if (this.readyState === 3) return;
      this.readyState = 3;
      port.postMessage({ kind: 'close', sid: this.sid });
      sockets.delete(this.sid);
      if (this.onclose) this.onclose({});
    }
  }
  window.WebSocket = DemoSocket;
  addEventListener('pagehide', () => port.postMessage({ kind: 'close', sid: null }));

  const realFetch = window.fetch.bind(window);
  window.fetch = (input, init = {}) => {
    const url = typeof input === 'string' ? input : input.url;
    if (!url.startsWith('/api/')) return realFetch(input, init);
    const id = ++seq;
    let body = null;
    try { body = init.body ? JSON.parse(init.body) : null; } catch { body = null; }
    return new Promise((ok) => {
      pending.set(id, ok);
      port.postMessage({ kind: 'api', id, method: (init.method || 'GET').toUpperCase(), path: url.split('?')[0], body });
    });
  };

  // ป้ายบอกว่าเป็นเว็บเดโม
  document.addEventListener('DOMContentLoaded', () => {
    if (!document.querySelector('.topbar')) return; // หน้าจอ output ไม่ต้องมีป้าย
    const bar = document.createElement('div');
    bar.className = 'demo-bar';
    bar.innerHTML = 'เว็บเดโม: ระบบจำลองในเบราว์เซอร์นี้ ใช้ไฟล์ตัวอย่าง · กด <b>เปิด ↗</b> ที่การ์ด Output เพื่อเปิดจอ LED / Stream ในแท็บใหม่ แล้วสั่งงานจากหน้านี้ · ' +
      '<a href="https://github.com/jugkritso-png/Presentation-studio#ติดตั้ง" target="_blank" rel="noopener">ติดตั้งตัวจริง</a>';
    document.body.prepend(bar);
  });
})();
