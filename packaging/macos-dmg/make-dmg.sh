#!/usr/bin/env bash
# สร้าง "Presentation Studio.app" (Universal: Apple Silicon + Intel) แล้วแพ็กเป็นไฟล์ .dmg
#   packaging/macos-dmg/make-dmg.sh <binary-arm64> <binary-x86_64> <out.dmg>
# ต้องรันบน macOS (ใช้ lipo, sips, iconutil, codesign, hdiutil) — ใช้ใน GitHub Actions (build.yml)
set -euo pipefail
ARM=$1; X86=$2; OUT=$3
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE="$ROOT/packaging/macos-dmg"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
WORK=$(mktemp -d)
APP="$WORK/stage/Presentation Studio.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

# โปรแกรมเซิร์ฟเวอร์ตัวเดียวใช้ได้ทั้ง Mac ชิป M และ Intel
lipo -create "$ARM" "$X86" -output "$APP/Contents/Resources/presentation-studio"
chmod +x "$APP/Contents/Resources/presentation-studio"
lipo -info "$APP/Contents/Resources/presentation-studio"
echo "▸ ไอคอน"

# ไอคอน
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$HERE/AppIcon-1024.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d "$HERE/AppIcon-1024.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Presentation Studio</string>
  <key>CFBundleDisplayName</key><string>Presentation Studio</string>
  <key>CFBundleIdentifier</key><string>studio.presentation.server</string>
  <key>CFBundleExecutable</key><string>launcher</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# ตัวเปิดแอป: ถ้าเซิร์ฟเวอร์ทำงานอยู่แล้วแค่เปิดหน้าควบคุม ไม่อย่างนั้นเปิดหน้าต่าง Terminal ที่รันเซิร์ฟเวอร์ (ปิดหน้าต่าง = ปิดโปรแกรม)
cat > "$APP/Contents/MacOS/launcher" <<'SH'
#!/bin/bash
RES="$(cd "$(dirname "$0")/../Resources" && pwd)"
PORT="${PORT:-3000}"
if curl -fsS -m 2 "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1; then
  open "http://localhost:$PORT/"
else
  open -a Terminal "$RES/run.command"
fi
SH
cat > "$APP/Contents/Resources/run.command" <<'SH'
#!/bin/bash
# Presentation Studio — ปิดหน้าต่างนี้ (หรือกด Ctrl+C) เพื่อปิดโปรแกรม
RES="$(cd "$(dirname "$0")" && pwd)"
export DATA_DIR="${DATA_DIR:-$HOME/Library/Application Support/Presentation Studio}"
mkdir -p "$DATA_DIR"
# เครื่องมือแปลงไฟล์จาก Homebrew / LibreOffice
export PATH="/opt/homebrew/bin:/usr/local/bin:/Applications/LibreOffice.app/Contents/MacOS:$PATH"
printf '\033]0;Presentation Studio\007'
exec "$RES/presentation-studio"
SH
chmod +x "$APP/Contents/MacOS/launcher" "$APP/Contents/Resources/run.command"

# เซ็นแบบ ad-hoc (ไม่มีใบรับรอง Apple Developer: ครั้งแรกต้องคลิกขวา › Open)
echo "▸ เซ็นแอป"
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

# หน้าต่างของ .dmg: แอป + ทางลัดไป Applications + คู่มือ
ln -s /Applications "$WORK/stage/Applications"
cp "$HERE/README-DMG.txt" "$WORK/stage/อ่านก่อนติดตั้ง.txt"
# hdiutil บนเครื่อง build บางครั้งติด "Resource busy" — ลองใหม่สูงสุด 3 ครั้ง
for attempt in 1 2 3; do
  # จำกัดเวลา 5 นาทีต่อครั้ง (บางครั้ง hdiutil ค้างโดยไม่ตอบ) — macOS ไม่มีคำสั่ง timeout จึงใช้ perl alarm
  echo "▸ hdiutil create (ครั้งที่ $attempt)"
  if perl -e 'alarm 300; exec @ARGV' hdiutil create -verbose -volname "Presentation Studio $VERSION" -srcfolder "$WORK/stage" -fs HFS+ -format UDZO -ov "$OUT"; then break; fi
  hdiutil info | grep -i "Presentation Studio" -A2 || true
  for d in $(hdiutil info | awk '/Presentation Studio/{print $1}' | grep '^/dev/'); do hdiutil detach -force "$d" || true; done
  [ "$attempt" = 3 ] && { echo "สร้าง .dmg ไม่สำเร็จ"; exit 1; }
  echo "ลองสร้าง .dmg ใหม่ (ครั้งที่ $((attempt + 1)))"; sleep 10
done
echo "▸ ตรวจไฟล์ .dmg"
perl -e 'alarm 120; exec @ARGV' hdiutil verify "$OUT"
ls -la "$OUT"
