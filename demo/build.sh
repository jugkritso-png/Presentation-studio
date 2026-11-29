#!/usr/bin/env bash
# สร้างเว็บเดโม (static) สำหรับ GitHub Pages
#   demo/build.sh [โฟลเดอร์ผลลัพธ์=site]
# ต้องมี: โปรแกรมที่ build แล้ว (cargo build --release), LibreOffice, poppler, ffmpeg, python-pptx
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=$(realpath -m "${1:-$ROOT/site}")
BIN=${BIN:-$ROOT/target/release/presentation-studio}
PORT=${PORT:-38123}
B="http://127.0.0.1:$PORT"
DATA=$(mktemp -d)

[ -x "$BIN" ] || { echo "ไม่พบ $BIN — รัน cargo build --release ก่อน"; exit 1; }
[ -d "$ROOT/demo/samples" ] || python3 "$ROOT/demo/make_samples.py" "$ROOT/demo/samples"

NO_BROWSER=1 DATA_DIR="$DATA" PORT=$PORT HOST=127.0.0.1 "$BIN" > "$DATA/server.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true; rm -rf "$DATA"' EXIT
for _ in $(seq 50); do curl -fs "$B/api/info" >/dev/null && break; sleep 0.2; done

echo "▸ แปลงไฟล์ตัวอย่างด้วยโปรแกรมจริง"
args=()
for f in "$ROOT"/demo/samples/*; do args+=(-F "files=@$f"); done
curl -fs "${args[@]}" "$B/api/presentations" >/dev/null
for _ in $(seq 120); do
  pending=$(curl -fs "$B/api/presentations" | python3 -c "import json,sys; print(sum(p['status']=='processing' for p in json.load(sys.stdin)))")
  [ "$pending" = "0" ] && break; sleep 1
done
curl -fs "$B/api/presentations" | python3 -c "
import json,sys
bad=[p['name'] for p in json.load(sys.stdin) if p['status']!='ready']
sys.exit('แปลงไม่สำเร็จ: '+', '.join(bad) if bad else 0)"

echo "▸ สร้าง Playlist"
ids=$(curl -fs "$B/api/presentations" | python3 -c "
import json,sys
order=['Opening','Sponsor','Highlight']
lib={p['name']:p['id'] for p in json.load(sys.stdin)}
print(json.dumps([lib[n] for n in order]))")
curl -fs -H 'content-type: application/json' -d "{\"name\":\"ช่วงพักเบรก\",\"items\":$ids}" "$B/api/playlists" >/dev/null

echo "▸ ประกอบเว็บ → $OUT"
rm -rf "$OUT"; mkdir -p "$OUT/media" "$OUT/demo-data"
curl -fs "$B/api/presentations" | python3 -c "
import json,sys,time
items=json.load(sys.stdin)
# หน้าเว็บแสดงสด (ไฟล์อยู่ในเว็บเดโมเอง)
items.append({'id':'livevote01','name':'ผลโหวตสด (หน้าเว็บ)','originalName':'live-sample.html','type':'web','size':0,'status':'ready',
  'pages':1,'createdAt':int(time.time()*1000)-1000,'error':None,'width':0,'height':0,'videos':[],'warnings':[],'rev':0,
  'link':{'url':'live-sample.html','mode':'live','source':'หน้าเว็บ','liveKind':'web','embedUrl':'live-sample.html','sync':False,'lastChecked':0,'updatePending':False}})
for p in items:
  if p['type']=='playlist': p['playlist']['endMode']='continue'; p['playlist']['loop']=True
json.dump(items, open('$OUT/demo-data/library.json','w'), ensure_ascii=False)"
for d in "$DATA"/presentations/*/; do
  id=$(basename "$d")
  [ -d "$d/slides" ] && { mkdir -p "$OUT/media/$id"; cp "$d"/slides/slide-* "$d"/slides/thumb-* "$OUT/media/$id/" 2>/dev/null || true; cp "$d"/slides/video-* "$OUT/media/$id/" 2>/dev/null || true; }
done

cp "$ROOT"/public/*.js "$ROOT"/public/*.css "$OUT/"
cp "$ROOT"/demo/demo.js "$ROOT"/demo/demo-server.js "$ROOT"/demo/demo.css "$ROOT"/demo/live-sample.html "$OUT/"
inject='<link rel="stylesheet" href="demo.css">\n<script src="demo.js"></script>'
sed -e 's#/static/##g' -e "s#</title>#</title>\n$inject#" "$ROOT/public/control.html" > "$OUT/index.html"
sed -e 's#/static/##g' -e "s#</title>#</title>\n$inject#" "$ROOT/public/output.html" > "$OUT/output.html"
sed -e 's#/static/##g' -e "s#</title>#</title>\n$inject#" "$ROOT/public/presenter.html" > "$OUT/presenter.html"
sed -e 's#/static/##g' -e "s#</title>#</title>\n$inject#" "$ROOT/public/remote.html" > "$OUT/remote.html"
sed -e 's#/static/##g' -e "s#</title>#</title>\n$inject#" "$ROOT/public/lite.html" > "$OUT/lite.html"
# QR ของลิงก์รีโมตบนเว็บเดโม (สร้างด้วยโปรแกรมจริง)
curl -fs --get --data-urlencode "text=${DEMO_URL:-https://jugkritso-png.github.io/Presentation-studio/}remote.html" "$B/api/qr" > "$OUT/demo-data/remote-qr.svg"
touch "$OUT/.nojekyll"
echo "✔ เว็บเดโมพร้อม: $OUT ($(du -sh "$OUT" | cut -f1))"
