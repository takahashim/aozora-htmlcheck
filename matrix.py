#!/usr/bin/env python3
"""記法 × 文脈の組み合わせを総当たりして、参照実装との Shift_JIS バイト一致を確かめる。

オラクル（実文書 17,509 件）が守れるのは「コーパスに出てくる組み合わせ」だけで、
実際に見つかる不具合はそこに無い組み合わせに集中している。たとえば
「後方参照形の罫囲みを、ぶら下げブロックの中に置く」は全書庫で 0 件だが、
参照実装とは食い違っていた。この表はその空白を端から埋める。

    ./matrix.py                # 全セル
    ./matrix.py --filter 傍点  # 名前で絞る
    ./matrix.py --keep         # 食い違ったセルの入力/出力を残す

判定は docs/spec-encoding.md §8.1 の定義どおり **Shift_JIS のバイト列**で行う。

参照実装は不正な入力で停止する（「処理を停止します」）。その入力には正解が
存在しないので `skip` として数え、不一致には数えない。
"""

import argparse
import itertools
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

# 既定のパスはこのファイルの場所から解決する（cwd に依存しない）。隣り合わせの
# 配置を前提にし、違う場所なら環境変数 RUBY_IMPL / AOZORA2 で上書きする。
#
#   aozora/
#     aozora-htmlcheck/   ← このリポジトリ
#     aozora2html/        ← 参照実装（RUBY_IMPL）
#     aozora2/            ← 本実装（AOZORA2 はその release バイナリ）
HERE = Path(__file__).resolve().parent
RUBY_IMPL = Path(os.environ.get("RUBY_IMPL", HERE / ".." / "aozora2html")).resolve()
AOZORA2 = Path(
    os.environ.get("AOZORA2", HERE / ".." / "aozora2" / "target" / "release" / "aozora2")
).resolve()
COMMAND_TABLE = AOZORA2.parents[2] / "crates" / "aozora-core" / "data" / "command_table.tsv"

# ---------------------------------------------------------------------------
# 記法（本文に置く断片）
# ---------------------------------------------------------------------------


def style_notations():
    """`command_table.tsv` から装飾記法を範囲形・後方参照形の両方で作る。

    表を読むので、参照実装が記法を増やしたらスナップショットを取り直すだけで
    この表も広がる（手書きの一覧を別に持たない）。
    """
    out = []
    for line in COMMAND_TABLE.read_text(encoding="utf-8").splitlines():
        if line.startswith("#") or not line.strip():
            continue
        word = line.split("\t")[0]
        out.append((f"{word}:範囲", f"［＃{word}］あいう［＃{word}終わり］"))
        out.append((f"{word}:後方", f"あいう［＃「あいう」に{word}］"))
    return out


# 構造・インライン系の記法。範囲形と後方参照形で挙動が分かれるものは両方置く。
OTHER_NOTATIONS = [
    ("ルビ", "東京《とうきょう》"),
    ("ルビ:親文字指定", "｜東京《とうきょう》"),
    ("ルビ:左", "東京《とうきょう》［＃「東京」の左に「とうきょう」のルビ］"),
    ("外字:JIS", "※［＃「口＋世」、第3水準1-15-6］"),
    ("外字:U+", "※［＃ゴシック体のハ、U+2F0B］"),
    ("外字:未解決", "※［＃「謎の字」］"),
    ("アクセント", "〔e'〕"),
    ("濁点付き片仮名", "ワ゛［＃1-7-82］"),
    ("返り点", "［＃レ］"),
    ("訓点送り仮名", "［＃（し）］"),
    ("画像", "［＃挿絵（fig1_1.png、横100×縦200）入る］"),
    ("注記", "［＃なにかの注記］"),
    ("くの字点", "あい／＼うえ"),
    ("縦中横:範囲", "［＃縦中横］32［＃縦中横終わり］"),
    ("縦中横:後方", "32［＃「32」は縦中横］"),
    ("罫囲み:範囲", "［＃罫囲み］あいう［＃罫囲み終わり］"),
    ("罫囲み:後方", "あいう［＃「あいう」は罫囲み］"),
    ("横組み:範囲", "［＃横組み］あいう［＃横組み終わり］"),
    ("横組み:後方", "あいう［＃「あいう」は横組み］"),
    ("キャプション:範囲", "［＃キャプション］あいう［＃キャプション終わり］"),
    ("キャプション:後方", "あいう［＃「あいう」はキャプション］"),
    ("割書:範囲", "［＃割書］あいう［＃割書終わり］"),
    ("中見出し:範囲", "［＃中見出し］あいう［＃中見出し終わり］"),
    ("中見出し:後方", "あいう［＃「あいう」は中見出し］"),
    ("同行大見出し:後方", "あいう［＃「あいう」は同行大見出し］"),
    ("窓中見出し:後方", "あいう［＃「あいう」は窓中見出し］"),
    ("大きな文字:範囲", "［＃２段階大きな文字］あいう［＃２段階大きな文字終わり］"),
    ("小さな文字:後方", "あいう［＃「あいう」は１段階小さな文字］"),
    ("行単位字下げ", "［＃２字下げ］あいう"),
    ("地付き", "あいう［＃地付き］"),
    ("字上げ", "あいう［＃３字上げ］"),
    ("割り注", "［＃割り注］あいう［＃割り注終わり］"),
    ("注記ルビ", "すはどり［＃「すはどり」に「※［＃「叟」、第3水準1-14-84］鳩」の注記］"),
    ("傍記", "あ［＃「あ」に「※」の傍記］"),
    ("左注記", "あいう［＃「あいう」の左に「ちゅう」の注記］"),
]



