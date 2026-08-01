//! 1 ペア（テキスト ZIP と基準 HTML）を変換して突き合わせる。

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use encoding_rs::SHIFT_JIS;
use serde::{Deserialize, Serialize};

use aozora2::html::RenderOptions;

use crate::canonical;
use crate::diff::{self, Diff};
use crate::dom::{NNode, NormOpts, parse_document_tree};
use crate::pairs::Pair;
use crate::region::{self, REGIONS};

/// 1 ペアの判定。**網羅一致で扱うこと**（`_` を置くと変種を足したときに表示や
/// 集計が黙って誤った分類を選ぶ）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Shift_JIS のバイト列が丸ごと一致した
    Exact,
    /// バイトは違うが、正規化した DOM としては等価
    Equivalent,
    /// 構造に差がある
    Different,
    /// 変換や読み込みに失敗した
    Error,
}

impl Status {
    pub const ALL: [Status; 4] = [
        Status::Exact,
        Status::Equivalent,
        Status::Different,
        Status::Error,
    ];

    /// JSON に出る綴り。**これが唯一の真実**で、直列化も読み戻しもここを通る
    /// （serde の派生に任せると、表示用の綴りと二重管理になって黙ってずれる）。
    pub fn name(self) -> &'static str {
        match self {
            Status::Exact => "exact",
            Status::Equivalent => "equivalent",
            Status::Different => "different",
            Status::Error => "error",
        }
    }

    /// 集計表に出す見出し
    pub fn label(self) -> &'static str {
        match self {
            Status::Exact => "バイト一致",
            Status::Equivalent => "構造的に等価",
            Status::Different => "構造差あり",
            Status::Error => "変換エラー",
        }
    }

    /// 合格（バイト一致か構造的に等価）か
    pub fn passed(self) -> bool {
        match self {
            Status::Exact | Status::Equivalent => true,
            Status::Different | Status::Error => false,
        }
    }
}

impl serde::Serialize for Status {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Status {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        Status::ALL
            .into_iter()
            .find(|s| s.name() == name)
            .ok_or_else(|| serde::de::Error::custom(format!("不明な status: {name}")))
    }
}

/// 1 ペアの検査結果。
///
/// **この JSON の形は Ruby 側との契約**（`defects.rb`・`analyze.rb`・`snapshot.rb` と
/// 基準ファイルが `status`・`zip`・`work`・`regions`・`diffs`・`doctype_equal` を
/// 名前で読む）。項目名を変えても Rust 側は何も壊れず、Ruby 側だけが静かに壊れる。
#[derive(Debug, Serialize)]
pub struct Outcome {
    pub card: String,
    pub work: String,
    pub zip: PathBuf,
    pub html: PathBuf,
    pub status: Status,
    /// 参照 HTML の Shift_JIS デコードで置換文字が出たか
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reference_had_decode_error: bool,
    /// 版が複数あり対応付けを推定した
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ambiguous_pairing: bool,
    /// DOCTYPE が一致したか（quirks モードを左右するため構造比較とは別に見る）
    pub doctype_equal: bool,
    /// 領域ごとの一致状況
    pub regions: BTreeMap<String, RegionResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diffs: Vec<Diff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RegionResult {
    /// present_both / reference_only / generated_only / absent
    pub presence: &'static str,
    pub equal: bool,
    pub diff_count: usize,
}

/// 1 ペアを検査するときの設定
pub struct CheckOpts<'a> {
    pub norm: &'a NormOpts,
    /// 公開 HTML の世代差を両側から取り除く。
    /// **この指定があると `Exact` は出ない**——世代差を潰したあとの木を比べるので、
    /// バイト一致を主張できる状態ではなくなるため。
    pub canonical: bool,
    /// 参照実装の出力を基準にする場合、そのキャッシュディレクトリ
    pub oracle_dir: Option<&'a Path>,
}

