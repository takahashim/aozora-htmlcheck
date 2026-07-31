#!/usr/bin/env ruby
# 現行 aozora2 の全件出力ハッシュを取る/比較する（木化リファクタの byte 一致検証用）。

require 'digest'
require 'etc'
require 'json'
require 'open3'

HERE = File.expand_path(__dir__)
BIN = File.expand_path(
  ENV['AOZORA2'] || File.join(HERE, '..', 'aozora2', 'target', 'release', 'aozora2')
)

def hash_of(zip_path)
  out, _err, status = Open3.capture3(BIN, 'html', '--zip', zip_path, binmode: true)
  status.success? ? Digest::SHA1.hexdigest(out) : 'ERR'
end

# 変換対象の ZIP 一覧。pairs.json があればそれ、無ければ
# results-oracle.jsonl の zip 列を使う。
def zip_list
  pairs = File.join(HERE, 'pairs.json')
  return JSON.parse(File.read(pairs)).map { |p| p['zip'] } if File.exist?(pairs)

  File.readlines(File.join(HERE, 'results-oracle.jsonl')).map { |l| JSON.parse(l)['zip'] }
end

# 結果は入力順に並べる（差分を取るときに行がずれないように）。
def hash_all(zips, jobs)
  queue = Queue.new
  zips.each_with_index { |z, i| queue << [i, z] }
  hashes = Array.new(zips.size)
  workers = Array.new([jobs, zips.size].max.clamp(1, jobs)) do
    Thread.new do
      while (item = begin
        queue.pop(true)
      rescue ThreadError
        nil
      end)
        i, zip = item
        hashes[i] = hash_of(zip)
      end
    end
  end
  workers.each(&:join)
  hashes
end

def run(out_path, jobs)
  zips = zip_list
  hashes = hash_all(zips, jobs)
  File.open(out_path, 'w') do |f|
    zips.zip(hashes) { |zip, h| f.puts "#{h} #{zip}" }
  end
  warn "#{zips.size} 件 -> #{out_path}"
end

run(ARGV[0] || 'snapshot.txt', (ARGV[1] || Etc.nprocessors).to_i) if __FILE__ == $PROGRAM_NAME
