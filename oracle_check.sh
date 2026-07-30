#!/bin/bash
# 公開HTMLがオラクルとして信頼できるかを確かめる。
# 参照実装 aozora2html（Ruby）で同じZIPを変換し、公開HTMLと一致するかを見る。
# 一致しないなら、その公開HTMLは古い版の生成器で作られている＝オラクルにできない。
set -u
# 既定のパスはこのスクリプトの場所から解決する（cwd に依存しない）。
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
RUBY_IMPL=${RUBY_IMPL:-$HERE/../aozora2html}

if [ ! -d "$RUBY_IMPL" ]; then
  echo "参照実装が見つかりません: $RUBY_IMPL（RUBY_IMPL で指定できます）" >&2
  exit 1
fi
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

check() {
  local zip=$1 html=$2 dir
  dir=$(mktemp -d -p "$WORK")
  unzip -o -q "$zip" -d "$dir" 2>/dev/null || { echo "UNZIP_FAIL"; return; }
  local txt
  txt=$(find "$dir" -iname '*.txt' | head -1)
  [ -n "$txt" ] || { echo "NO_TXT"; return; }
  ( cd "$RUBY_IMPL" && ruby -Ilib bin/aozora2html "$txt" "$dir/out.html" ) >/dev/null 2>&1 \
    || { echo "RUBY_FAIL"; rm -rf "$dir"; return; }
  if cmp -s "$dir/out.html" "$html"; then echo "SAME"; else echo "DIFF"; fi
  rm -rf "$dir"
}

export -f check
export WORK RUBY_IMPL
check "$1" "$2"