# ---------------------------------------------------------------------------
# パラメータの境界値（記法そのものではなく、記法が取る数値・レベルの振れ）
# ---------------------------------------------------------------------------

# 幅・段階の書き方。参照は convert_japanese_number で全角・漢数字を均してから
# 数を取るので、表記のゆれがそのまま挙動の差になる（extract_level に不具合があった）。
NUMERALS = ["", "0", "１", "2", "５", "９", "10", "１２", "一", "五", "十", "十二", "二十", "二十三"]


def numeric_notations():
    """幅・段階を取る記法を、数の書き方ぶんだけ並べる。"""
    out = []
    for n in NUMERALS:
        out.append((f"字下げ幅[{n}]", f"［＃{n}字下げ］あいう"))
        out.append((f"地付き幅[{n}]", f"あいう［＃{n}字上げ］"))
        out.append((f"段階大[{n}]", f"［＃{n}段階大きな文字］あいう［＃{n}段階大きな文字終わり］"))
        # 複数行ブロック。行の途中に置くと「ルビがブロックをまたぐ」ような
        # 病的な入力になるので、行を丸ごと使う文脈だけで試す（LINE_ONLY）。
        out.append(
            (f"字詰め幅[{n}]", f"［＃ここから{n}字詰め］\r\nあいう\r\n［＃ここで字詰め終わり］")
        )
    # 見出しはレベル × スタイルの積で振る。
    for level in ["大", "中", "小"]:
        for style in ["", "同行", "窓"]:
            out.append(
                (f"見出し[{style}{level}]", f"あいう［＃「あいう」は{style}{level}見出し］")
            )
    return out


# 退化した入力（空の範囲、閉じ忘れ、入れ子の食い違い）。参照が停止するものは
# skip になるので、受理される範囲だけが検査対象として残る。
DEGENERATE_NOTATIONS = [
    ("空の範囲:傍点", "［＃傍点］［＃傍点終わり］"),
    ("空の範囲:見出し", "［＃中見出し］［＃中見出し終わり］"),
    ("空の範囲:縦中横", "［＃縦中横］［＃縦中横終わり］"),
    ("空のルビ", "あいう《》"),
    ("空の親文字", "｜《るび》"),
    ("空の注記", "［＃］"),
    ("空の外字", "※［＃］"),
    ("入れ子の食い違い", "［＃傍点］あ［＃太字］い［＃傍点終わり］う［＃太字終わり］"),
    ("同種の入れ子", "［＃傍点］あ［＃傍点］い［＃傍点終わり］う［＃傍点終わり］"),
    ("後方参照:対象なし", "［＃「存在しない」に傍点］"),
    ("後方参照:自分より長い", "あ［＃「あいうえお」に傍点］"),
    ("閉じだけ", "あいう［＃傍点終わり］"),
    ("ルビの入れ子", "｜東京《とう《きょう》》"),
    ("外字の入れ子", "※［＃「※［＃「一」］」］"),
]

