#!/usr/bin/env bash
# build เซิร์ฟเวอร์ (Rust) สำหรับ Android แล้ววางเป็น jniLibs/<abi>/libpsserver.so ให้แอปรันเป็นเซิร์ฟเวอร์ในตัว
# ต้องมี: Rust, Android NDK (ANDROID_NDK_HOME), cargo-ndk  — ใช้ใน GitHub Actions (android.yml / build.yml)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/android/app/src/main/jniLibs"
cd "$ROOT"
cargo ndk --platform 26 -t arm64-v8a -t armeabi-v7a -t x86_64 build --release --locked
for pair in "aarch64-linux-android:arm64-v8a" "armv7-linux-androideabi:armeabi-v7a" "x86_64-linux-android:x86_64"; do
  target=${pair%%:*}; abi=${pair##*:}
  mkdir -p "$OUT/$abi"
  cp "target/$target/release/presentation-studio" "$OUT/$abi/libpsserver.so"
done
ls -la "$OUT"/*/
