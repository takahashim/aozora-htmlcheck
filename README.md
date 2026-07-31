# aozora-htmlcheck

aozora2 の HTML 変換器を、青空文庫が実際に公開している HTML と突き合わせて評価するツール。

`aozorabunko/cards/*/files/` の (テキスト ZIP, 公開 HTML) を全ペア列挙し、
ZIP を aozora2 で変換した結果と公開 HTML を比較する。
比較はバイト単位ではなく、**HTML Living Standard のパースアルゴリズムで
両方を DOM に落としてから木として突き合わせる**。

補助スクリプトは Ruby で書いてある（参照実装 aozora2html と同じ処理系に揃えるため）。
標準添付ライブラリだけを使うので追加の gem は要らない。

| スクリプト | 役割 |
|---|---|
| `matrix.rb` | 記法 × 文脈の組み合わせを総当たりして参照実装と突き合わせる |
| `analyze.rb` | `results.jsonl` を参照 HTML の世代で切り分けて集計する |
| `snapshot.rb` | 全件出力のハッシュを取る（byte 一致のリファクタ検証用） |
| `build_oracle.sh` | 参照実装の出力をオラクルとして生成・キャッシュする |
| `oracle_check.sh` | 公開 HTML がオラクルとして信頼できるかを確かめる |
| `diagnose.sh` | 1 作品について最初に食い違う箇所とソース行を並べる |

## 前提とする配置

スクリプトの既定パスは**自分の置かれた場所**から解決する（cwd に依存しない）。
隣り合わせに置いてあることを前提にしていて、違う場所なら環境変数で上書きする。

```
aozora/
  aozora-htmlcheck/   ← このリポジトリ
  aozora2/            ← 本実装        （AOZORA2 = target/release/aozora2）
  aozora2html/        ← 参照実装      （RUBY_IMPL）
  aozorabunko/        ← 書庫          （CARDS = aozorabunko/cards）
```

```bash
# 別の場所に置いている場合
RUBY_IMPL=~/src/aozora2html CARDS=~/data/aozorabunko/cards ./build_oracle.sh
```

## 使い方

```bash
cargo build --release

# 全ペアを比較して results.jsonl に書き出す
./target/release/aozora-htmlcheck --cards ../aozorabunko/cards --out results.jsonl

# 参照 HTML の世代で切り分けて集計する
./analyze.rb results.jsonl

# 1 作品だけ差分を読む
./target/release/aozora-htmlcheck --explain ../aozorabunko/cards/000011/files/59087_txt_77126.zip
```

### 回帰テストとして使う

