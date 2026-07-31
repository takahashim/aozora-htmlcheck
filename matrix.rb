#!/usr/bin/env ruby
# 記法 × 文脈の組み合わせを総当たりして、参照実装との Shift_JIS バイト一致を確かめる。
#
# オラクル（実文書 17,509 件）が守れるのは「コーパスに出てくる組み合わせ」だけで、
# 実際に見つかる不具合はそこに無い組み合わせに集中している。たとえば
# 「後方参照形の罫囲みを、ぶら下げブロックの中に置く」は全書庫で 0 件だが、
# 参照実装とは食い違っていた。この表はその空白を端から埋める。
#
#     ./matrix.rb                # 全セル
#     ./matrix.rb --filter 傍点  # 名前で絞る
#     ./matrix.rb --keep         # 食い違ったセルの入力/出力を残す
#
# 判定は docs/spec-encoding.md §8.1 の定義どおり **Shift_JIS のバイト列**で行う。
#
# 参照実装は不正な入力で停止する（「処理を停止します」）。その入力には正解が
# 存在しないので skip として数え、不一致には数えない。

require 'etc'
require 'fileutils'
require 'open3'
require 'optparse'
require 'tmpdir'

# 既定のパスはこのファイルの場所から解決する（cwd に依存しない）。隣り合わせの
# 配置を前提にし、違う場所なら環境変数 RUBY_IMPL / AOZORA2 で上書きする。
#
#   aozora/
#     aozora-htmlcheck/   ← このリポジトリ
#     aozora2html/        ← 参照実装（RUBY_IMPL）
#     aozora2/            ← 本実装（AOZORA2 はその release バイナリ）
HERE = File.expand_path(__dir__)
RUBY_IMPL = File.expand_path(ENV['RUBY_IMPL'] || File.join(HERE, '..', 'aozora2html'))
AOZORA2 = File.expand_path(
  ENV['AOZORA2'] || File.join(HERE, '..', 'aozora2', 'target', 'release', 'aozora2')
)
# AOZORA2 は <aozora2>/target/release/aozora2 なので 3 つ上がクレートのルート。
AOZORA2_ROOT = File.expand_path(File.join(AOZORA2, '..', '..', '..'))
COMMAND_TABLE = File.join(AOZORA2_ROOT, 'crates', 'aozora-core', 'data', 'command_table.tsv')

# 本文の Shift_JIS。参照実装が読み書きするのと同じ対応表（CP932）で扱う。
SJIS = 'Windows-31J'.freeze

# ---------------------------------------------------------------------------
# 記法（本文に置く断片）
# ---------------------------------------------------------------------------

# `command_table.tsv` から装飾記法を範囲形・後方参照形の両方で作る。
#
# 表を読むので、参照実装が記法を増やしたらスナップショットを取り直すだけで
# この表も広がる（手書きの一覧を別に持たない）。
def style_notations
  File.read(COMMAND_TABLE, encoding: 'UTF-8').lines.flat_map do |line|
    next [] if line.start_with?('#') || line.strip.empty?

    word = line.split("\t").first
    [
      ["#{word}:範囲", "［＃#{word}］あいう［＃#{word}終わり］"],
      ["#{word}:後方", "あいう［＃「あいう」に#{word}］"]
    ]
  end
end

