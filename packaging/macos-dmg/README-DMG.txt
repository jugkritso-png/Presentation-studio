Presentation Studio สำหรับ macOS (ใช้ได้ทั้ง Mac ชิป M และ Intel)
================================================================

1) ติดตั้ง
   ลาก "Presentation Studio" ไปวางที่ Applications

2) เปิดครั้งแรก
   ใน Applications คลิกขวาที่ Presentation Studio › Open › Open
   (macOS เตือนครั้งแรกเพราะแอปยังไม่ได้เซ็นด้วยใบรับรอง Apple — ครั้งต่อไปดับเบิลคลิกได้ตามปกติ)
   ถ้ายังเปิดไม่ได้: System Settings › Privacy & Security › เลื่อนลงแล้วกด "Open Anyway"

   แอปจะเปิดหน้าต่าง Terminal ที่รันเซิร์ฟเวอร์ และเปิดหน้าควบคุมในเบราว์เซอร์ให้เอง (http://localhost:3000)
   ปิดโปรแกรม: ปิดหน้าต่าง Terminal นั้น (หรือกด Ctrl+C)

3) เครื่องมือแปลงไฟล์ (ทำครั้งเดียว) — ติดตั้งด้วย Homebrew (https://brew.sh) ใน Terminal:
     brew install --cask libreoffice     (เปิด PowerPoint)
     brew install poppler ffmpeg         (PDF และวิดีโอ)

4) เปิดจอ LED / Live Stream / จอผู้พูด / รีโมต
   คัดลอกลิงก์จากแผง Outputs ในหน้าควบคุม ไปเปิดบนเครื่องที่ต่อจอ หรือใส่ใน OBS (Browser Source)
   แอป Android ในวง Wi-Fi เดียวกันจะค้นหาเครื่อง Mac นี้เจอเอง (ถ้า macOS ถามเรื่องการเชื่อมต่อเครือข่ายให้กด Allow)

ไฟล์ที่อัปโหลดเก็บที่: ~/Library/Application Support/Presentation Studio
คู่มือเต็ม: https://github.com/jugkritso-png/Presentation-studio