def all_notations(extra=""):
    if extra == "numeric":
        return numeric_notations()
    if extra == "degenerate":
        return DEGENERATE_NOTATIONS
    if extra == "ruby":
        return ruby_notations()
    return style_notations() + OTHER_NOTATIONS


# ---------------------------------------------------------------------------
# 文脈（記法を置く場所）
# ---------------------------------------------------------------------------

HEADER = ["作品名", "著者", ""]
FOOTER = ["", "底本：「テスト」", "入力：テスト"]


def ctx_plain(body):
    return ["前の行。", body, "後の行。"]


def ctx_jisage(body):
    return ["［＃ここから２字下げ］", body, "［＃ここで字下げ終わり］"]


def ctx_burasage(body):
    return ["［＃ここから２字下げ、折り返して４字下げ］", body, "［＃ここで字下げ終わり］"]


def ctx_midashi_block(body):
    return ["［＃ここから中見出し］", body, "［＃ここで中見出し終わり］"]


def ctx_keigakomi_block(body):
    return ["［＃ここから罫囲み］", body, "［＃ここで罫囲み終わり］"]


def ctx_jizume_block(body):
    return ["［＃ここから１０字詰め］", body, "［＃ここで字詰め終わり］"]


def ctx_annotation_range(body):
    return ["［＃注記付き］" + body + "［＃「ちゅう」の注記付き終わり］"]


def ctx_inside_ruby_base(body):
    return ["｜" + body + "《るび》"]


def ctx_line_head(body):
    """行頭に置く（前に本文が無い＝前方参照が空振りしうる位置）。"""
    return [body + "つづき。"]


def ctx_line_tail(body):
    """行末に置く（後ろに何も続かない）。"""
    return ["まえおき。" + body]


def ctx_nested_twice(body):
    """同じブロックを二重に入れ子にした中。"""
    return [
        "［＃ここから２字下げ］",
        "［＃ここから４字下げ］",
        body,
        "［＃ここで字下げ終わり］",
        "［＃ここで字下げ終わり］",
    ]


def ctx_deep_nest(body):
    """異種のブロックを 3 段重ねた中（同種の二重より噛み合わせが厳しい）。"""
    return [
        "［＃ここから２字下げ、折り返して４字下げ］",
        "［＃ここから罫囲み］",
        "［＃ここから１段階大きな文字］",
        body,
        "［＃ここで大きな文字終わり］",
        "［＃ここで罫囲み終わり］",
        "［＃ここで字下げ終わり］",
    ]


def ctx_with_ruby_before(body):
    """同じ行に別の記法（ルビ）が先にある。前方参照の対象取りに効く。"""
    return ["東京《とうきょう》" + body]


def ctx_with_ruby_after(body):
    """同じ行に別の記法（ルビ）が後にある。"""
    return [body + "東京《とうきょう》"]


def ctx_between_gaiji(body):
    """外字に挟まれた位置（バッファに Tag が前後にある）。"""
    return ["※［＃「口＋世」、第3水準1-15-6］" + body + "※［＃「口＋世」、第3水準1-15-6］"]


def ctx_body_first_line(body):
    """本文の 1 行目（参照はここで <br /> を 1 つ補う分岐に入る）。"""
    return [body, "後の行。"]


def ctx_between_blank_lines(body):
    """空行に挟まれた行。"""
    return ["前の行。", "", body, "", "後の行。"]


def ctx_after_block_close(body):
    """ブロックを閉じた直後の行（暗黙閉じ・閉じタグの直後）。"""
    return ["［＃ここから２字下げ］", "中身。", "［＃ここで字下げ終わり］", body]


def ctx_before_block_open(body):
    """ブロックを開く直前の行。"""
    return [body, "［＃ここから２字下げ］", "中身。", "［＃ここで字下げ終わり］"]


def ctx_burasage_first(body):
    """ぶら下げブロックの 1 行目。包み判定が最初に効く位置。"""
    return ["［＃ここから２字下げ、折り返して４字下げ］", body, "あと。", "［＃ここで字下げ終わり］"]


def ctx_burasage_last(body):
    """ぶら下げブロックの最終行（閉じの直前）。"""
    return ["［＃ここから２字下げ、折り返して４字下げ］", "まえ。", body, "［＃ここで字下げ終わり］"]


