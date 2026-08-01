#!/usr/bin/env ruby
# results.jsonl の不一致作品について「元テキスト / 参照 / 我々」を並べた
# 症状レポートを作る。diagnose.sh を全件に掛けたものに相当する。
#
#   ruby defects.rb [results.jsonl] > remaining_defects_report.md
#
# 既定では main_text が不一致の作品だけを対象にする（枠だけの差は除く）。
# REGION=all で全不一致作品、CTX=数値 で前後の表示文字数を変えられる。

require 'json'
require 'open3'

# 作品ごとの判定。差分を 1 件ずつ追って分類した結果を、生成のたびに再掲する
# （レポートは自動生成なので、手で書き足すと次の生成で消える）。
#
# 参照実装は「1 ソース行につき 1 つの \r\n」を出す逐次モデルで、閉じ忘れ・
# 閉じすぎや、入れ子の記法での本文脱落が起きる。それらに追随すると**我々の出力の
# 方が壊れる**ので追随しない。
VERDICTS = {
  '1213' => ['意図的な差',
             '左ルビを木に持つようにしたので前方参照の探索が透過する。同じ行に ' \
             '「は尚ほ」「も」「に」と白丸傍点が並ぶ中で参照は「せれんとする乎」だけ ' \
             '解決に失敗するが、これは左注記の退避が探索を切る副作用。こちらを採る'],
  '5068' => ['参照が不正な HTML', 'div 不均衡（参照が閉じない）'],
  '2025' => ['参照が不正な HTML', 'div 不均衡（参照が閉じない）'],
  '42415' => ['参照が不正な HTML', 'div 不均衡（参照が閉じない）'],
  '43672' => ['参照が不正な HTML', 'div 不均衡（参照が閉じない）'],
  '54444' => ['参照が不正な HTML', 'div 不均衡（参照が余分に閉じる）'],
  '2665' => ['参照が不正な HTML',
             '注記の中に割り注が入れ子（［＃著者所蔵の…［＃ここから割り注］…］）。' \
             '参照は本文「其惟王位在徳元」を文書から落とし、該当行に開きの無い ' \
             '</span> だけを残す（開き 0・閉じ 1）。我々は本文を保ちタグも均衡'],
  '58400' => ['参照が不正な HTML',
              '注記のルビ文字列に外字注記が入れ子（「※［＃「尸＋鳥」…］鳩」の注記）。' \
              '参照は親文字「すはどり」もルビ「鳩」も落とし alt="※()" になる'],
  '58401' => ['参照が不正な HTML', '58400 と同じ（北越雪譜二編）'],
  '62685' => ['参照が不正な HTML',
              'タグ交差。参照は <ruby><rb><span dir="ltr">i</rb></ruby></span> と ' \
              '<rb> と <span> を交差させる']
}.freeze

HERE = File.expand_path(__dir__)
ORACLE = ENV['ORACLE'] || File.join(HERE, 'oracle')
AOZORA2 = ENV['AOZORA2'] || File.join(HERE, '..', 'aozora2', 'target', 'release', 'aozora2')
CTX = (ENV['CTX'] || 110).to_i
SJIS = 'Windows-31J'

def to_text(bytes)
  bytes.dup.force_encoding(SJIS).encode('UTF-8', invalid: :replace, undef: :replace)
end

def oracle_html(zip)
  card = File.basename(File.dirname(File.dirname(zip)))
  work = File.basename(zip).sub(/_(ruby|txt|etc).*/, '')
  path = File.join(ORACLE, card, "#{work}.html.gz")
  return nil unless File.exist?(path)

  out, = Open3.capture2('zcat', path, binmode: true)
  to_text(out)
end

def generated_html(zip)
  out, = Open3.capture2(AOZORA2, 'html', '--zip', zip, binmode: true)
  to_text(out)
end

def source_lines(zip)
  names, = Open3.capture2('unzip', '-Z1', zip)
  name = names.lines.map(&:chomp).find { |n| n.downcase.end_with?('.txt') }
  src, = Open3.capture2('unzip', '-p', zip, name, binmode: true)
  [name, to_text(src).split("\r\n", -1)]