# 構造・インライン系の記法。範囲形と後方参照形で挙動が分かれるものは両方置く。
OTHER_NOTATIONS = [
  ['ルビ', '東京《とうきょう》'],
  ['ルビ:親文字指定', '｜東京《とうきょう》'],
  ['ルビ:左', '東京《とうきょう》［＃「東京」の左に「とうきょう」のルビ］'],
  ['外字:JIS', '※［＃「口＋世」、第3水準1-15-6］'],
  ['外字:U+', '※［＃ゴシック体のハ、U+2F0B］'],
  ['外字:未解決', '※［＃「謎の字」］'],
  ['アクセント', "〔e'〕"],
  ['濁点付き片仮名', 'ワ゛［＃1-7-82］'],
  ['返り点', '［＃レ］'],
  ['訓点送り仮名', '［＃（し）］'],
  ['画像', '［＃挿絵（fig1_1.png、横100×縦200）入る］'],
  ['注記', '［＃なにかの注記］'],
  ['くの字点', 'あい／＼うえ'],
  ['縦中横:範囲', '［＃縦中横］32［＃縦中横終わり］'],
  ['縦中横:後方', '32［＃「32」は縦中横］'],
  ['罫囲み:範囲', '［＃罫囲み］あいう［＃罫囲み終わり］'],
  ['罫囲み:後方', 'あいう［＃「あいう」は罫囲み］'],
  ['横組み:範囲', '［＃横組み］あいう［＃横組み終わり］'],
  ['横組み:後方', 'あいう［＃「あいう」は横組み］'],
  ['キャプション:範囲', '［＃キャプション］あいう［＃キャプション終わり］'],
  ['キャプション:後方', 'あいう［＃「あいう」はキャプション］'],
  ['割書:範囲', '［＃割書］あいう［＃割書終わり］'],
  ['中見出し:範囲', '［＃中見出し］あいう［＃中見出し終わり］'],
  ['中見出し:後方', 'あいう［＃「あいう」は中見出し］'],
  ['同行大見出し:後方', 'あいう［＃「あいう」は同行大見出し］'],
  ['窓中見出し:後方', 'あいう［＃「あいう」は窓中見出し］'],
  ['大きな文字:範囲', '［＃２段階大きな文字］あいう［＃２段階大きな文字終わり］'],
  ['小さな文字:後方', 'あいう［＃「あいう」は１段階小さな文字］'],
  ['行単位字下げ', '［＃２字下げ］あいう'],
  ['地付き', 'あいう［＃地付き］'],
  ['字上げ', 'あいう［＃３字上げ］'],
  ['割り注', '［＃割り注］あいう［＃割り注終わり］'],
  ['注記ルビ', 'すはどり［＃「すはどり」に「※［＃「叟」、第3水準1-14-84］鳩」の注記］'],
  ['傍記', 'あ［＃「あ」に「※」の傍記］'],
  ['左注記', 'あいう［＃「あいう」の左に「ちゅう」の注記］']
].freeze

# ---------------------------------------------------------------------------
# パラメータの境界値（記法そのものではなく、記法が取る数値・レベルの振れ）
# ---------------------------------------------------------------------------

# 幅・段階の書き方。参照は convert_japanese_number で全角・漢数字を均してから
# 数を取るので、表記のゆれがそのまま挙動の差になる（extract_level に不具合があった）。
NUMERALS = ['', '0', '１', '2', '５', '９', '10', '１２', '一', '五', '十', '十二', '二十', '二十三'].freeze

# 幅・段階を取る記法を、数の書き方ぶんだけ並べる。
def numeric_notations
  out = NUMERALS.flat_map do |n|
    [
      ["字下げ幅[#{n}]", "［＃#{n}字下げ］あいう"],
      ["地付き幅[#{n}]", "あいう［＃#{n}字上げ］"],
      ["段階大[#{n}]", "［＃#{n}段階大きな文字］あいう［＃#{n}段階大きな文字終わり］"],
      # 複数行ブロック。行の途中に置くと「ルビがブロックをまたぐ」ような
      # 病的な入力になるので、行を丸ごと使う文脈だけで試す（LINE_ONLY）。
      ["字詰め幅[#{n}]", "［＃ここから#{n}字詰め］\r\nあいう\r\n［＃ここで字詰め終わり］"]
    ]
  end
  # 見出しはレベル × スタイルの積で振る。
  %w[大 中 小].each do |level|
    ['', '同行', '窓'].each do |style|
      out << ["見出し[#{style}#{level}]", "あいう［＃「あいう」は#{style}#{level}見出し］"]
    end
  end
  out
end

# 退化した入力（空の範囲、閉じ忘れ、入れ子の食い違い）。参照が停止するものは
# skip になるので、受理される範囲だけが検査対象として残る。
DEGENERATE_NOTATIONS = [
  ['空の範囲:傍点', '［＃傍点］［＃傍点終わり］'],
  ['空の範囲:見出し', '［＃中見出し］［＃中見出し終わり］'],
  ['空の範囲:縦中横', '［＃縦中横］［＃縦中横終わり］'],
  ['空のルビ', 'あいう《》'],
  ['空の親文字', '｜《るび》'],
  ['空の注記', '［＃］'],
  ['空の外字', '※［＃］'],
  ['入れ子の食い違い', '［＃傍点］あ［＃太字］い［＃傍点終わり］う［＃太字終わり］'],
  ['同種の入れ子', '［＃傍点］あ［＃傍点］い［＃傍点終わり］う［＃傍点終わり］'],
  ['後方参照:対象なし', '［＃「存在しない」に傍点］'],
  ['後方参照:自分より長い', 'あ［＃「あいうえお」に傍点］'],
  ['閉じだけ', 'あいう［＃傍点終わり］'],
  ['ルビの入れ子', '｜東京《とう《きょう》》'],
  ['外字の入れ子', '※［＃「※［＃「一」］」］']
].freeze

