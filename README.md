# 🎬 Presentation Studio

ระบบเปิดงานนำเสนอ (**PPT / PPTX / PDF**) สำหรับงานสตูดิโอ ควบคุมจากหน้าเว็บเดียว แล้วส่งภาพออกไปพร้อมกันหลายปลายทาง

- **จอ LED** — เปิดหน้า Output เต็มจอบนเครื่องที่ต่อเข้า LED processor (รองรับการกำหนดพิกเซลตาม pixel map)
- **ระบบ Live Streaming** — ใช้เป็น *Browser Source* ใน OBS หรือ *Web Browser input* ใน vMix (รองรับพื้นหลังโปร่งใส / PIP)

```
                ┌───────────────────────────┐
 PPT/PPTX/PDF ─▶│  Presentation Studio      │──▶ /output/led    ──▶ HDMI ─▶ LED Processor ─▶ จอ LED
   (อัปโหลด)     │  (Rust + LibreOffice)     │──▶ /output/stream ──▶ OBS / vMix ─▶ YouTube / Facebook Live
                └────────────▲──────────────┘
                             │ WebSocket (ซิงก์แบบเรียลไทม์)
                     หน้าควบคุม (Operator)  /
```

## ความสามารถ

- อัปโหลดไฟล์ `.ppt .pptx .pps .ppsx .odp .pdf` (และภาพ `.png .jpg`) ด้วยการลากวาง ระบบแปลงเป็นภาพสไลด์ความละเอียดสูงอัตโนมัติ
- หน้าควบคุมแบบสวิตเชอร์: **Preview / Program**, ปุ่ม **TAKE**, ก่อนหน้า/ถัดไป, โหมดคลิกแล้วออกอากาศทันที
- ควบคุมแยกแต่ละ Output: **Blackout**, **Freeze** (ค้างภาพไว้ขณะเปลี่ยนสไลด์ที่อื่น), **Test pattern**, **ระบุจอ**
- ตั้งค่าแต่ละ Output: การจัดภาพ (Contain/Cover/Stretch), Fade/Cut, สีพื้นหลัง/โปร่งใส, ขนาด-ตำแหน่ง (PIP), มุมโค้ง, พื้นที่พิกเซล + offset สำหรับ LED
- เปลี่ยนสไลด์แบบ crossfade ไม่มีจอกระพริบ (โหลดภาพล่วงหน้า)
- เชื่อมต่อใหม่อัตโนมัติ — ถ้าเครือข่ายหลุด จอปลายทางจะค้างภาพล่าสุดไว้ ไม่ดับ
- คีย์ลัด/รีโมตพรีเซนเตอร์: `→` `PageDown` `Space` = ถัดไป · `←` `PageUp` = ก่อนหน้า · `Enter` = TAKE · `Home`/`End` · `B` หรือ `.` = Blackout ทั้งหมด
- สถานะถูกบันทึกไว้ เปิดเซิร์ฟเวอร์ใหม่แล้วกลับมาที่สไลด์เดิม
- เพิ่ม Output ได้ไม่จำกัด แค่เปิด `/output/<ชื่อ>` เช่น `/output/confidence` สำหรับจอมอนิเตอร์ผู้พูด

## ติดตั้ง

เซิร์ฟเวอร์เขียนด้วย **Rust** ได้โปรแกรมไฟล์เดียว (~2 MB) ที่ฝังหน้าเว็บไว้ในตัว ใช้หน่วยความจำประมาณ 5 MB ไม่ต้องลง Node.js

ต้องมีในเครื่องเซิร์ฟเวอร์

| โปรแกรม | ใช้ทำอะไร | ติดตั้ง |
|---|---|---|
| LibreOffice | แปลง PPT/PPTX → PDF | Ubuntu: `sudo apt install libreoffice-impress` · macOS: `brew install --cask libreoffice` · Windows: ติดตั้งจาก libreoffice.org |
| Poppler (`pdftoppm`) | แปลง PDF → ภาพ | Ubuntu: `sudo apt install poppler-utils` · macOS: `brew install poppler` · Windows: poppler for Windows แล้วเพิ่มโฟลเดอร์ `bin` ใน PATH |