def ctx_burasage_close_line(body):
    """ぶら下げを閉じるのと同じ行。閉じタグの包みに効く。"""
    return ["［＃ここから２字下げ、折り返して４字下げ］", "まえ。", body + "［＃ここで字下げ終わり］"]


def ctx_block_close_line(body):
    """字下げを閉じるのと同じ行。"""
    return ["［＃ここから２字下げ］", "まえ。", body + "［＃ここで字下げ終わり］"]


def ctx_after_text(body):
    """本文終わり後（after_text）。後付けとは別セクション。"""
    return ["本文。", "［＃本文終わり］", body, "", "底本：「テスト」"]


def ctx_trailer(body):
    """後付け（底本：以降）。本文とは別セクションだが記法は効く。"""
    return ["本文。", "", "底本：「テスト」", body]


# 記法を「行の一部」として埋め込む文脈。複数行にわたる記法（`LINE_ONLY`）を
# ここに置くと、ルビがブロック境界をまたぐような病的な入力になり、検出したい
# 差ではなく生成器の作りが差として出てしまう。
INLINE_CONTEXTS = {
    "ぶら下げ閉じ行",
    "ブロック閉じ行",
    "行頭",
    "行末",
    "注記付き範囲",
    "ルビ親文字",
    "ルビが前",
    "ルビが後",
    "外字に挟まれ",
}

# 複数行にわたる記法（名前の接頭辞で判定する）。
LINE_ONLY_PREFIXES = ("字詰め幅",)


def is_line_only(notation_name):
    return notation_name.startswith(LINE_ONLY_PREFIXES)


CONTEXTS = [
    ("本文", ctx_plain),
    ("行頭", ctx_line_head),
    ("行末", ctx_line_tail),
    ("字下げ", ctx_jisage),
    ("ぶら下げ", ctx_burasage),
    ("見出しブロック", ctx_midashi_block),
    ("罫囲みブロック", ctx_keigakomi_block),
    ("字詰めブロック", ctx_jizume_block),
    ("注記付き範囲", ctx_annotation_range),
    ("ルビ親文字", ctx_inside_ruby_base),
    ("二重入れ子", ctx_nested_twice),
    ("三段入れ子", ctx_deep_nest),
    ("ルビが前", ctx_with_ruby_before),
    ("ルビが後", ctx_with_ruby_after),
    ("外字に挟まれ", ctx_between_gaiji),
    ("本文1行目", ctx_body_first_line),
    ("空行に挟まれ", ctx_between_blank_lines),
    ("ブロック閉じ直後", ctx_after_block_close),
    ("ブロック開き直前", ctx_before_block_open),
    ("ぶら下げ先頭", ctx_burasage_first),
    ("ぶら下げ末尾", ctx_burasage_last),
    ("ぶら下げ閉じ行", ctx_burasage_close_line),
    ("ブロック閉じ行", ctx_block_close_line),
    ("本文終わり後", ctx_after_text),
    ("後付け", ctx_trailer),
]

# 参照実装と**意図的に**違えている組み合わせ。ここに載せる条件は
# 「なぜ違えるかがコード側に書いてある」こと（根拠の無い除外はしない）。
KNOWN_DIVERGENCES = {
    "ルビの入れ子": (
        "`｜東京《とう《きょう》》` のようにルビの中にルビを書いた場合。"
        "参照は再帰的に処理するが、こちらはトークナイザが平坦に切る。"
        "実文書に出ず、再帰化はオラクルへの回帰リスクに見合わないため保留"
    ),
    "左ルビ[外字]": (
        "注記の対象に外字注記を書いた `［＃「※［＃…］」の左に…のルビ］`。"
        "トークナイザが最初の ］ で切るため中身がずれる。入れ子の系統として保留"
    ),
    "外字の入れ子": (
        "`※［＃「※［＃「一」］」］` のように外字注記の中に外字注記を書いた場合。"
        "ルビの入れ子と同じ理由で保留"
    ),
    "注記ルビ": (
        "参照実装は注記形の句点コード外字で基底を落として外字だけ出す。"
        "node/reference.rs の RefSpec::EmbeddedGaiji 参照（こちらは正しくルビにする）"
    ),
}


