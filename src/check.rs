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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    let doctype_equal = rdoctype == gdoctype;
    // 世代差は参照側・生成側の両方から同じ手順で取り除く
    if opts.canonical {
        canonical::canonicalize(&mut rtree);
        canonical::canonicalize(&mut gtree);
    }

    // 領域ごとの集計は、バイト一致でも必ず算出する（打ち切ると存在しない領域まで
    // 「一致」と数えてしまい、領域別の母数が狂う）。
    let regions = compare_regions(&rtree, &gtree);
    let diffs = diff::compare(&rtree, &gtree);

    let (encoded, _, _) = SHIFT_JIS.encode(&loaded.generated);
    let byte_equal = !opts.canonical && encoded.as_ref() == loaded.reference_bytes.as_slice();
    let status = match (byte_equal, diffs.is_empty() && doctype_equal) {
        (true, _) => Status::Exact,
        (false, true) => Status::Equivalent,
        (false, false) => Status::Different,
    };

    Outcome {
        card: p.card.clone(),
        work: p.work.clone(),
        zip: p.zip.clone(),
        html,
        status,
        reference_had_decode_error: loaded.had_decode_error,
        ambiguous_pairing: p.ambiguous,
        doctype_equal,
        regions,
        diffs,
        error: None,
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
