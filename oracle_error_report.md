# オラクル変換エラー 56 件レポート（aozora2html が変換できないファイル）

生成 2026-07-28。`results.jsonl` の `status: error`＝**参照実装 aozora2html が変換を完了できず**
オラクル HTML が存在しない zip。`build_oracle.sh` は aozora2html 成功時のみ oracle を作るため。
**aozora2（我々）は 56 件すべて出力を生成**（ただし参照が無く正しさは未検証）。

## 内訳

| 分類 | 件数 | 原因 | 対処 |
|---|---|---|---|
| A. 複合注記（罫囲み等を混ぜ `字下げ終わり` のみで閉じる） | 33 | ソースの閉じタグ不足（非標準記法） | **書き直し**（入れ子の個別注記で） |
| B. その他バリデーション停止 | 10 | ソースの不均衡・重複 | **書き直し** |
| C. Ruby クラッシュ | 12 | **aozora2html のバグ**（nil 参照で異常終了） | aozora2 は正常・対処不要 |
| D. zip 破損 | 1 | zip ファイル自体が壊れている | 再取得 |

## A. 複合注記が原因（要書き直し）

罫囲み・字詰め・引用・中央などの“囲むブロック”を1つの注記にカンマで詰め、`字下げ終わり` だけで閉じている。
正しくは各スタイルを入れ子の個別注記（`［＃ここから罫囲み］…［＃ここで罫囲み終わり］` 等）で書く。