# 変換オプション（オラクルは既定でしか回らないので、ここで押さえる）。
# 参照実装 bin/aozora2html と本実装の CLI で同じ綴りなので、そのまま両方へ渡す。
OPTIONS = [
    ("既定", []),
    ("jisx0213", ["--use-jisx0213"]),
    ("unicode", ["--use-unicode"]),
]


# ---------------------------------------------------------------------------
# 文書全体の形（ヘッダの行数・注記セクション・改行や末尾の作り）
# ---------------------------------------------------------------------------

# ヘッダは行数で解釈が変わり、参照は 2〜6 行だけを解釈して 1 行と 7 行以上は
# 題名だけにする。空行を欠くと注記セクションの罫線までがヘッダになる。
HEADER_SHAPES = [
    ("見出し1行", ["作品名"]),
    ("2行", ["作品名", "著者"]),
    ("3行:原題", ["作品名", "Original Title", "著者"]),
    ("3行:副題", ["作品名", "副題", "著者"]),
    ("3行:訳者", ["作品名", "著者", "訳者訳"]),
    ("4行", ["作品名", "副題", "著者", "訳者訳"]),
    ("5行", ["作品名", "Original", "副題", "著者", "訳者訳"]),
    ("6行", ["作品名", "Original", "副題", "Original Sub", "著者", "訳者訳"]),
    ("7行", ["作品名", "a", "b", "c", "d", "e", "訳者訳"]),
    ("12行", ["作品名"] + [f"行{i}" for i in range(10)] + ["訳者訳"]),
    ("ルビ入り", ["作品名《さくひんめい》", "著者《ちょしゃ》"]),
    ("｜入り", ["｜作品名《さくひんめい》", "著者"]),
    ("編者", ["作品名", "だれか編"]),
    ("編訳", ["作品名", "だれか編訳"]),
    ("校訂", ["作品名", "だれか校訂"]),
]

RULE = "-------------------------------------------------------"
CHUUKI = [RULE, "【テキスト中に現れる記号について】", "", "《》：ルビ", "（例）小径《こみち》", RULE]


def header_documents():
    """ヘッダの形 × 注記セクションの有無。本文は共通の 1 行。"""
    docs = []
    for name, head in HEADER_SHAPES:
        for chuuki_name, chuuki in [("注記なし", []), ("注記あり", CHUUKI)]:
            docs.append(
                (
                    f"ヘッダ[{name}/{chuuki_name}]",
                    head + [""] + chuuki + ["本文の東京《とうきょう》。", "", "底本：「テスト」"],
                )
            )
    return docs


def boundary_documents():
    """改行・末尾・空白まわりの作り。ファイルの終わり方は行分割の境界そのもの。"""
    base = ["作品名", "著者", "", "本文。", "", "底本：「テスト」"]
    return [
        ("境界[末尾改行あり]", base),
        ("境界[本文が空行で始まる]", ["作品名", "著者", "", "", "本文。", "", "底本：「テスト」"]),
        ("境界[本文が空行だけ]", ["作品名", "著者", "", "", "", "底本：「テスト」"]),
        ("境界[底本なし]", ["作品名", "著者", "", "本文。"]),
        ("境界[ヘッダのみ]", ["作品名", "著者"]),
        ("境界[空行のみ]", ["", ""]),
        ("境界[本文終わり]", ["作品名", "著者", "", "本文。", "［＃本文終わり］", "あとがき。", "", "底本：「テスト」"]),
        ("境界[全角空白の行]", ["作品名", "著者", "", "\u3000", "本文。", "", "底本：「テスト」"]),
        ("境界[罫線が1本だけ]", ["作品名", "著者", "", RULE, "本文。", "", "底本：「テスト」"]),
        ("境界[ヘッダ直後が底本]", ["作品名", "著者", "", "底本：「テスト」"]),
    ]