# ルビの親文字取りは文字種の境目で切れる（漢字・かな・カナ・英数・記号）。
# 前方参照の対象取りと同じ機構なので、境目の組み合わせを振る。
RUBY_BASES = [
  ['漢字', '東京'],
  ['ひらがな', 'とうきょう'],
  ['カタカナ', 'トウキョウ'],
  ['英数', 'Tokyo123'],
  ['記号', '＊＊'],
  ['漢字かな', '東京と'],
  ['かな漢字', 'と東京'],
  ['漢字英数', '東京Tokyo'],
  ['外字', '※［＃「口＋世」、第3水準1-15-6］'],
  ['空', '']
].freeze

# ルビの書き方 × 親文字の文字種。前文にテキストを置いて境目を作る。
def ruby_notations
  RUBY_BASES.flat_map do |name, base|
    [
      ["ルビ[#{name}]", "まえ#{base}《るび》"],
      ["ルビ｜[#{name}]", "まえ｜#{base}《るび》"],
      ["左ルビ[#{name}]", "まえ#{base}［＃「#{base}」の左に「るび」のルビ］"],
      ["傍記[#{name}]", "まえ#{base}［＃「#{base}」に「＊」の傍記］"],
      ["注記ルビ2[#{name}]", "まえ#{base}［＃「#{base}」に「ちゅう」の注記］"]
    ]
  end
end

def all_notations(extra = '')
  case extra
  when 'numeric' then numeric_notations
  when 'degenerate' then DEGENERATE_NOTATIONS
  when 'ruby' then ruby_notations
  else style_notations + OTHER_NOTATIONS
  end
end

# ---------------------------------------------------------------------------
# 文脈（記法を置く場所）
# ---------------------------------------------------------------------------

HEADER = ['作品名', '著者', ''].freeze
FOOTER = ['', '底本：「テスト」', '入力：テスト'].freeze

