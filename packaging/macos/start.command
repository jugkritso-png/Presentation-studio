#!/bin/bash
# ดับเบิลคลิก (หรือคลิกขวา → Open ครั้งแรก) เพื่อเปิด Presentation Studio
cd "$(dirname "$0")"
xattr -dr com.apple.quarantine . 2>/dev/null
chmod +x ./presentation-studio
./presentation-studio