def block_nesting_documents():
    """ブロック文脈どうしの入れ子を総当たりする。閉じの順・暗黙閉じに効く。"""
    blocks = [
        ("字下げ", "［＃ここから２字下げ］", "［＃ここで字下げ終わり］"),
        ("ぶら下げ", "［＃ここから２字下げ、折り返して４字下げ］", "［＃ここで字下げ終わり］"),
        ("罫囲み", "［＃ここから罫囲み］", "［＃ここで罫囲み終わり］"),
        ("横組み", "［＃ここから横組み］", "［＃ここで横組み終わり］"),
        ("キャプション", "［＃ここからキャプション］", "［＃ここでキャプション終わり］"),
        ("大きな文字", "［＃ここから１段階大きな文字］", "［＃ここで大きな文字終わり］"),
        ("太字", "［＃ここから太字］", "［＃ここで太字終わり］"),
        ("斜体", "［＃ここから斜体］", "［＃ここで斜体終わり］"),
        ("字詰め", "［＃ここから１０字詰め］", "［＃ここで字詰め終わり］"),
        ("見出し", "［＃ここから中見出し］", "［＃ここで中見出し終わり］"),
    ]
    docs = []
    for outer_name, o_open, o_close in blocks:
        for inner_name, i_open, i_close in blocks:
            docs.append(
                (
                    f"入れ子[{outer_name}>{inner_name}]",
                    ["作品名", "著者", "", "前。", o_open, "外側。", i_open, "内側。",
                     i_close, "外側2。", o_close, "後。", "", "底本：「テスト」"],
                )
            )
            # 閉じ忘れ（暗黙閉じ）も見る。参照が停止するものは skip になる。
            docs.append(
                (
                    f"暗黙閉じ[{outer_name}>{inner_name}]",
                    ["作品名", "著者", "", "前。", o_open, "外側。", i_open, "内側。",
                     o_close, "後。", "", "底本：「テスト」"],
                )
            )
    return docs



# ルビの親文字取りは文字種の境目で切れる（漢字・かな・カナ・英数・記号）。
# 前方参照の対象取りと同じ機構なので、境目の組み合わせを振る。
RUBY_BASES = [
    ("漢字", "東京"),
    ("ひらがな", "とうきょう"),
    ("カタカナ", "トウキョウ"),
    ("英数", "Tokyo123"),
    ("記号", "＊＊"),
    ("漢字かな", "東京と"),
    ("かな漢字", "と東京"),
    ("漢字英数", "東京Tokyo"),
    ("外字", "※［＃「口＋世」、第3水準1-15-6］"),
    ("空", ""),
]


def ruby_notations():
    """ルビの書き方 × 親文字の文字種。前文にテキストを置いて境目を作る。"""
    out = []
    for name, base in RUBY_BASES:
        out.append((f"ルビ[{name}]", f"まえ{base}《るび》"))
        out.append((f"ルビ｜[{name}]", f"まえ｜{base}《るび》"))
        out.append((f"左ルビ[{name}]", f"まえ{base}［＃「{base}」の左に「るび」のルビ］"))
        out.append((f"傍記[{name}]", f"まえ{base}［＃「{base}」に「＊」の傍記］"))
        out.append((f"注記ルビ2[{name}]", f"まえ{base}［＃「{base}」に「ちゅう」の注記］"))
    return out


# ブロックの閉じ方。参照は「ここで…終わり」「…終わり」「EOF」「別ブロックに
# 押し出される暗黙閉じ」で改行の出し方が変わる（CloseKind の由来）。
def close_style_documents():
    docs = []
    variants = [
        ("明示", ["［＃ここから２字下げ］", "中身。", "［＃ここで字下げ終わり］"]),
        ("bare", ["［＃ここから２字下げ］", "中身。", "［＃字下げ終わり］"]),
        ("送り仮名なし", ["［＃ここから２字下げ］", "中身。", "［＃ここで字下げ終り］"]),
        ("閉じ忘れEOF", ["［＃ここから２字下げ］", "中身。"]),
        ("同行に閉じ", ["［＃ここから２字下げ］", "中身。［＃ここで字下げ終わり］"]),
        ("開いて即閉じ", ["［＃ここから２字下げ］", "［＃ここで字下げ終わり］"]),
        ("兄弟で暗黙閉じ", ["［＃ここから２字下げ］", "中身。", "［＃ここから４字下げ］", "次。", "［＃ここで字下げ終わり］"]),
        ("ぶら下げで暗黙閉じ", ["［＃ここから２字下げ］", "中身。", "［＃ここから２字下げ、折り返して４字下げ］", "次。", "［＃ここで字下げ終わり］"]),
    ]
    for name, lines in variants:
        docs.append(
            (f"閉じ方[{name}]", ["作品名", "著者", "", "前。"] + lines + ["後。", "", "底本：「テスト」"])
        )
    return docs