CONTEXTS = [
  ['本文', ->(b) { ['前の行。', b, '後の行。'] }],
  # 行頭に置く（前に本文が無い＝前方参照が空振りしうる位置）。
  ['行頭', ->(b) { ["#{b}つづき。"] }],
  # 行末に置く（後ろに何も続かない）。
  ['行末', ->(b) { ["まえおき。#{b}"] }],
  ['字下げ', ->(b) { ['［＃ここから２字下げ］', b, '［＃ここで字下げ終わり］'] }],
  ['ぶら下げ', ->(b) { ['［＃ここから２字下げ、折り返して４字下げ］', b, '［＃ここで字下げ終わり］'] }],
  ['見出しブロック', ->(b) { ['［＃ここから中見出し］', b, '［＃ここで中見出し終わり］'] }],
  ['罫囲みブロック', ->(b) { ['［＃ここから罫囲み］', b, '［＃ここで罫囲み終わり］'] }],
  ['字詰めブロック', ->(b) { ['［＃ここから１０字詰め］', b, '［＃ここで字詰め終わり］'] }],
  ['注記付き範囲', ->(b) { ["［＃注記付き］#{b}［＃「ちゅう」の注記付き終わり］"] }],
  ['ルビ親文字', ->(b) { ["｜#{b}《るび》"] }],
  # 同じブロックを二重に入れ子にした中。
  ['二重入れ子', lambda { |b|
    ['［＃ここから２字下げ］', '［＃ここから４字下げ］', b,
     '［＃ここで字下げ終わり］', '［＃ここで字下げ終わり］']
  }],
  # 異種のブロックを 3 段重ねた中（同種の二重より噛み合わせが厳しい）。
  ['三段入れ子', lambda { |b|
    ['［＃ここから２字下げ、折り返して４字下げ］', '［＃ここから罫囲み］',
     '［＃ここから１段階大きな文字］', b, '［＃ここで大きな文字終わり］',
     '［＃ここで罫囲み終わり］', '［＃ここで字下げ終わり］']
  }],
  # 同じ行に別の記法（ルビ）が先にある。前方参照の対象取りに効く。
  ['ルビが前', ->(b) { ["東京《とうきょう》#{b}"] }],
  # 同じ行に別の記法（ルビ）が後にある。
  ['ルビが後', ->(b) { ["#{b}東京《とうきょう》"] }],
  # 外字に挟まれた位置（バッファに Tag が前後にある）。
  ['外字に挟まれ', lambda { |b|
    g = '※［＃「口＋世」、第3水準1-15-6］'
    ["#{g}#{b}#{g}"]
  }],
  # 本文の 1 行目（参照はここで <br /> を 1 つ補う分岐に入る）。
  ['本文1行目', ->(b) { [b, '後の行。'] }],
  # 空行に挟まれた行。
  ['空行に挟まれ', ->(b) { ['前の行。', '', b, '', '後の行。'] }],
  # ブロックを閉じた直後の行（暗黙閉じ・閉じタグの直後）。
  ['ブロック閉じ直後', ->(b) { ['［＃ここから２字下げ］', '中身。', '［＃ここで字下げ終わり］', b] }],
  # ブロックを開く直前の行。
  ['ブロック開き直前', ->(b) { [b, '［＃ここから２字下げ］', '中身。', '［＃ここで字下げ終わり］'] }],
  # ぶら下げブロックの 1 行目。包み判定が最初に効く位置。
  ['ぶら下げ先頭', lambda { |b|
    ['［＃ここから２字下げ、折り返して４字下げ］', b, 'あと。', '［＃ここで字下げ終わり］']
  }],
  # ぶら下げブロックの最終行（閉じの直前）。
  ['ぶら下げ末尾', lambda { |b|
    ['［＃ここから２字下げ、折り返して４字下げ］', 'まえ。', b, '［＃ここで字下げ終わり］']
  }],
  # ぶら下げを閉じるのと同じ行。閉じタグの包みに効く。
  ['ぶら下げ閉じ行', lambda { |b|
    ['［＃ここから２字下げ、折り返して４字下げ］', 'まえ。', "#{b}［＃ここで字下げ終わり］"]
  }],
  # 字下げを閉じるのと同じ行。
  ['ブロック閉じ行', ->(b) { ['［＃ここから２字下げ］', 'まえ。', "#{b}［＃ここで字下げ終わり］"] }],
  # 本文終わり後（after_text）。後付けとは別セクション。
  ['本文終わり後', ->(b) { ['本文。', '［＃本文終わり］', b, '', '底本：「テスト」'] }],
  # 後付け（底本：以降）。本文とは別セクションだが記法は効く。
  ['後付け', ->(b) { ['本文。', '', '底本：「テスト」', b] }]
].freeze

# 記法を「行の一部」として埋め込む文脈。複数行にわたる記法（LINE_ONLY）を
# ここに置くと、ルビがブロック境界をまたぐような病的な入力になり、検出したい
# 差ではなく生成器の作りが差として出てしまう。
INLINE_CONTEXTS = %w[
  ぶら下げ閉じ行 ブロック閉じ行 行頭 行末 注記付き範囲 ルビ親文字 ルビが前 ルビが後 外字に挟まれ
].freeze

# 複数行にわたる記法（名前の接頭辞で判定する）。
LINE_ONLY_PREFIXES = ['字詰め幅'].freeze

def line_only?(notation_name)
  LINE_ONLY_PREFIXES.any? { |p| notation_name.start_with?(p) }
end