| card | work | エラー行 | 複合注記 | zip |
|---|---|---|---|---|
| [000020](https://www.aozora.gr.jp/cards/000020/card195.html) | 195 | 158 | `［＃ここから５字下げ、２１字詰め、罫囲み］` | ../aozorabunko/cards/000020/files/195_ruby_26090.zip |
| [000043](https://www.aozora.gr.jp/cards/000043/card342.html) | 342 | 74 | `［＃ここから２字下げ、横書き、罫囲み］` | ../aozorabunko/cards/000043/files/342_ruby_34713.zip |
| [000081](https://www.aozora.gr.jp/cards/000081/card1927.html) | 1927 | 46 | `（例）［＃ここから４字下げ、横書き、中央揃え、罫囲み］` | ../aozorabunko/cards/000081/files/1927_ruby_17835.zip |
| [000081](https://www.aozora.gr.jp/cards/000081/card43754.html) | 43754 | 43 | `（例）［＃ここから４字下げ、横書き、中央揃え、罫囲み］` | ../aozorabunko/cards/000081/files/43754_ruby_17594.zip |
| [000096](https://www.aozora.gr.jp/cards/000096/card2124.html) | 2124 | 24 | `（例）［＃ここから６字下げ、８字詰め、罫囲み］` | ../aozorabunko/cards/000096/files/2124_ruby_21859.zip |
| [000106](https://www.aozora.gr.jp/cards/000106/card49617.html) | 49617 | 2330 | `［＃ここから２字下げ、ページの左右中央に］` | ../aozorabunko/cards/000106/files/49617_ruby_34591.zip |
| [000125](https://www.aozora.gr.jp/cards/000125/card45231.html) | 45231 | 100 | `［＃ここから２字下げ、２２字詰め、罫囲み］` | ../aozorabunko/cards/000125/files/45231_ruby_24950.zip |
| [000146](https://www.aozora.gr.jp/cards/000146/card47570.html) | 47570 | 25 | `［＃ここから１字下げ、３９字詰め、ページの左右中央に］` | ../aozorabunko/cards/000146/files/47570_ruby_33323.zip |
| [000156](https://www.aozora.gr.jp/cards/000156/card43684.html) | 43684 | 151 | `［＃ここから４字下げ、罫囲み］` | ../aozorabunko/cards/000156/files/43684_ruby_24734.zip |
| [000160](https://www.aozora.gr.jp/cards/000160/card1236.html) | 1236 | 108 | `［＃ここから３字下げ、罫囲み］` | ../aozorabunko/cards/000160/files/1236_ruby_18730.zip |
| [000160](https://www.aozora.gr.jp/cards/000160/card1255.html) | 1255 | 281 | `［＃ここから１字下げ、罫囲みで］` | ../aozorabunko/cards/000160/files/1255_ruby_6570.zip |
| [000160](https://www.aozora.gr.jp/cards/000160/card2615.html) | 2615 | 1597 | `［＃ここから２字下げ、文章は横組み、罫囲み］` | ../aozorabunko/cards/000160/files/2615_ruby_23958.zip |
| [000160](https://www.aozora.gr.jp/cards/000160/card2717.html) | 2717 | 605 | `［＃ここから３字下げ、１９字詰め、罫囲み］` | ../aozorabunko/cards/000160/files/2717_ruby_23977.zip |
| [000160](https://www.aozora.gr.jp/cards/000160/card3518.html) | 3518 | 38 | `［＃ここから３字下げ、２０字詰め、罫囲み］` | ../aozorabunko/cards/000160/files/3518_ruby_20403.zip |
| [000165](https://www.aozora.gr.jp/cards/000165/card47122.html) | 47122 | 82 | `［＃ここから２字下げ、２３字詰め］` | ../aozorabunko/cards/000165/files/47122_ruby_35714.zip |
| [000212](https://www.aozora.gr.jp/cards/000212/card46433.html) | 46433 | 31 | `［＃ここから２字下げ、２９字詰め、罫囲み］` | ../aozorabunko/cards/000212/files/46433_ruby_23507.zip |
| [000262](https://www.aozora.gr.jp/cards/000262/card1459.html) | 1459 | 29 | `［＃ここから３字下げ、罫囲み］` | ../aozorabunko/cards/000262/files/1459_ruby_19474.zip |
| [000283](https://www.aozora.gr.jp/cards/000283/card3226.html) | 3226 | 958 | `［＃ここから４字下げ、罫囲み］` | ../aozorabunko/cards/000283/files/3226_ruby_1818.zip |
| [000283](https://www.aozora.gr.jp/cards/000283/card4343.html) | 4343 | 25 | `［＃ここから３字下げ、罫囲み、１行７字］` | ../aozorabunko/cards/000283/files/4343_ruby_14878.zip |
| [000290](https://www.aozora.gr.jp/cards/000290/card48049.html) | 48049 | 42 | `［＃ここから２字下げ、２３字詰め］` | ../aozorabunko/cards/000290/files/48049_ruby_31592.zip |
| [000304](https://www.aozora.gr.jp/cards/000304/card44724.html) | 44724 | 19 | `（例）［＃ここから３字下げ、３７字詰め］` | ../aozorabunko/cards/000304/files/44724_ruby_18796.zip |
| [000305](https://www.aozora.gr.jp/cards/000305/card42171.html) | 42171 | 122 | `（例）［＃ここから８字下げ、１８字詰め］` | ../aozorabunko/cards/000305/files/42171_ruby_15890.zip |
| [000754](https://www.aozora.gr.jp/cards/000754/card48377.html) | 48377 | 50 | `［＃ここから４字下げ、１９字詰め］` | ../aozorabunko/cards/000754/files/48377_ruby_32497.zip |
| [000754](https://www.aozora.gr.jp/cards/000754/card48379.html) | 48379 | 950 | `［＃ここから４字下げ、１６字詰め］` | ../aozorabunko/cards/000754/files/48379_ruby_32499.zip |
| [000885](https://www.aozora.gr.jp/cards/000885/card2560.html) | 2560 | 21 | `［＃ここから２字下げ、２０字詰め］` | ../aozorabunko/cards/000885/files/2560_ruby_17980.zip |
| [000906](https://www.aozora.gr.jp/cards/000906/card42672.html) | 42672 | 270 | `［＃ここから２字下げ、２５字詰め］` | ../aozorabunko/cards/000906/files/42672_txt_25169.zip |
| [000922](https://www.aozora.gr.jp/cards/000922/card45215.html) | 45215 | 13 | `（例）［＃ここから９字下げ、３０字詰め、ページ左右中央］` | ../aozorabunko/cards/000922/files/45215_txt_18217.zip |
| [000922](https://www.aozora.gr.jp/cards/000922/card45642.html) | 45642 | 18 | `（例）［＃ここから８字下げ、３０字詰め］` | ../aozorabunko/cards/000922/files/45642_txt_28273.zip |
| [001095](https://www.aozora.gr.jp/cards/001095/card43175.html) | 43175 | 101 | `（例）［＃ここから２字下げ、横書き］` | ../aozorabunko/cards/001095/files/43175_ruby_21375.zip |
| [001095](https://www.aozora.gr.jp/cards/001095/card43190.html) | 43190 | 556 | `［＃ここから２字下げ、罫囲み］` | ../aozorabunko/cards/001095/files/43190_ruby_22518.zip |
| [001158](https://www.aozora.gr.jp/cards/001158/card43615.html) | 43615 | 26 | `（例）［＃ここから５字下げ、２９字詰め、ページの左右中央に］` | ../aozorabunko/cards/001158/files/43615_ruby_29587.zip |
| [001224](https://www.aozora.gr.jp/cards/001224/card47501.html) | 47501 | 38 | `［＃ここから３字下げ、罫囲み］` | ../aozorabunko/cards/001224/files/47501_ruby_36855.zip |
| [001224](https://www.aozora.gr.jp/cards/001224/card47502.html) | 47502 | 126 | `［＃ここから３字下げ、折り返して１０字下げ、罫囲み］` | ../aozorabunko/cards/001224/files/47502_ruby_36856.zip |

## B. その他バリデーション停止（要書き直し）

| card | work | エラー行 | 理由 ／ 該当行 | zip |
|---|---|---|---|---|
| [000083](https://www.aozora.gr.jp/cards/000083/card1051.html) | 1051 | 438 | 字下げを閉じようとしましたが、字下げ中ではありません ／ 該当:［＃ここで字下げ終わり］ | ../aozorabunko/cards/000083/files/1051_ruby_4508.zip |
| [000118](https://www.aozora.gr.jp/cards/000118/card4523.html) | 4523 | 31 | 同じ箇所に2つのルビはつけられません ／ 該当:仙臺から西すれば山形街道である。余は此の街道を行くのである。時々足もとに深い溪があらはれてそこに廣瀬 | ../aozorabunko/cards/000118/files/4523_ruby_15123.zip |
| [000296](https://www.aozora.gr.jp/cards/000296/card46827.html) | 46827 | 6 | parser encounted author twice ／ 該当: | ../aozorabunko/cards/000296/files/46827_ruby_24772.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card15958.html) | 15958 | 171 | 字下げ中に本文が終了しました ／ 該当:底本：「宮本百合子全集　第三十巻」新日本出版社 | ../aozorabunko/cards/000311/files/15958_ruby_27811.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card15976.html) | 15976 | 21 | <div class="burasage" style="margin-left: 3em; text-indent: -2em;">中に本文が終了しました ／ 該当:底本：「宮本百合子全集　第三十巻」新日本出版社 | ../aozorabunko/cards/000311/files/15976_txt_28310.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card2018.html) | 2018 | 17 | 字下げを閉じようとしましたが、字下げ中ではありません ／ 該当:［＃本文の台詞部分は２行目から、その台詞の最後まで天より１字下げ。ト書き部分は天より４字下げ（ト書き | ../aozorabunko/cards/000311/files/2018_ruby_5907.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card2024.html) | 2024 | 17 | 字下げを閉じようとしましたが、字下げ中ではありません ／ 該当:［＃本文の台詞部分は２行目から、その台詞の最後まで天より１字下げ。］ | ../aozorabunko/cards/000311/files/2024_ruby_5904.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card2032.html) | 2032 | 16 | 字下げを閉じようとしましたが、字下げ中ではありません ／ 該当:［＃底本では、括弧（「）からはじまる会話文の２行目から、閉じ括弧（」）のある行まで１字下げ（１行だけ | ../aozorabunko/cards/000311/files/2032_ruby_5839.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card4198.html) | 4198 | 203 | <div class="burasage" style="margin-left: 2em; text-indent: -2em;">中に本文が終了しました ／ 該当:底本：「宮本百合子全集　第十八巻」新日本出版社 | ../aozorabunko/cards/000311/files/4198_txt_14679.zip |
| [000372](https://www.aozora.gr.jp/cards/000372/card4314.html) | 4314 | 42 | 字下げを閉じようとしましたが、字下げ中ではありません ／ 該当:［＃ここで字下げ終わり］ | ../aozorabunko/cards/000372/files/4314_ruby_6218.zip |

## C. Ruby クラッシュ（aozora2html のバグ・aozora2 は正常）

`push_block_tag` に nil（`apply_jisage` 等が nil 返却＝非定型なブロック開始注記）→ `close_tag for nil`、
または `style_stack.last[0]`（スタック空＝stray なスタイル閉じ）→ `[]' for nil`。**aozora2 はクラッシュせず出力**。

| card | work | 例外 | zip |
|---|---|---|---|
| [000034](https://www.aozora.gr.jp/cards/000034/card233.html) | 233 | NoMethodError @ Aozora2Html::StyleStack#last_command | ../aozorabunko/cards/000034/files/233_txt_2991.zip |
| [000052](https://www.aozora.gr.jp/cards/000052/card5029.html) | 5029 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000052/files/5029_ruby_10176.zip |
| [000052](https://www.aozora.gr.jp/cards/000052/card5067.html) | 5067 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000052/files/5067_ruby_16264.zip |
| [000158](https://www.aozora.gr.jp/cards/000158/card1507.html) | 1507 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000158/files/1507_ruby_1882.zip |
| [000207](https://www.aozora.gr.jp/cards/000207/card42284.html) | 42284 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000207/files/42284_ruby_16271.zip |
| [000250](https://www.aozora.gr.jp/cards/000250/card18353.html) | 18353 | NoMethodError @ Aozora2Html::StyleStack#last_command | ../aozorabunko/cards/000250/files/18353_ruby_28946.zip |
| [000311](https://www.aozora.gr.jp/cards/000311/card16002.html) | 16002 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000311/files/16002_ruby_29992.zip |
| [000372](https://www.aozora.gr.jp/cards/000372/card2587.html) | 2587 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000372/files/2587_ruby_6203.zip |
| [000372](https://www.aozora.gr.jp/cards/000372/card3412.html) | 3412 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/000372/files/3412_ruby_5250.zip |
| [001149](https://www.aozora.gr.jp/cards/001149/card45455.html) | 45455 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/001149/files/45455_ruby_31024.zip |
| [001185](https://www.aozora.gr.jp/cards/001185/card45210.html) | 45210 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/001185/files/45210_ruby_23043.zip |
| [001311](https://www.aozora.gr.jp/cards/001311/card48123.html) | 48123 | NoMethodError @ Aozora2Html#push_block_tag | ../aozorabunko/cards/001311/files/48123_ruby_33987.zip |

## D. zip 破損

| card | work | 内容 | zip |
|---|---|---|---|
| [001505](https://www.aozora.gr.jp/cards/001505/card58100.html) | 58100 | Bad magic number for central directory | ../aozorabunko/cards/001505/files/58100_txt_60357.zip |

## 補足

- **カード 000311 が単独で複数ファイル**を占め（crash＋validation）、系統的に壊れている。
- A+B（要書き直し）は「入れ子の個別注記／過不足のない開閉」で書けば aozora2・aozora2html とも正しく変換できる（同種の正しい記法は exact 多数）。
- C は aozora2html 側の欠陥で、aozora2 は堅牢に処理できている領域。