end

# 相違位置の直前のテキストを手がかりにソース行を探す。HTML タグを落として
# 素の文字だけにし、その末尾を本文から検索する（diagnose.sh と同じ手口）。
def probe_source(lines, before)
  head = before.gsub(/<[^>]*>/, '').delete('　 ')
  return nil if head.empty?

  key = head.length > 14 ? head[-14..] : head
  loop do
    hit = lines.each_with_index.find { |l, _| l.delete('　 ').include?(key) }
    return [hit[1] + 1, hit[0]] if hit
    return nil if key.length <= 5

    key = key[1..]
  end
end

def first_diff(oracle, generated)
  n = [oracle.length, generated.length].min
  i = (0...n).find { |k| oracle[k] != generated[k] } || n
  from = [0, i - CTX].max
  [from, i]
end

def report(row)
  zip = row['zip']
  oracle = oracle_html(zip)
  return nil unless oracle

  generated = generated_html(zip)
  return nil if oracle == generated

  from, i = first_diff(oracle, generated)
  name, lines = source_lines(zip)
  found = probe_source(lines, oracle[from...i])

  {
    work: File.basename(zip).sub(/_(ruby|txt|etc).*/, ''),
    zip: zip,
    txt: name,
    line_no: found&.first,
    line: found&.last,
    oracle: oracle[from...(i + CTX)],
    generated: generated[from...(i + CTX)],
    diff_count: (row['diffs'] || []).size
  }
end

def main
  rows = File.readlines(ARGV[0] || 'results.jsonl').map { |l| JSON.parse(l) }
  targets = rows.select do |r|
    next false unless r['status'] == 'different'

    ENV['REGION'] == 'all' || r.dig('regions', 'main_text', 'equal') == false
  end

  puts '# aozora2 残存不具合 症状レポート'
  puts
  exact = rows.count { |r| r['status'] == 'exact' }
  puts "- byte-exact **#{exact} / #{rows.size}**、`different` **#{rows.count { |r| r['status'] == 'different' }}件**"
  puts "- 本レポートの対象: #{ENV['REGION'] == 'all' ? '全不一致' : 'main_text 不一致'} #{targets.size} 件"
  puts '- 各項目: **元**(ソース行番号:本文) / **参照**(oracle) / **我々**(aozora2)'
  puts "- 参照/我々は最初の相違文字を中心に ±#{CTX} 文字。"
  puts
  tally = targets.map { |r| VERDICTS.dig(r['work'], 0) || '未分類' }.tally
  puts '## 判定の内訳'
  puts
  puts '| 分類 | 件数 |'
  puts '|---|---|'
  tally.sort_by { |_, v| -v }.each { |k, v| puts "| #{k} | #{v} |" }
  puts
  if tally.key?('未分類')
    puts '未分類の作品は差分を追って VERDICTS に足すこと。'
  else
    puts '**我々の未対応は 0 件。** 参照実装に追随できる範囲では上限に達している' \
         '（比較できない作品はオラクルが無いもので、この表には出ない）。'
  end
  puts

  targets.each do |row|
    r = report(row)
    next unless r

    puts "## #{r[:work]}　(差分 #{r[:diff_count]} 種)"
    puts "- **ファイル**: `#{r[:zip]}` → `#{r[:txt]}`"
    if (verdict = VERDICTS[r[:work]])
      puts "- **判定**: #{verdict[0]} — #{verdict[1]}"
    end
    if r[:line_no]
      puts "- **元(#{r[:line_no]})**: `#{r[:line][0, 300]}`"
    else
      puts '- **元**: (構造境界差：ブロック終端/表/外字一覧など単一行に対応しない)'
    end
    puts "- **参照**: `#{r[:oracle]}`"
    puts "- **我々**: `#{r[:generated]}`"
    puts
  end
end

main if __FILE__ == $PROGRAM_NAME