> แนะนำให้ติดตั้งฟอนต์ที่ใช้ในสไลด์ (เช่น TH Sarabun, Noto Sans Thai) บนเครื่องเซิร์ฟเวอร์ด้วย เพื่อให้ PPT แสดงผลตรงกับต้นฉบับ
> หรือส่งออกเป็น PDF จาก PowerPoint ก่อนอัปโหลด เพื่อความแม่นยำ 100%

### Build (ต้องมี Rust 1.80+ จาก https://rustup.rs เฉพาะเครื่องที่ build)

```bash
cargo build --release
./target/release/presentation-studio        # Windows: target\release\presentation-studio.exe
```

นำไฟล์ `target/release/presentation-studio` ไปวางเครื่องไหนก็ได้ที่ระบบปฏิบัติการเดียวกัน แล้วรันได้เลย (โฟลเดอร์ `data/` จะถูกสร้างข้างที่รัน)

ทดสอบ: `cargo test`

เซิร์ฟเวอร์จะแสดงลิงก์ทั้งหมด เช่น

```
  หน้าควบคุม     http://192.168.1.50:3000/
  จอ LED         http://192.168.1.50:3000/output/led
  Live Stream    http://192.168.1.50:3000/output/stream
```

## วิธีใช้งานในสตูดิโอ

### 1. จอ LED
1. ต่อเครื่องคอมพิวเตอร์ (เครื่องเดียวกับเซิร์ฟเวอร์หรือเครื่องอื่นในวง LAN) เข้ากับ LED processor ผ่าน HDMI/DP โดยตั้งเป็นจอขยาย (Extend)
2. เปิด `http://<server>:3000/output/led` ในเบราว์เซอร์ ลากไปยังจอที่ต่อ LED แล้วกด **F** (หรือดับเบิลคลิก) เพื่อเต็มจอ
   - Chrome แบบ kiosk: `chrome --kiosk --window-position=1920,0 http://<server>:3000/output/led`
3. ถ้าจอ LED มีอัตราส่วนแปลก (เช่น 3840×1080 หรือ map อยู่บางส่วนของสัญญาณ 4K) ให้กด **Test** ที่การ์ด Output แล้วตั้ง **กว้าง/สูง (px)** และ **Offset X/Y** ให้ตรงกับ pixel map ของ processor

### 2. Live Streaming
- **OBS:** Sources → `+` → **Browser** → URL `http://<server>:3000/output/stream` ขนาด 1920×1080
  - ต้องการซ้อนสไลด์บนกล้อง: ตั้งพื้นหลังเป็น **โปร่งใส** แล้วกดค่าด่วน **PIP ขวา/ซ้าย**
- **vMix:** Add Input → **Web Browser** → ใส่ URL เดียวกัน
- **ATEM / สวิตเชอร์ฮาร์ดแวร์:** เปิด `/output/stream` เต็มจอบนจอที่สองของคอมพิวเตอร์ แล้วส่ง HDMI เข้าสวิตเชอร์

### 3. หน้าควบคุม
- คลิกสไลด์ = เตรียมไว้ที่ **Preview** → กด **TAKE** (Enter) เพื่อขึ้น **Program**
- ดับเบิลคลิก = ออกอากาศทันที หรือเปิดสวิตช์ “คลิกแล้วออกอากาศทันที”
- ดับเบิลคลิกชื่อไฟล์ในคลังเพื่อเปลี่ยนชื่อ
- ทุก Output แสดงภาพเดียวกันจาก Program แต่ Blackout / Freeze / การตั้งค่าแยกกันได้ เช่น ดับเฉพาะจอ LED ขณะที่สตรีมยังแสดงสไลด์

