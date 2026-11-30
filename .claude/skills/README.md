# Skills สำหรับ Claude Code ในโปรเจกต์นี้

คัดมาจาก [ECC — Everything Claude Code](https://github.com/affaan-m/ECC) เวอร์ชัน 2.2.3 (commit 4adeee6) · License MIT (ดู `ECC-LICENSE`)
เลือกเฉพาะที่ตรงกับโปรเจกต์ (เซิร์ฟเวอร์ Rust, หน้าเว็บ JavaScript, Android, Docker/CI) — ตรวจแล้วเป็นไฟล์คำแนะนำ (Markdown) ล้วน ไม่มีสคริปต์หรือ hooks

| Skill | ใช้เมื่อ |
|---|---|
| `rust-patterns` | เขียน / รีวิวโค้ด Rust (`src/`) |
| `rust-testing` | เขียน unit / integration test ของเซิร์ฟเวอร์ |
| `ecc-security-review` | แตะส่วนล็อกอิน โทเคน อัปโหลดไฟล์ API |
| `e2e-testing` | เขียนทดสอบ Playwright ของหน้าควบคุม / จอ output |
| `browser-qa` | ตรวจหน้าเว็บหลัง deploy (console error, ความเร็ว) |
| `accessibility` | ออกแบบ / ตรวจ UI ให้ใช้ได้ทุกคน (WCAG 2.2) ทั้งเว็บและ Android |
| `docker-patterns` | แก้ Dockerfile / docker-compose |
| `verification-loop` | ตรวจงานก่อน commit: build, test, lint, diff |
| `production-audit` | ตรวจความพร้อมก่อนออก Release (ทำในเครื่อง ไม่ส่งโค้ดออกไปข้างนอก) |

อัปเดต: คัดลอกโฟลเดอร์ `skills/<ชื่อ>` จาก repo ECC เวอร์ชันใหม่มาทับ แล้วอ่านความเปลี่ยนแปลงก่อน commit