# 参照実装と**意図的に**違えている組み合わせ。ここに載せる条件は
# 「なぜ違えるかがコード側に書いてある」こと（根拠の無い除外はしない）。
KNOWN_DIVERGENCES = {
  'ルビの入れ子' =>
    '`｜東京《とう《きょう》》` のようにルビの中にルビを書いた場合。' \
    '参照は再帰的に処理するが、こちらはトークナイザが平坦に切る。' \
    '実文書に出ず、再帰化はオラクルへの回帰リスクに見合わないため保留',
  '左ルビ[外字]' =>
    '注記の対象に外字注記を書いた `［＃「※［＃…］」の左に…のルビ］`。' \
    'トークナイザが最初の ］ で切るため中身がずれる。入れ子の系統として保留',
  '外字の入れ子' =>
    '`※［＃「※［＃「一」］」］` のように外字注記の中に外字注記を書いた場合。' \
    'ルビの入れ子と同じ理由で保留',
  '注記ルビ' =>
    '参照実装は注記形の句点コード外字で基底を落として外字だけ出す。' \
    'node/reference.rs の RefSpec::EmbeddedGaiji 参照（こちらは正しくルビにする）'
}.freeze

# 変換オプション（オラクルは既定でしか回らないので、ここで押さえる）。
# 参照実装 bin/aozora2html と本実装の CLI で同じ綴りなので、そのまま両方へ渡す。
OPTIONS = [
  ['既定', []],
  ['jisx0213', ['--use-jisx0213']],
  ['unicode', ['--use-unicode']]
].freeze

# ---------------------------------------------------------------------------
# 文書全体の形（ヘッダの行数・注記セクション・改行や末尾の作り）
# ---------------------------------------------------------------------------

# ヘッダは行数で解釈が変わり、参照は 2〜6 行だけを解釈して 1 行と 7 行以上は
# 題名だけにする。空行を欠くと注記セクションの罫線までがヘッダになる。
HEADER_SHAPES = [
  ['見出し1行', ['作品名']],
  ['2行', %w[作品名 著者]],
  ['3行:原題', ['作品名', 'Original Title', '著者']],
  ['3行:副題', %w[作品名 副題 著者]],
  ['3行:訳者', %w[作品名 著者 訳者訳]],
  ['4行', %w[作品名 副題 著者 訳者訳]],
  ['5行', ['作品名', 'Original', '副題', '著者', '訳者訳']],
  ['6行', ['作品名', 'Original', '副題', 'Original Sub', '著者', '訳者訳']],
  ['7行', %w[作品名 a b c d e 訳者訳]],
  ['12行', ['作品名'] + (0...10).map { |i| "行#{i}" } + ['訳者訳']],
  ['ルビ入り', ['作品名《さくひんめい》', '著者《ちょしゃ》']],
  ['｜入り', ['｜作品名《さくひんめい》', '著者']],
  ['編者', %w[作品名 だれか編]],
  ['編訳', %w[作品名 だれか編訳]],
  ['校訂', %w[作品名 だれか校訂]]
].freeze

RULE = '-------------------------------------------------------'.freeze
CHUUKI = [RULE, '【テキスト中に現れる記号について】', '', '《》：ルビ', '（例）小径《こみち》', RULE].freeze

# ヘッダの形 × 注記セクションの有無。本文は共通の 1 行。
def header_documents
  HEADER_SHAPES.flat_map do |name, head|
    [['注記なし', []], ['注記あり', CHUUKI]].map do |chuuki_name, chuuki|
      ["ヘッダ[#{name}/#{chuuki_name}]",
       head + [''] + chuuki + ['本文の東京《とうきょう》。', '', '底本：「テスト」']]
    end
  end
end

# 改行・末尾・空白まわりの作り。ファイルの終わり方は行分割の境界そのもの。
def boundary_documents
  [
    ['境界[末尾改行あり]', ['作品名', '著者', '', '本文。', '', '底本：「テスト」']],
    ['境界[本文が空行で始まる]', ['作品名', '著者', '', '', '本文。', '', '底本：「テスト」']],
    ['境界[本文が空行だけ]', ['作品名', '著者', '', '', '', '底本：「テスト」']],
    ['境界[底本なし]', ['作品名', '著者', '', '本文。']],
    ['境界[ヘッダのみ]', %w[作品名 著者]],
    ['境界[空行のみ]', ['', '']],
    ['境界[本文終わり]',
     ['作品名', '著者', '', '本文。', '［＃本文終わり］', 'あとがき。', '', '底本：「テスト」']],
    ['境界[全角空白の行]', ['作品名', '著者', '', '　', '本文。', '', '底本：「テスト」']],
    ['境界[罫線が1本だけ]', ['作品名', '著者', '', RULE, '本文。', '', '底本：「テスト」']],
    ['境界[ヘッダ直後が底本]', ['作品名', '著者', '', '底本：「テスト」']]
  ]