### พารามิเตอร์ใน URL ของ Output
ค่าที่ใส่ใน URL จะทับค่าจากหน้าควบคุม (เฉพาะจอนั้น) เช่น

```
/output/stream?background=transparent&scale=60&alignX=95&radius=16
/output/stream?clean=1        # ซ่อนข้อความแนะนำ/สถานะทั้งหมด
```

## ใช้งานจากที่ไหนก็ได้ผ่านอินเทอร์เน็ต

เซิร์ฟเวอร์ยังรันอยู่ที่เครื่องในสตูดิโอ แล้วเปิดให้เข้าจากนอกสตูดิโอผ่าน **Cloudflare Tunnel** (มี HTTPS ให้อัตโนมัติ ไม่ต้องตั้ง port-forward ที่ router)

### 1. ตั้งรหัสผ่านก่อนเสมอ

```bash
ADMIN_PASSWORD='รหัสที่เดายาก' PUBLIC_URL=https://studio.example.com ./presentation-studio
```

- หน้าควบคุมจะต้องเข้าสู่ระบบ (จำการล็อกอินไว้ 30 วัน)
- ลิงก์ของจอ output จะมีโทเคนลับต่อท้าย เช่น `https://studio.example.com/output/stream?t=…` คัดลอกได้จากการ์ด Output ในหน้าควบคุม ใส่ลิงก์นี้ใน OBS / vMix ได้เลย โทเคนนี้ดูภาพได้อย่างเดียว สั่งงานไม่ได้
- ถ้าตั้ง `PUBLIC_URL` แต่ไม่ได้ตั้งรหัสผ่าน เซิร์ฟเวอร์จะไม่ยอมเริ่ม

### 2. เปิด tunnel

ติดตั้ง `cloudflared` (https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/) แล้วเลือกแบบใดแบบหนึ่ง

**ทดลองเร็ว ไม่ต้องมีบัญชี** (ได้ลิงก์สุ่ม `*.trycloudflare.com` เปลี่ยนทุกครั้งที่เปิดใหม่)

```bash
cloudflared tunnel --url http://localhost:3000
```

**ใช้จริง โดเมนของตัวเอง** (ต้องมีบัญชี Cloudflare และโดเมนที่อยู่ใน Cloudflare)

```bash
cloudflared tunnel login
cloudflared tunnel create studio
cloudflared tunnel route dns studio studio.example.com
cloudflared tunnel run --url http://localhost:3000 studio
```

> ทางเลือกอื่น: ถ้าใช้กันในทีมอย่างเดียว ใช้ **Tailscale** เป็นวง LAN ส่วนตัวผ่านอินเทอร์เน็ตได้ โดยไม่ต้องเปิดเว็บสู่สาธารณะ

### ความปลอดภัยที่มีให้

- ล็อกอินด้วยรหัสผ่าน คุกกี้ `HttpOnly` + `SameSite=Lax` + `Secure` เมื่อใช้ผ่าน HTTPS
- ใส่รหัสผิด 10 ครั้งใน 15 นาที ระบบจะล็อก IP นั้นไว้
- กันเว็บอื่นแอบสั่งงาน (ตรวจ `Origin` ทุกคำสั่งและ WebSocket)
- เปลี่ยน `ADMIN_PASSWORD` แล้วทุกเครื่องต้องล็อกอินใหม่
- เปลี่ยนโทเคนจอ: ตั้ง `OUTPUT_TOKEN` ใหม่ หรือลบ `outputToken` ใน `data/secret.json` แล้วรีสตาร์ท (ต้องอัปเดตลิงก์ใน OBS ด้วย)
- เครื่องมือภายนอก (Companion / สคริปต์) ส่ง header `x-access-key: <รหัสผ่าน>` ได้

### ข้อจำกัดเมื่อใช้ผ่านอินเทอร์เน็ต

