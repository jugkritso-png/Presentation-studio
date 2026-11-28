@echo off
chcp 65001 >nul
echo ติดตั้งเครื่องมือสำหรับ Presentation Studio ด้วย winget
echo.
where winget >nul 2>nul || (echo ไม่พบ winget - ติดตั้ง "App Installer" จาก Microsoft Store ก่อน & pause & exit /b 1)
winget install -e --id TheDocumentFoundation.LibreOffice --accept-source-agreements --accept-package-agreements
winget install -e --id oschwartz10612.Poppler --accept-source-agreements --accept-package-agreements
winget install -e --id Gyan.FFmpeg --accept-source-agreements --accept-package-agreements
echo.
echo เสร็จแล้ว - ปิดหน้าต่างนี้ แล้วดับเบิลคลิก presentation-studio.exe
echo (ถ้าโปรแกรมยังหาเครื่องมือไม่เจอ ให้ปิดแล้วเปิดใหม่ หรือรีสตาร์ทเครื่องหนึ่งครั้ง)
pause