end

# ブロック文脈どうしの入れ子を総当たりする。閉じの順・暗黙閉じに効く。
def block_nesting_documents
  blocks = [
    ['字下げ', '［＃ここから２字下げ］', '［＃ここで字下げ終わり］'],
    ['ぶら下げ', '［＃ここから２字下げ、折り返して４字下げ］', '［＃ここで字下げ終わり］'],
    ['罫囲み', '［＃ここから罫囲み］', '［＃ここで罫囲み終わり］'],
    ['横組み', '［＃ここから横組み］', '［＃ここで横組み終わり］'],
    ['キャプション', '［＃ここからキャプション］', '［＃ここでキャプション終わり］'],
    ['大きな文字', '［＃ここから１段階大きな文字］', '［＃ここで大きな文字終わり］'],
    ['太字', '［＃ここから太字］', '［＃ここで太字終わり］'],
    ['斜体', '［＃ここから斜体］', '［＃ここで斜体終わり］'],
    ['字詰め', '［＃ここから１０字詰め］', '［＃ここで字詰め終わり］'],
    ['見出し', '［＃ここから中見出し］', '［＃ここで中見出し終わり］']
  ]
  blocks.flat_map do |outer_name, o_open, o_close|
    blocks.flat_map do |inner_name, i_open, i_close|
      head = ['作品名', '著者', '', '前。']
      tail = ['後。', '', '底本：「テスト」']
      [
        ["入れ子[#{outer_name}>#{inner_name}]",
         head + [o_open, '外側。', i_open, '内側。', i_close, '外側2。', o_close] + tail],
        # 閉じ忘れ（暗黙閉じ）も見る。参照が停止するものは skip になる。
        ["暗黙閉じ[#{outer_name}>#{inner_name}]",
         head + [o_open, '外側。', i_open, '内側。', o_close] + tail]
      ]
    end
  end
end

# ブロックの閉じ方。参照は「ここで…終わり」「…終わり」「EOF」「別ブロックに
# 押し出される暗黙閉じ」で改行の出し方が変わる（CloseKind の由来）。
def close_style_documents
  variants = [
    ['明示', ['［＃ここから２字下げ］', '中身。', '［＃ここで字下げ終わり］']],
    ['bare', ['［＃ここから２字下げ］', '中身。', '［＃字下げ終わり］']],
    ['送り仮名なし', ['［＃ここから２字下げ］', '中身。', '［＃ここで字下げ終り］']],
    ['閉じ忘れEOF', ['［＃ここから２字下げ］', '中身。']],
    ['同行に閉じ', ['［＃ここから２字下げ］', '中身。［＃ここで字下げ終わり］']],
    ['開いて即閉じ', ['［＃ここから２字下げ］', '［＃ここで字下げ終わり］']],
    ['兄弟で暗黙閉じ',
     ['［＃ここから２字下げ］', '中身。', '［＃ここから４字下げ］', '次。', '［＃ここで字下げ終わり］']],
    ['ぶら下げで暗黙閉じ',
     ['［＃ここから２字下げ］', '中身。', '［＃ここから２字下げ、折り返して４字下げ］', '次。',
      '［＃ここで字下げ終わり］']]
  ]
  variants.map do |name, lines|
    ["閉じ方[#{name}]", ['作品名', '著者', '', '前。'] + lines + ['後。', '', '底本：「テスト」']]
  end
end

def all_documents(kind)
  case kind
  when 'header' then header_documents
  when 'boundary' then boundary_documents
  when 'nest' then block_nesting_documents
  when 'close' then close_style_documents
  else header_documents + boundary_documents + block_nesting_documents + close_style_documents
  end
end

# ---------------------------------------------------------------------------
# 実行
# ---------------------------------------------------------------------------

Case = Struct.new(:ctx_name, :ctx_fn, :notation_name, :notation, :opt_name, :opt_args)
Result = Struct.new(:ctx_name, :notation_name, :opt_name, :kind, :detail, :payload)

def build_source(kase)
  lines = kase.ctx_fn.call(kase.notation)
  unless kase.ctx_name == '文書'
    lines = HEADER + lines
    lines += FOOTER unless lines.any? { |l| l.start_with?('底本：') }
  end
  "#{lines.join("\r\n")}\r\n".encode(SJIS)
