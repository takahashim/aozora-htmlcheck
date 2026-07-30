#!/bin/bash
# 1作品について、参照実装の出力と aozora2 の出力が最初に食い違う箇所と、
# その周辺のソーステキストを並べて表示する。個別調査用。
#
#   ./diagnose.sh <zip> [前後の文字数]
set -u
# 既定のパスはこのスクリプトの場所から解決する（cwd に依存しない）。
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
AOZORA2=${AOZORA2:-$HERE/../aozora2/target/release/aozora2}
ORACLE=${ORACLE:-$HERE/oracle}
ZIP=$1
CTX=${2:-70}
CARD=$(basename "$(dirname "$(dirname "$ZIP")")")
WORK=$(echo "$(basename "$ZIP")" | sed 's/_\(ruby\|txt\|etc\).*//')

zcat "$ORACLE/$CARD/$WORK.html.gz" > /tmp/diag_o.html 2>/dev/null || { echo "オラクルなし"; exit 1; }
"$AOZORA2" html --zip "$ZIP" > /tmp/diag_g.html

python3 - "$ZIP" "$CTX" <<'PY'
import sys, subprocess, zipfile, io

zip_path, ctx = sys.argv[1], int(sys.argv[2])
o = open('/tmp/diag_o.html','rb').read().decode('cp932','replace')
g = open('/tmp/diag_g.html','rb').read().decode('cp932','replace')

if o == g:
    print("出力は一致しています")
    raise SystemExit

# 最初に食い違う位置
i = next((k for k,(a,b) in enumerate(zip(o,g)) if a != b), min(len(o),len(g)))
print("=== 最初の相違 ===")
print("基準:", repr(o[max(0,i-ctx):i+ctx]))
print("生成:", repr(g[max(0,i-ctx):i+ctx]))

# 相違位置の直前のテキストを手がかりにソース行を探す
probe = ''.join(c for c in o[max(0,i-ctx):i] if c not in '<>"/=')[-12:].strip()
with zipfile.ZipFile(zip_path) as z:
    name = next(n for n in z.namelist() if n.lower().endswith('.txt'))
    src = z.read(name).decode('cp932','replace')
lines = src.split('\r\n')
hits = [(n+1,l) for n,l in enumerate(lines) if probe and probe in l]
print(f"\n=== ソース（手がかり: {probe!r}） ===")
for n,l in hits[:2]:
    print(f"{n}: {l[:220]}")
if not hits:
    print("（手がかりでは見つかりませんでした）")
PY
