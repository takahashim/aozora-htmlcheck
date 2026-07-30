#!/bin/bash
# 参照実装 aozora2html（Ruby）の出力をオラクルとして生成し、キャッシュする。
#
# 公開HTMLは生成された時期がまちまちで、現行の aozora2html で作り直しても
# 4割しか一致しない（oracle_check.sh で確認できる）。つまり公開HTMLは
# 「現行の仕様どおりに変換できているか」の判定基準にはならない。
# aozora2 が再現すべきなのは参照実装の出力なので、それを作って基準にする。
#
#   ./build_oracle.sh [出力先ディレクトリ] [並列数]
#
# 出力は <出力先>/<card>/<work>.html.gz。既にあるものは飛ばすので再実行できる。
set -u
# 既定のパスはこのスクリプトの場所から解決する（cwd に依存しない）。
# 隣り合わせの配置を前提にし、違う場所なら環境変数で上書きする。
#   aozora/
#     aozora-htmlcheck/   ← このリポジトリ
#     aozora2html/        ← 参照実装（RUBY_IMPL）
#     aozorabunko/        ← 書庫（CARDS）
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
OUT=${1:-oracle}
JOBS=${2:-$(nproc)}
CARDS=${CARDS:-$HERE/../aozorabunko/cards}
RUBY_IMPL=${RUBY_IMPL:-$HERE/../aozora2html}

if [ ! -d "$RUBY_IMPL" ]; then
  echo "参照実装が見つかりません: $RUBY_IMPL（RUBY_IMPL で指定できます）" >&2
  exit 1
fi
if [ ! -d "$CARDS" ]; then
  echo "書庫が見つかりません: $CARDS（CARDS で指定できます）" >&2
  exit 1
fi

RUBY_IMPL=$(cd "$RUBY_IMPL" && pwd)
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)

generate() {
  local zip=$1 card=$2 work=$3
  local dest="$OUT/$card/$work.html.gz"
  [ -s "$dest" ] && return 0
  mkdir -p "$OUT/$card"
  local dir
  dir=$(mktemp -d) || return 1
  if unzip -o -q "$zip" -d "$dir" 2>/dev/null; then
    local txt
    txt=$(find "$dir" -iname '*.txt' | head -1)
    if [ -n "$txt" ] && ( cd "$RUBY_IMPL" && ruby -Ilib bin/aozora2html "$txt" "$dir/out.html" ) >/dev/null 2>&1; then
      gzip -c "$dir/out.html" > "$dest"
    fi
  fi
  rm -rf "$dir"
}
export -f generate
export OUT RUBY_IMPL

# (zip, card, work) の一覧はチェッカーと同じ規則で作る
./target/release/aozora-htmlcheck --cards "$CARDS" --list-pairs \
  | xargs -P "$JOBS" -n 3 bash -c 'generate "$0" "$1" "$2"'

echo "生成済み: $(find "$OUT" -name '*.html.gz' | wc -l) 件 → $OUT"
