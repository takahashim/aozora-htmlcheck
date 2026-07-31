#!/usr/bin/env ruby
# results.jsonl を参照 HTML の世代で切り分けて集計する。
#
# 青空文庫の公開 HTML は生成時期によって外枠のテンプレートが違う。
# 旧世代の参照と比べても aozora2 の変換品質は測れないので、
# 世代を分けたうえで本文まわりの一致率と差分クラスタを出す。

require 'json'

PATH = ARGV[0] || 'results.jsonl'
ROWS = File.readlines(PATH).map { |line| JSON.parse(line) }
ROWS.each { |r| r['diffs'] ||= [] }

BODY_REGIONS = %w[
  main_text
  bibliographical_information
  notation_notes
  after_text
].freeze

# 参照 HTML のテンプレート世代。div.metadata が生成側にしかなければ旧世代。
def generation(row)
  return 'current' if row['status'] == 'exact'
  return 'legacy-handmade' unless row['doctype_equal']
  return 'old' if row.dig('regions', 'metadata', 'presence') == 'generated_only'

  'current'
end

def shorten(path)
  path.gsub(/\[\d+\]/, '')
      .sub('html > body > div.', '')
      .sub('html > body > ', '')
      .sub('html > head > ', 'head/')
end

def signature(diff)
  key = [diff['kind'], shorten(diff['path'])]
  diff['attr'] ? key + [diff['attr']] : key
end

def pct(num, den)
  den.zero? ? '     -' : format('%6.2f%%', num * 100.0 / den)
end

def region_counts(rows, region)
  present = rows.select { |r| r.dig('regions', region, 'presence') != 'absent' }
  [present.count { |r| r['regions'][region]['equal'] }, present.size]
end

def print_generation(name, rows)
  status = Hash.new(0)
  rows.each { |r| status[r['status']] += 1 }
  ok = status['exact'] + status['equivalent']

  puts "## #{name}: #{rows.size} 件"
  puts format('  バイト一致    %6d  %s', status['exact'], pct(status['exact'], rows.size))
  puts format('  構造的に等価  %6d  %s', status['equivalent'], pct(status['equivalent'], rows.size))
  puts format('  合格計        %6d  %s', ok, pct(ok, rows.size))
  BODY_REGIONS.each do |region|
    eq, total = region_counts(rows, region)
    puts format('    %-30s %6d/%-6d %s', region, eq, total, pct(eq, total))
  end
  puts
end

# 出現順を保ったまま件数の多い順に並べる（同数なら先に出たものが先）。
def most_common(counter, limit)
  counter.to_a.each_with_index.sort_by { |(_, n), i| [-n, i] }.first(limit).map(&:first)
end

def print_clusters(rows)
  puts "# 現行テンプレの参照で不一致の #{rows.size} 件: 差分クラスタ"
  puts
  clusters = Hash.new(0)
  rows.each { |r| clusters[r['diffs'].map { |d| signature(d) }.uniq.sort] += 1 }

  cumulative = 0
  most_common(clusters, 15).each do |sig, n|
    cumulative += n
    puts "#{format('%5d', n)} 件 (累積 #{pct(cumulative, rows.size)})"
    sig.first(4).each do |s|
      attr = s.size > 2 ? " @#{s[2]}" : ''
      puts "        #{s[0].ljust(13)} #{s[1]}#{attr}"
    end
    puts "        … 他 #{sig.size - 4} 種" if sig.size > 4
    puts
  end
end

def main
  groups = Hash.new { |h, k| h[k] = [] }
  ROWS.each { |r| groups[generation(r)] << r }

  puts "# 参照 HTML の世代別集計 (#{ROWS.size} 件)"
  puts
  %w[current old legacy-handmade].each do |name|
    rows = groups[name]
    print_generation(name, rows) unless rows.empty?
  end

  print_clusters(groups['current'].select { |r| r['status'] == 'different' })
end

main if __FILE__ == $PROGRAM_NAME