/// 読み込みと変換の結果。バイト列も返すのは、バイト一致の判定に使うため
/// （デコード済み文字列だけ返すと同じファイルを二度読むことになる）。
struct Loaded {
    generated: String,
    reference: String,
    reference_bytes: Vec<u8>,
    had_decode_error: bool,
}

pub fn check(p: &Pair, opts: &CheckOpts) -> Outcome {
    let html = match opts.oracle_dir {
        Some(dir) => oracle_path(dir, p),
        None => p.html.clone(),
    };
    let loaded = match load(p, opts.oracle_dir) {
        Ok(v) => v,
        Err(e) => return failed(p, html, e),
    };

    let (mut rtree, rdoctype) = parse_document_tree(&loaded.reference, opts.norm);
    let (mut gtree, gdoctype) = parse_document_tree(&loaded.generated, opts.norm);
    // 世代差は参照側・生成側の両方から同じ手順で取り除く
    if opts.canonical {
        canonical::canonicalize(&mut rtree);
        canonical::canonicalize(&mut gtree);
    }

    let (encoded, _, _) = SHIFT_JIS.encode(&loaded.generated);
    let byte_equal = !opts.canonical && encoded.as_ref() == loaded.reference_bytes.as_slice();
    let judged = judge(&rtree, &gtree, rdoctype == gdoctype, byte_equal);

    Outcome {
        card: p.card.clone(),
        work: p.work.clone(),
        zip: p.zip.clone(),
        html,
        status: judged.status,
        reference_had_decode_error: loaded.had_decode_error,
        ambiguous_pairing: p.ambiguous,
        doctype_equal: judged.doctype_equal,
        regions: judged.regions,
        diffs: judged.diffs,
        error: None,
    }
}

/// 木どうしを比べて出た判定
pub struct Judgement {
    pub status: Status,
    pub doctype_equal: bool,
    pub regions: BTreeMap<String, RegionResult>,
    pub diffs: Vec<Diff>,
}

/// 判定の規則。**I/O を持たない**ので、木とバイト一致の可否さえ渡せば書庫なしで
/// 確かめられる（`check` は読み込みと組み立てだけを受け持つ）。
pub fn judge(rtree: &NNode, gtree: &NNode, doctype_equal: bool, byte_equal: bool) -> Judgement {
    // 領域ごとの集計は、バイト一致でも必ず算出する（打ち切ると存在しない領域まで
    // 「一致」と数えてしまい、領域別の母数が狂う）。
    let regions = compare_regions(rtree, gtree);
    let diffs = diff::compare(rtree, gtree);
    let status = match (byte_equal, diffs.is_empty() && doctype_equal) {
        (true, _) => Status::Exact,
        (false, true) => Status::Equivalent,
        (false, false) => Status::Different,
    };
    Judgement {
        status,
        doctype_equal,
        regions,
        diffs,
    }
}

fn failed(p: &Pair, html: PathBuf, error: String) -> Outcome {
    Outcome {
        card: p.card.clone(),
        work: p.work.clone(),
        zip: p.zip.clone(),
        html,
        status: Status::Error,
        reference_had_decode_error: false,
        ambiguous_pairing: p.ambiguous,
        doctype_equal: true,
        regions: BTreeMap::new(),
        diffs: Vec::new(),
        error: Some(error),
    }
}

fn compare_regions(rtree: &NNode, gtree: &NNode) -> BTreeMap<String, RegionResult> {
    let mut out = BTreeMap::new();
    for r in REGIONS {
        let result = match (region::extract(rtree, r), region::extract(gtree, r)) {
            (Some(a), Some(b)) => {
                let d = diff::compare(a, b);
                RegionResult {
                    presence: "present_both",
                    equal: d.is_empty(),
                    diff_count: d.len(),
                }
            }
            (Some(_), None) => RegionResult {
                presence: "reference_only",
                equal: false,
                diff_count: 1,
            },
            (None, Some(_)) => RegionResult {
                presence: "generated_only",
                equal: false,
                diff_count: 1,
            },
            (None, None) => RegionResult {
                presence: "absent",
                equal: true,
                diff_count: 0,
            },
        };
        out.insert(r.name.to_string(), result);
    }
    out
}