過去の公開 HTML との突き合わせを回帰テストにする場合は `--canonical` と
`--baseline` を使う。`--canonical` は公開 HTML の**世代差**を参照側・生成側の
両方から取り除いてから比較する（[世代差の正規化](#世代差の正規化) 参照）。

```bash
# 基準を作る（baseline.jsonl は作品と合否だけの簡易版で 1MB 弱）
./target/release/aozora-htmlcheck --canonical --baseline-out baseline.jsonl --out results.jsonl

# 変更後、悪化がないか確かめる。悪化があれば終了コード 1
./target/release/aozora-htmlcheck --canonical --baseline baseline.jsonl --out results.jsonl
```

`--baseline` は作品 (card, work) をキーに突き合わせるので、公開ファイルの
版番号が変わっても追跡できる。合格していた作品が不合格になった場合だけを
「悪化」として報告する。

主なオプション:

| オプション | 意味 |
|---|---|
| `--canonical` | 公開 HTML の世代差を両側から取り除いてから比較する |
| `--baseline-out <file>` | 回帰テストの基準（作品と合否だけ）を書き出す |
| `--baseline <file>` | 過去の結果と突き合わせ、悪化があれば終了コード 1 |
| `--filter <文字列>` | パスに含む作品だけ処理する |
| `--limit <N>` | 先頭 N 件だけ処理する |
| `--strict-whitespace` | 空白の畳み込みをせず、テキストを字面どおり比較する |
| `--ignore-script-content` | `script` / `style` の中身を比較対象から外す |
| `--jobs <N>` | 並列数 |

## 判定

| status | 意味 |
|---|---|
| `exact` | Shift_JIS 出力がバイト単位で一致 |
| `equivalent` | バイトは違うが DOM が一致 |
| `different` | DOM に差がある |
| `error` | 変換または読み込みに失敗 |

`document` 全体に加えて `main_text` / `bibliographical_information` /
`notation_notes` / `after_text` / `head` / `metadata` / `card` の
領域ごとにも合否を出す。公開 HTML は生成時期によって外枠のテンプレートが
違うため、外枠の世代差と本文の変換品質を切り分けて読めるようにしている。

## 「同等」とみなす範囲

パーサ（html5ever = WHATWG HTML パースアルゴリズムの実装）に任せて吸収されるもの:

- 省略可能な終了タグ、暗黙に挿入される要素（`tbody` など）、要素の入れ子の補正
- 文字参照と生の文字（`&#x91CE;` と `野`、`&amp;` と `&`）
- 空要素の書き方（`<br>` / `<br />`）、属性値の引用符の有無、タグ名の大文字小文字

正規化として明示的に吸収しているもの:

- **属性の順序**（仕様上意味を持たない）
- **`class` のトークン順序と重複**（仕様上は順序なし集合）
- **`style` の宣言順序と空白**
- **コメント**
- **空白** — CSS `white-space: normal` の処理に合わせ、ASCII 空白の連続を
  1 個に畳み込み、行ボックスの境界（ブロック要素の端・`<br>`）に接した空白を落とす。
  これにより `底本：…\n<br />` と `底本：…<br />` を同等と扱う。
  全角空白 (U+3000) は HTML の空白文字ではないので畳み込まない。
  `pre` / `textarea` の中は畳み込まない。
  `--strict-whitespace` でこの処理を止められる。

意図的に吸収**しない**もの:

- **DOCTYPE** — quirks モードを左右するので木からは外したうえで別途比較し、
  違えば `different` にする
- 要素の個数（`<br>` が 1 個多い・少ないは差分として報告する）
- 非標準属性の有無

## 世代差の正規化

公開 HTML は生成時期でテンプレートが違い、指紋を取ると 2 世代にきれいに割れる。

| テンプレート | 件数 |
|---|---|
| 現行（aozora.css + jQuery + Schema.DC + metadata/contents/card） | 10,055 |
| 旧（default.css + DC.Schema + いずれも無し） | 7,302 |
| 過渡期の変種 | 44 |
| DOCTYPE 無しの手書き | 52 |

両者の違いはノードの増減ではなく置き場所と名前の違いにほぼ尽きる。

```
現行: <div class="metadata"><h1><h2><br><br></div>
      <div id="contents"></div><div class="main_text"><br />本文
旧:   <h1><h2>
      <div class="main_text"><br /><br /><br />本文      ← br の総数は同じ
```

`--canonical` は参照側・生成側の**両方**に同じ変換をかけて同じ形に寄せる
（`src/canonical.rs`）。変換は冪等で、どちらの世代に適用しても同じ正規形になる。

これにより検出**できなくなる**差は次のとおり（`canonical::MASKED` が正）。
実行時にも標準エラーへ列挙される。

- jQuery の `script` タグの有無
- `meta[name=DC.Title]` の有無
- `div.metadata` でくくるかどうか
- `div#contents` の有無
- `div#card`（図書カードへのリンク）の有無
- スタイルシート名が `default.css` か `aozora.css` か
- Dublin Core のスキーマ宣言が `rel=DC.Schema` か `rel=Schema.DC` か
- 圏点・傍点を `<strong class="SESAME_DOT">` と書くか `<em class="sesame_dot">` と書くか
- 外字 `img` の非標準 `gaiji` 属性の有無

ここに載っていない差はすべて報告される。想定外のスタイルシート名、圏点の
種類の取り違え、`<br>` の数の違いなどは吸収されない（`src/canonical.rs` の
`real_differences_still_survive` テストで固定している）。

なお `--canonical` を付けるとバイト一致の判定は行わない（正規化後の木しか
比較しないため）。バイト一致率を見たいときは付けずに実行する。

## ペアの対応付け

命名規約は `<作品ID>_(ruby|txt|etc)[_<版>].zip` と `<作品ID>_<版>.html`。
同じ作品に複数の版がある場合（ZIP で 236 作品、HTML で 89 作品）は、
版番号が最大の ZIP を選び、それに版番号がいちばん近い HTML を対にする
（ZIP と HTML は同時に生成されるため版番号が隣接する）。
推定で対応付けたペアは出力に `ambiguous_pairing` を立てる。

## 差分の読み方

差分は木の対応付け（子ノード列の LCS）を取ってから収集するので、
ノードが 1 個ずれても以降すべてが不一致になることはない。
1 文書あたり 200 件で打ち切る。

```
[Missing] html > body > div.main_text > br      ← 参照にあって生成にない
[Extra]   html > body > div#card                ← 生成にあって参照にない
[AttrValue] html > head > link @href            ← 属性値が違う
```