def ctx_document(lines):
    """文書モード用。`lines`（行のリスト）をそのまま文書にする。

    多重処理に渡すのでモジュール関数にしておく（ラムダは pickle できない）。
    """
    return list(lines)


def all_documents(kind):
    if kind == "header":
        return header_documents()
    if kind == "boundary":
        return boundary_documents()
    if kind == "nest":
        return block_nesting_documents()
    if kind == "close":
        return close_style_documents()
    return (
        header_documents()
        + boundary_documents()
        + block_nesting_documents()
        + close_style_documents()
    )

# ---------------------------------------------------------------------------
# 実行
# ---------------------------------------------------------------------------


def build_source(ctx_fn, notation, whole_document=False):
    lines = ctx_fn(notation) if whole_document else HEADER + ctx_fn(notation)
    if not whole_document and not any(l.startswith("底本：") for l in lines):
        lines += FOOTER
    return ("\r\n".join(lines) + "\r\n").encode("cp932", errors="strict")


def run_case(case):
    ctx_name, ctx_fn, notation_name, notation, opt_name, opt_args = case
    try:
        src = build_source(ctx_fn, notation, whole_document=(ctx_name == "文書"))
    except UnicodeEncodeError as e:
        return (ctx_name, notation_name, opt_name, "skip", f"cp932 にできない: {e}", None)

    work = Path(tempfile.mkdtemp(prefix="matrix_"))
    try:
        txt = work / "in.txt"
        txt.write_bytes(src)

        ref_out = work / "ref.html"
        # オプションは**両方**に渡す。参照にだけ渡し忘れると、オプション経路の
        # セルが全部「食い違い」に見える（一度そうなった）。
        r = subprocess.run(
            ["ruby", "-Ilib", "bin/aozora2html", *opt_args, str(txt), str(ref_out)],
            cwd=RUBY_IMPL,
            capture_output=True,
        )
        if r.returncode != 0 or not ref_out.exists():
            # 参照が停止した入力には正解が無い（判定対象外）。
            msg = r.stdout.decode("cp932", "replace").strip().replace("\n", " ")
            return (ctx_name, notation_name, opt_name, "skip", msg[:120], None)
        ref = ref_out.read_bytes()

        g = subprocess.run(
            [str(AOZORA2), "html", *opt_args, str(txt)], capture_output=True
        )
        if g.returncode != 0:
            return (
                ctx_name,
                notation_name,
                opt_name,
                "error",
                g.stderr.decode("utf-8", "replace").strip()[:120],
                None,
            )
        gen = g.stdout

        if gen == ref:
            return (ctx_name, notation_name, opt_name, "match", "", None)
        known = next(
            (k for k in KNOWN_DIVERGENCES if k in notation_name.split("＋")), None
        )
        if known:
            return (
                ctx_name,
                notation_name,
                opt_name,
                "known",
                KNOWN_DIVERGENCES[known],
                None,
            )
        return (
            ctx_name,
            notation_name,
            opt_name,
            "diff",
            first_diff(ref, gen),
            (src, ref, gen),
        )
    finally:
        shutil.rmtree(work, ignore_errors=True)