- Cloudflare แบบฟรีรับไฟล์อัปโหลดได้ไม่เกิน **100 MB** ต่อครั้ง ไฟล์ใหญ่กว่านั้นให้อัปโหลดจากในวง LAN ของสตูดิโอ
- จอ output โหลดสไลด์ล่วงหน้า 2 หน้าถัดไป ถ้าเน็ตช้ามากการกดข้ามหลายหน้าติดกันอาจเห็นภาพช้าลง
- ภาพที่ส่งเข้าจอ LED ควรเปิดจากเครื่องในวง LAN เสมอ (ใช้อินเทอร์เน็ตเฉพาะการควบคุม/สตรีมจากที่อื่น) เพื่อไม่ให้จอดับถ้าเน็ตหลุด

## การตั้งค่าเซิร์ฟเวอร์ (Environment variables)

| ตัวแปร | ค่าเริ่มต้น | คำอธิบาย |
|---|---|---|
| `PORT` | `3000` | พอร์ต HTTP |
| `HOST` | `0.0.0.0` | IP ที่ให้บริการ (ใช้ `127.0.0.1` ถ้าให้เข้าผ่าน tunnel อย่างเดียว) |
| `DATA_DIR` | `./data` | โฟลเดอร์เก็บไฟล์ สถานะ และ `secret.json` |
| `ADMIN_PASSWORD` | _(ไม่มี)_ | รหัสผ่านหน้าควบคุม ถ้าไม่ตั้ง ใครในวง LAN ก็ควบคุมได้ (`ACCESS_KEY` แบบเดิมยังใช้ได้) |
| `PUBLIC_URL` | _(ไม่มี)_ | ลิงก์สาธารณะ เช่น `https://studio.example.com` ใช้สร้างลิงก์จอ output |
| `OUTPUT_TOKEN` | _(สุ่มให้)_ | โทเคนในลิงก์จอ output |
| `SLIDE_WIDTH` | `1920` | ความกว้างภาพสไลด์ (ตั้ง `3840` สำหรับจอ 4K / LED ขนาดใหญ่) |
| `MAX_UPLOAD_MB` | `1024` | ขนาดไฟล์สูงสุด |
| `SOFFICE_PATH` / `PDFTOPPM_PATH` | _(ค้นหาอัตโนมัติ)_ | ระบุตำแหน่งโปรแกรมเอง |

## โครงสร้างโปรเจกต์

```
src/main.rs          เซิร์ฟเวอร์ HTTP + WebSocket (axum/tokio), อัปโหลด, คลังไฟล์
src/auth.rs          ล็อกอิน, โทเคนจอ output, กันเดารหัส/CSRF (มี unit test)
src/model.rs         สถานะ Program/Preview/Outputs และคำสั่งควบคุม (มี unit test)
src/convert.rs       แปลงไฟล์ (LibreOffice → PDF → PNG ด้วย pdftoppm)
public/login.html    หน้าเข้าสู่ระบบ
public/control.*     หน้าควบคุม (ฝังเข้าไฟล์โปรแกรมตอน build)
public/output.*      หน้าแสดงผล LED / Stream (ฝังเข้าไฟล์โปรแกรมตอน build)
data/                ไฟล์ที่อัปโหลดและสถานะ (สร้างอัตโนมัติ)
```

## ข้อจำกัด

- แก้ไฟล์ใน `public/` แล้วต้อง `cargo build` ใหม่ เพราะหน้าเว็บถูกฝังในโปรแกรม
- PPT จะถูกแปลงเป็นภาพนิ่ง — แอนิเมชัน/วิดีโอในสไลด์จะไม่เล่น (ให้แยกส่งวิดีโอผ่านสวิตเชอร์แทน)
- การแสดงผลของ PPTX ขึ้นกับ LibreOffice และฟอนต์ในเครื่อง ถ้าต้องการให้ตรงต้นฉบับที่สุด ให้ Export เป็น PDF จาก PowerPoint
