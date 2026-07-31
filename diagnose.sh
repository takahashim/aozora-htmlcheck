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

ruby - "$ZIP" "$CTX" <<'RB'
# ZIP の読み出しは Ruby 標準添付に無いので unzip に任せる
# （build_oracle.sh / oracle_check.sh も unzip を使う）。
require 'open3'

SJIS = 'Windows-31J'
zip_path, ctx = ARGV[0], ARGV[1].to_i

def to_text(bytes)
  bytes.dup.force_encoding(SJIS).encode('UTF-8', invalid: :replace, undef: :replace)
end

o = to_text(File.binread('/tmp/diag_o.html'))
g = to_text(File.binread('/tmp/diag_g.html'))

if o == g
  puts '出力は一致しています'
  exit
end

# 最初に食い違う位置
i = (0...[o.length, g.length].min).find { |k| o[k] != g[k] } || [o.length, g.length].min
from = [0, i - ctx].max
puts '=== 最初の相違 ==='
puts "基準: #{o[from...(i + ctx)].inspect}"
puts "生成: #{g[from...(i + ctx)].inspect}"

# 相違位置の直前のテキストを手がかりにソース行を探す
head = o[from...i].delete('<>"/=')
probe = (head.length > 12 ? head[-12..] : head).strip

names, = Open3.capture2('unzip', '-Z1', zip_path)
name = names.lines.map(&:chomp).find { |n| n.downcase.end_with?('.txt') }
src, = Open3.capture2('unzip', '-p', zip_path, name, binmode: true)
lines = to_text(src).split("\r\n", -1)

hits = lines.each_with_index.filter_map { |l, n| [n + 1, l] if !probe.empty? && l.include?(probe) }
puts
puts "=== ソース（手がかり: #{probe.inspect}） ==="
hits.first(2).each { |n, l| puts "#{n}: #{l[0, 220]}" }
puts '（手がかりでは見つかりませんでした）' if hits.empty?
RB