end

# Shift_JIS のバイト列を人が読める形にする（判定には使わない）。
def to_text(bytes)
  bytes.dup.force_encoding(SJIS).encode('UTF-8', invalid: :replace, undef: :replace)
end

# 最初に食い違う行を人が読める形で返す。
def first_diff(ref, gen)
  a = to_text(ref).gsub("\r\n", "\n").split("\n", -1)
  b = to_text(gen).gsub("\r\n", "\n").split("\n", -1)
  [a.size, b.size].max.times do |i|
    x = a[i] || '(無し)'
    y = b[i] || '(無し)'
    next if x == y

    return "行#{i + 1}\n      参照: #{x[0, 150]}\n      実装: #{y[0, 150]}"
  end
  '(行単位では同一。改行コードの差)'
end

def run_case(kase)
  begin
    src = build_source(kase)
  rescue Encoding::UndefinedConversionError, Encoding::InvalidByteSequenceError => e
    return Result.new(kase.ctx_name, kase.notation_name, kase.opt_name, 'skip',
                      "cp932 にできない: #{e.message}", nil)
  end

  Dir.mktmpdir('matrix_') do |work|
    txt = File.join(work, 'in.txt')
    File.binwrite(txt, src)
    ref_out = File.join(work, 'ref.html')

    # オプションは**両方**に渡す。参照にだけ渡し忘れると、オプション経路の
    # セルが全部「食い違い」に見える（一度そうなった）。
    ref_stdout, _ref_stderr, ref_status = Open3.capture3(
      'ruby', '-Ilib', 'bin/aozora2html', *kase.opt_args, txt, ref_out, chdir: RUBY_IMPL
    )
    unless ref_status.success? && File.exist?(ref_out)
      # 参照が停止した入力には正解が無い（判定対象外）。
      msg = to_text(ref_stdout).strip.gsub("\n", ' ')
      return Result.new(kase.ctx_name, kase.notation_name, kase.opt_name, 'skip', msg[0, 120], nil)
    end
    ref = File.binread(ref_out)

    gen, gen_stderr, gen_status = Open3.capture3(AOZORA2, 'html', *kase.opt_args, txt,
                                                 binmode: true)
    unless gen_status.success?
      return Result.new(kase.ctx_name, kase.notation_name, kase.opt_name, 'error',
                        gen_stderr.strip[0, 120], nil)
    end

    return Result.new(kase.ctx_name, kase.notation_name, kase.opt_name, 'match', '', nil) if gen == ref

    known = kase.notation_name.split('＋').find { |n| KNOWN_DIVERGENCES.key?(n) }
    if known
      return Result.new(kase.ctx_name, kase.notation_name, kase.opt_name, 'known',
                        KNOWN_DIVERGENCES[known], nil)
    end

    Result.new(kase.ctx_name, kase.notation_name, kase.opt_name, 'diff',
               first_diff(ref, gen), [src, ref, gen])
  end
end

# 結果は入力順に並べる（--keep の連番と読み比べのため）。
def run_all(cases, jobs)
  queue = Queue.new
  cases.each_with_index { |c, i| queue << [i, c] }
  results = Array.new(cases.size)
  workers = Array.new([jobs, cases.size].min.clamp(1, jobs)) do
    Thread.new do
      while (item = begin
        queue.pop(true)
      rescue ThreadError
        nil
      end)
        i, kase = item
        results[i] = run_case(kase)
      end
    end
  end
  workers.each(&:join)
  results
end

def parse_options(argv)
  opts = {
    jobs: Etc.nprocessors,
    set: 'base',
    filter: nil,
    keep: false,
    options: false,
    docs: nil,
    pairs: false
  }
  OptionParser.new do |o|
    o.banner = 'Usage: matrix.rb [options]'
    o.on('--filter STR', '記法名・文脈名にこの文字列を含むセルだけ') { |v| opts[:filter] = v }
    o.on('--jobs N', Integer, '並列数') { |v| opts[:jobs] = v }
    o.on('--keep', '食い違ったセルの入出力を残す') { opts[:keep] = true }
    o.on('--options', '変換オプションも掛ける') { opts[:options] = true }
    o.on('--set NAME', %w[base numeric degenerate ruby],
         '記法の集合（base=通常、numeric=幅や段階の書き方、degenerate=退化入力、ruby=ルビの形）') do |v|
      opts[:set] = v
    end
    o.on('--docs KIND', %w[all header boundary nest close],
         '記法ではなく文書全体の形を振る（ヘッダの行数・改行境界・ブロック入れ子）') do |v|
      opts[:docs] = v
    end
    o.on('--pairs', '記法どうしを同じ行に並べて総当たりする（文脈は本文とぶら下げ）') { opts[:pairs] = true }
  end.parse!(argv)
  opts