/// ZIP を読んで変換し、基準 HTML をバイト列とデコード済み文字列の両方で返す
fn load(p: &Pair, oracle_dir: Option<&Path>) -> Result<Loaded, String> {
    let bytes = aozora_core::zip::read_first_txt_from_zip(&p.zip)
        .map_err(|e| format!("ZIP を読めません: {e}"))?;
    let input = aozora_core::encoding::decode_to_utf8(&bytes);
    let generated = aozora2::html::convert(&input, &RenderOptions::new());

    let reference_bytes = read_reference_bytes(p, oracle_dir).ok_or_else(|| match oracle_dir {
        Some(dir) => format!("基準 HTML を読めません: {}", oracle_path(dir, p).display()),
        None => format!("参照 HTML を読めません: {}", p.html.display()),
    })?;
    let (reference, _, had_decode_error) = SHIFT_JIS.decode(&reference_bytes);
    Ok(Loaded {
        generated,
        reference: reference.into_owned(),
        reference_bytes,
        had_decode_error,
    })
}

/// 基準側のバイト列。オラクルを使う場合は gzip を展開して返す。
fn read_reference_bytes(p: &Pair, oracle_dir: Option<&Path>) -> Option<Vec<u8>> {
    match oracle_dir {
        None => fs::read(&p.html).ok(),
        Some(dir) => {
            let compressed = fs::read(oracle_path(dir, p)).ok()?;
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(compressed.as_slice())
                .read_to_end(&mut out)
                .ok()?;
            Some(out)
        }
    }
}

pub fn oracle_path(dir: &Path, p: &Pair) -> PathBuf {
    dir.join(&p.card).join(format!("{}.html.gz", p.work))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::parse_and_normalize;

    fn tree(html: &str) -> NNode {
        parse_and_normalize(html, &NormOpts::default())
    }

    /// 判定の規則: バイトが一致していれば構造を見るまでもなく Exact、
    /// バイトが違っても構造が同じなら Equivalent、どちらも違えば Different。
    #[test]
    fn status_follows_byte_and_structure() {
        let same = tree("<div class=\"main_text\">本文</div>");
        let other = tree("<div class=\"main_text\">別</div>");

        assert_eq!(judge(&same, &same, true, true).status, Status::Exact);
        assert_eq!(judge(&same, &same, true, false).status, Status::Equivalent);
        assert_eq!(judge(&same, &other, true, false).status, Status::Different);
        // DOCTYPE が違えば構造が同じでも等価とは言わない
        assert_eq!(judge(&same, &same, false, false).status, Status::Different);
    }

    /// 領域は「両方にある / 片方だけ / どちらにも無い」を区別する。
    /// 無い領域を「一致」と数えると領域別の母数が狂う。
    #[test]
    fn region_presence_is_recorded() {
        let with = tree("<html><body><div class=\"main_text\">本文</div></body></html>");
        let without = tree("<html><body><p>x</p></body></html>");

        let j = judge(&with, &without, true, false);
        assert_eq!(j.regions["main_text"].presence, "reference_only");
        assert_eq!(j.regions["after_text"].presence, "absent");
        assert!(j.regions["after_text"].equal, "無い領域は不一致に数えない");

        let j = judge(&without, &with, true, false);
        assert_eq!(j.regions["main_text"].presence, "generated_only");
    }

    /// JSON の綴りは name() 由来。書き出して読み戻すと元に戻る。
    #[test]
    fn status_round_trips_through_json() {
        for s in Status::ALL {
            let json = serde_json::to_string(&s).unwrap();
            assert_eq!(json, format!("\"{}\"", s.name()));
            assert_eq!(serde_json::from_str::<Status>(&json).unwrap(), s);
        }
    }
}