def first_diff(ref, gen):
    """最初に食い違う行を人が読める形で返す。"""
    a = ref.decode("cp932", "replace").replace("\r\n", "\n").split("\n")
    b = gen.decode("cp932", "replace").replace("\r\n", "\n").split("\n")
    for i in range(max(len(a), len(b))):
        x = a[i] if i < len(a) else "(無し)"
        y = b[i] if i < len(b) else "(無し)"
        if x != y:
            return f"行{i + 1}\n      参照: {x[:150]}\n      実装: {y[:150]}"
    return "(行単位では同一。改行コードの差)"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--filter", help="記法名・文脈名にこの文字列を含むセルだけ")
    ap.add_argument("--jobs", type=int, default=os.cpu_count())
    ap.add_argument("--keep", action="store_true", help="食い違ったセルの入出力を残す")
    ap.add_argument("--options", action="store_true", help="変換オプションも掛ける")
    ap.add_argument(
        "--set",
        choices=["base", "numeric", "degenerate", "ruby"],
        default="base",
        help="記法の集合（base=通常、numeric=幅や段階の書き方、degenerate=退化入力）",
    )
    ap.add_argument(
        "--docs",
        choices=["all", "header", "boundary", "nest", "close"],
        help="記法ではなく**文書全体の形**を振る（ヘッダの行数・改行境界・ブロック入れ子）",
    )
    ap.add_argument(
        "--pairs",
        action="store_true",
        help="記法どうしを同じ行に並べて総当たりする（文脈は本文とぶら下げ）",
    )
    args = ap.parse_args()

    # リリースバイナリが古いと「直したのに落ちる」で時間を溶かすので、毎回建て直す。
    if not RUBY_IMPL.is_dir():
        sys.exit(f"参照実装が見つかりません: {RUBY_IMPL}（RUBY_IMPL で指定できます）")
    build = subprocess.run(
        ["cargo", "build", "--release", "-p", "aozora2"],
        cwd=AOZORA2.parents[2],
        capture_output=True,
    )
    if build.returncode != 0:
        sys.exit(build.stderr.decode("utf-8", "replace"))
    if not AOZORA2.exists():
        sys.exit(f"aozora2 が見つかりません: {AOZORA2}（AOZORA2 で指定できます）")

    opts = OPTIONS if args.options else OPTIONS[:1]
    notations = all_notations("" if args.set == "base" else args.set)
    if args.docs:
        # 文書全体を作るので文脈は使わない（ctx は素通しのラムダ）。
        cases = [
            ("文書", ctx_document, name, lines, on, oa)
            for (name, lines), (on, oa) in itertools.product(all_documents(args.docs), opts)
            if not args.filter or args.filter in name
        ]
    elif args.pairs:
        # 記法 A の直後に記法 B を置く。前方参照の対象取り・バッファの積み方・
        # 行末判定は「同じ行に何が同居するか」で変わるので、対を総当たりする。
        pair_ctx = [c for c in CONTEXTS if c[0] in ("本文", "ぶら下げ")]
        cases = [
            (cn, cf, f"{an}＋{bn}", at + bt, on, oa)
            for (cn, cf), (an, at), (bn, bt), (on, oa) in itertools.product(
                pair_ctx, notations, notations, opts
            )
            if not args.filter or args.filter in an or args.filter in bn
        ]
    else:
        cases = [
            (cn, cf, nn, nt, on, oa)
            for (cn, cf), (nn, nt), (on, oa) in itertools.product(
                CONTEXTS, notations, opts
            )
            if (not args.filter or args.filter in nn or args.filter in cn)
            and not (is_line_only(nn) and cn in INLINE_CONTEXTS)
        ]
    print(f"{len(cases)} セルを検査します（並列 {args.jobs}）")

    counts = {"match": 0, "diff": 0, "known": 0, "skip": 0, "error": 0}
    diffs = []
    with ProcessPoolExecutor(max_workers=args.jobs) as ex:
        for res in ex.map(run_case, cases, chunksize=4):
            counts[res[3]] += 1
            if res[3] in ("diff", "error"):
                diffs.append(res)

    print()
    for k, label in [
        ("match", "一致"),
        ("diff", "食い違い"),
        ("known", "既知の意図的な差"),
        ("error", "変換エラー"),
        ("skip", "対象外（参照が停止）"),
    ]:
        print(f"  {label:<20} {counts[k]}")

    if diffs:
        print(f"\n=== 食い違い {len(diffs)} 件 ===")
        keep = Path("matrix_out")
        if args.keep:
            keep.mkdir(exist_ok=True)
        for i, (cn, nn, on, kind, detail, payload) in enumerate(diffs):
            tag = f"[{cn}] {nn}" + (f" ({on})" if on != "既定" else "")
            print(f"\n  {tag}\n      {detail}")
            if args.keep and payload:
                src, ref, gen = payload
                stem = keep / f"{i:03d}"
                stem.with_suffix(".txt").write_bytes(src)
                stem.with_suffix(".ref.html").write_bytes(ref)
                stem.with_suffix(".gen.html").write_bytes(gen)
        if args.keep:
            print(f"\n  入出力を {keep}/ に残しました")

    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