end

def build_cases(opts)
  option_set = opts[:options] ? OPTIONS : OPTIONS[0, 1]
  notations = all_notations(opts[:set] == 'base' ? '' : opts[:set])
  filter = opts[:filter]

  if opts[:docs]
    # 文書全体を作るので文脈は使わない（ctx は素通し）。
    passthrough = ->(lines) { lines.dup }
    all_documents(opts[:docs]).product(option_set).filter_map do |(name, lines), (on, oa)|
      next if filter && !name.include?(filter)

      Case.new('文書', passthrough, name, lines, on, oa)
    end
  elsif opts[:pairs]
    # 記法 A の直後に記法 B を置く。前方参照の対象取り・バッファの積み方・
    # 行末判定は「同じ行に何が同居するか」で変わるので、対を総当たりする。
    pair_ctx = CONTEXTS.select { |name, _| ['本文', 'ぶら下げ'].include?(name) }
    pair_ctx.product(notations, notations, option_set).filter_map do |(cn, cf), (an, at), (bn, bt), (on, oa)|
      next if filter && !an.include?(filter) && !bn.include?(filter)

      Case.new(cn, cf, "#{an}＋#{bn}", at + bt, on, oa)
    end
  else
    CONTEXTS.product(notations, option_set).filter_map do |(cn, cf), (nn, nt), (on, oa)|
      next if filter && !nn.include?(filter) && !cn.include?(filter)
      next if line_only?(nn) && INLINE_CONTEXTS.include?(cn)

      Case.new(cn, cf, nn, nt, on, oa)
    end
  end
end

def report(results, keep)
  counts = Hash.new(0)
  diffs = []
  results.each do |r|
    counts[r.kind] += 1
    diffs << r if %w[diff error].include?(r.kind)
  end

  puts
  [['match', '一致'], ['diff', '食い違い'], ['known', '既知の意図的な差'],
   ['error', '変換エラー'], ['skip', '対象外（参照が停止）']].each do |k, label|
    puts "  #{label.ljust(20)} #{counts[k]}"
  end

  return 0 if diffs.empty?

  puts "\n=== 食い違い #{diffs.size} 件 ==="
  out_dir = File.join(Dir.pwd, 'matrix_out')
  FileUtils.mkdir_p(out_dir) if keep
  diffs.each_with_index do |r, i|
    tag = "[#{r.ctx_name}] #{r.notation_name}#{r.opt_name == '既定' ? '' : " (#{r.opt_name})"}"
    puts "\n  #{tag}\n      #{r.detail}"
    next unless keep && r.payload

    src, ref, gen = r.payload
    stem = File.join(out_dir, format('%03d', i))
    File.binwrite("#{stem}.txt", src)
    File.binwrite("#{stem}.ref.html", ref)
    File.binwrite("#{stem}.gen.html", gen)
  end
  puts "\n  入出力を #{out_dir}/ に残しました" if keep
  1
end

def main(argv)
  opts = parse_options(argv)

  abort "参照実装が見つかりません: #{RUBY_IMPL}（RUBY_IMPL で指定できます）" unless File.directory?(RUBY_IMPL)
  # リリースバイナリが古いと「直したのに落ちる」で時間を溶かすので、毎回建て直す。
  _out, err, status = Open3.capture3('cargo', 'build', '--release', '-p', 'aozora2',
                                     chdir: AOZORA2_ROOT)
  abort err unless status.success?
  abort "aozora2 が見つかりません: #{AOZORA2}（AOZORA2 で指定できます）" unless File.exist?(AOZORA2)

  cases = build_cases(opts)
  puts "#{cases.size} セルを検査します（並列 #{opts[:jobs]}）"
  report(run_all(cases, opts[:jobs]), opts[:keep])
end

exit(main(ARGV)) if __FILE__ == $PROGRAM_NAME
