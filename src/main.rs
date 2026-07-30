//! aozora2 の HTML 変換結果を、青空文庫が公開している HTML と構造比較する。
//!
//! バイト一致ではなく、HTML Living Standard のパースアルゴリズム（html5ever）で
//! 両方を DOM に落とし、CSS の空白処理・属性順序の非依存性といった
//! 「規格上の等価性」を織り込んだうえで木を突き合わせる。

mod canonical;
mod diff;
mod dom;
mod region;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use clap::Parser;
use encoding_rs::SHIFT_JIS;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use aozora2::html::RenderOptions;
use diff::Diff;
use dom::{NormOpts, parse_document_tree};
use region::REGIONS;

#[derive(Parser, Debug)]
#[command(about = "aozora2 の HTML 変換結果を青空文庫の公開 HTML と構造比較する")]
struct Args {
    /// aozorabunko の cards ディレクトリ
    #[arg(long, default_value = "../aozorabunko/cards")]
    cards: PathBuf,

    /// 結果を書き出す JSONL のパス
    #[arg(long, default_value = "results.jsonl")]
    out: PathBuf,

    /// 先頭 N 件だけ処理する（0 なら全件）
    #[arg(long, default_value_t = 0)]
    limit: usize,

    /// パスにこの文字列を含むペアだけ処理する
    #[arg(long)]
    filter: Option<String>,

    /// 空白の畳み込みを行わず、テキストノードを字面どおり比較する
    #[arg(long)]
    strict_whitespace: bool,

    /// script / style の中身を比較対象から外す
    #[arg(long)]
    ignore_script_content: bool,

    /// 参照側・生成側の両方から公開 HTML の世代差を取り除いてから比較する。
    /// 過去の公開 HTML に対する回帰テストではこれを使う。
    #[arg(long)]
    canonical: bool,

    /// 参照実装 aozora2html の出力を基準にする。build_oracle.sh で作った
    /// ディレクトリを指定する。公開 HTML の代わりにこちらと比較する。
    #[arg(long)]
    oracle_dir: Option<PathBuf>,

    /// ペアの一覧を "<zip> <card> <work>" 形式で出力して終了する
    #[arg(long)]
    list_pairs: bool,

    /// 1 ペアだけ処理して差分を人間向けに表示する（ZIP のパスを指定）
    #[arg(long)]
    explain: Option<PathBuf>,

    /// 回帰テストの基準として使う簡易版（作品と合否だけ）を書き出す
    #[arg(long)]
    baseline_out: Option<PathBuf>,

    /// 過去の結果ファイルと突き合わせ、悪化した作品を報告する。
    /// 悪化があれば終了コード 1 を返すので CI でそのまま使える。
    #[arg(long)]
    baseline: Option<PathBuf>,

    /// 並列数（0 なら自動）
    #[arg(long, default_value_t = 0)]
    jobs: usize,
}

#[derive(Debug, Clone, Serialize)]
struct Pair {
    card: String,
    work: String,
    zip: PathBuf,
    html: PathBuf,
    /// 同じ作品に複数の版があり、対応付けを版番号の近さで推定した
    ambiguous: bool,
}

#[derive(Debug, Serialize)]
struct Outcome {
    card: String,
    work: String,
    zip: PathBuf,
    html: PathBuf,
    /// exact / equivalent / different / error
    status: &'static str,
    /// 参照 HTML の Shift_JIS デコードで置換文字が出たか
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    reference_had_decode_error: bool,
    /// 版が複数あり対応付けを推定した
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    ambiguous_pairing: bool,
    /// DOCTYPE が一致したか（quirks モードを左右するため構造比較とは別に見る）
    doctype_equal: bool,
    /// 領域ごとの一致状況
    regions: BTreeMap<String, RegionResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diffs: Vec<Diff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct RegionResult {
    /// present_both / reference_only / generated_only / absent
    presence: &'static str,
    equal: bool,
    diff_count: usize,
}

fn main() {
    let args = Args::parse();
    if args.jobs > 0 {
        rayon::ThreadPoolBuilder::new()
            .num_threads(args.jobs)
            .build_global()
            .expect("failed to configure the thread pool");
    }

    let base = if args.strict_whitespace {
        NormOpts::strict()
    } else {
        NormOpts::default()
    };
    let norm = NormOpts {
        ignore_script_content: args.ignore_script_content,
        ..base
    };

    let check_opts = CheckOpts {
        norm: &norm,
        canonical: args.canonical,
        oracle_dir: args.oracle_dir.as_deref(),
    };

    if args.list_pairs {
        for p in collect_pairs(&args.cards) {
            println!("{} {} {}", p.zip.display(), p.card, p.work);
        }
        return;
    }

    if let Some(zip) = &args.explain {
        explain(zip, &check_opts);
        return;
    }

    let mut pairs = collect_pairs(&args.cards);
    if let Some(f) = &args.filter {
        pairs.retain(|p| p.zip.to_string_lossy().contains(f.as_str()));
    }
    if args.limit > 0 {
        pairs.truncate(args.limit);
    }
    eprintln!("{} 件のペアを比較します", pairs.len());
    if args.canonical {
        eprintln!("世代差を正規化して比較します。次の差は検出されません:");
        for m in canonical::MASKED {
            eprintln!("  - {m}");
        }
    }

    let outcomes: Vec<Outcome> = pairs.par_iter().map(|p| check(p, &check_opts)).collect();

    let mut f = fs::File::create(&args.out).expect("failed to create the output file");
    for o in &outcomes {
        writeln!(f, "{}", serde_json::to_string(o).unwrap()).unwrap();
    }

    if let Some(path) = &args.baseline_out {
        let mut f = fs::File::create(path).expect("failed to create the baseline file");
        for o in &outcomes {
            writeln!(
                f,
                "{}",
                serde_json::json!({"card": o.card, "work": o.work, "status": o.status})
            )
            .unwrap();
        }
        eprintln!("基準: {}", path.display());
    }

    summarize(&outcomes);
    eprintln!("\n詳細: {}", args.out.display());

    if let Some(baseline) = &args.baseline {
        let regressions = compare_with_baseline(baseline, &outcomes);
        if regressions > 0 {
            std::process::exit(1);
        }
    }
}

/// 過去の結果と現在の結果を突き合わせる。作品 (card, work) をキーにするので
/// 公開ファイルの版が変わっても追跡できる。
#[derive(Deserialize)]
struct BaselineEntry {
    card: String,
    work: String,
    status: String,
}

fn passed(status: &str) -> bool {
    status == "exact" || status == "equivalent"
}

fn compare_with_baseline(path: &Path, outcomes: &[Outcome]) -> usize {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("\n基準ファイルを読めません {}: {e}", path.display());
            return 0;
        }
    };
    let mut before: BTreeMap<(String, String), String> = BTreeMap::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<BaselineEntry>(line) {
            Ok(e) => {
                before.insert((e.card, e.work), e.status);
            }
            Err(e) => eprintln!("基準ファイルの行を読み飛ばします: {e}"),
        }
    }

    let mut regressed = Vec::new();
    let mut improved = 0usize;
    let mut added = 0usize;
    let mut seen = std::collections::HashSet::new();

    for o in outcomes {
        let key = (o.card.clone(), o.work.clone());
        seen.insert(key.clone());
        match before.get(&key) {
            None => added += 1,
            Some(old) => {
                if passed(old) && !passed(o.status) {
                    regressed.push((o, old.clone()));
                } else if !passed(old) && passed(o.status) {
                    improved += 1;
                }
            }
        }
    }
    let removed = before.keys().filter(|k| !seen.contains(*k)).count();

    println!("\n=== 基準との比較 ({}) ===", path.display());
    println!("  悪化       {:>7}", regressed.len());
    println!("  改善       {:>7}", improved);
    if added > 0 || removed > 0 {
        println!("  新規の作品 {added:>7}");
        println!("  消えた作品 {removed:>7}");
    }
    for (o, old) in regressed.iter().take(50) {
        println!("  [悪化] {} ({} → {})", o.zip.display(), old, o.status);
    }
    if regressed.len() > 50 {
        println!("  … 他 {} 件", regressed.len() - 50);
    }
    regressed.len()
}

/// cards/*/files/ から (テキスト ZIP, 公開 HTML) のペアを作る。
/// 命名規約は `<作品ID>_(ruby|txt|etc)[_<版>].zip` と `<作品ID>_<版>.html`。
fn collect_pairs(cards: &Path) -> Vec<Pair> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(cards)
        .unwrap_or_else(|e| panic!("cards ディレクトリを読めません {}: {e}", cards.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut pairs = Vec::new();
    for dir in dirs {
        let files = dir.join("files");
        let Ok(rd) = fs::read_dir(&files) else {
            continue;
        };
        let card = dir.file_name().unwrap().to_string_lossy().to_string();
        let mut zips: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut htmls: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for entry in rd.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(id) = text_zip_id(&name) {
                zips.entry(id).or_default().push(name);
            } else if let Some(id) = published_html_id(&name) {
                htmls.entry(id).or_default().push(name);
            }
        }
        for (id, zs) in zips {
            let Some(hs) = htmls.get(&id) else { continue };
            // 同じ作品に複数の版がある場合、最新（版番号が最大）の ZIP を選び、
            // それに版番号がいちばん近い HTML を対にする。ZIP と HTML は
            // 同時に生成されるため版番号が隣接する。
            let zip = zs
                .iter()
                .max_by_key(|n| revision(n))
                .expect("ZIP の候補が空になることはない");
            let zrev = revision(zip);
            let html = hs
                .iter()
                .min_by_key(|n| (revision(n) as i64 - zrev as i64).unsigned_abs())
                .expect("HTML の候補が空になることはない");
            pairs.push(Pair {
                card: card.clone(),
                work: id,
                zip: files.join(zip),
                html: files.join(html),
                ambiguous: zs.len() > 1 || hs.len() > 1,
            });
        }
    }
    pairs
}

fn text_zip_id(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".zip")?;
    let (id, rest) = split_leading_digits(stem)?;
    let rest = rest.strip_prefix('_')?;
    let kind = rest.split('_').next()?;
    if !matches!(kind, "ruby" | "txt" | "etc") {
        return None;
    }
    let tail = &rest[kind.len()..];
    if tail.is_empty() || tail.strip_prefix('_').is_some_and(is_all_digits) {
        Some(id)
    } else {
        None
    }
}

fn published_html_id(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".html")?;
    let (id, rest) = split_leading_digits(stem)?;
    let rev = rest.strip_prefix('_')?;
    if is_all_digits(rev) { Some(id) } else { None }
}

fn split_leading_digits(s: &str) -> Option<(String, &str)> {
    let n = s.chars().take_while(char::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    Some((s[..n].to_string(), &s[n..]))
}

fn is_all_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// ファイル名末尾の版番号（`902_ruby_70096.zip` なら 70096）。版番号がなければ 0。
fn revision(name: &str) -> u64 {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.rsplit('_')
        .next()
        .filter(|s| is_all_digits(s))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// 1 ペアを変換し比較する
/// 1 ペアを検査するときの設定
struct CheckOpts<'a> {
    norm: &'a NormOpts,
    /// 公開 HTML の世代差を両側から取り除く
    canonical: bool,
    /// 参照実装の出力を基準にする場合、そのキャッシュディレクトリ
    oracle_dir: Option<&'a Path>,
}

fn check(p: &Pair, opts: &CheckOpts) -> Outcome {
    let mut out = Outcome {
        card: p.card.clone(),
        work: p.work.clone(),
        zip: p.zip.clone(),
        html: match opts.oracle_dir {
            Some(dir) => oracle_path(dir, p),
            None => p.html.clone(),
        },
        status: "error",
        reference_had_decode_error: false,
        ambiguous_pairing: p.ambiguous,
        doctype_equal: true,
        regions: BTreeMap::new(),
        diffs: Vec::new(),
        error: None,
    };

    let (generated, reference, had_err) = match load(p, opts.oracle_dir) {
        Ok(v) => v,
        Err(e) => {
            out.error = Some(e);
            return out;
        }
    };
    out.reference_had_decode_error = had_err;

    // Shift_JIS 出力がバイト単位で一致するか。領域ごとの集計は
    // ここで打ち切らずに必ず算出する（打ち切ると存在しない領域まで
    // 「一致」と数えてしまい、領域別の母数が狂う）。
    let (encoded, _, _) = SHIFT_JIS.encode(&generated);
    let byte_equal = !opts.canonical
        && read_reference_bytes(p, opts.oracle_dir)
            .is_some_and(|raw| encoded.as_ref() == raw.as_slice());

    let (mut rtree, rdoctype) = parse_document_tree(&reference, opts.norm);
    let (mut gtree, gdoctype) = parse_document_tree(&generated, opts.norm);
    out.doctype_equal = rdoctype == gdoctype;
    // 世代差は参照側・生成側の両方から同じ手順で取り除く
    if opts.canonical {
        canonical::canonicalize(&mut rtree);
        canonical::canonicalize(&mut gtree);
    }

    for r in REGIONS {
        let rs = region::extract(&rtree, r);
        let gs = region::extract(&gtree, r);
        let result = match (rs, gs) {
            (Some(a), Some(b)) => {
                let d = diff::compare(&a, &b);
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
        out.regions.insert(r.name.to_string(), result);
    }

    out.diffs = diff::compare(&rtree, &gtree);
    out.status = match (byte_equal, out.diffs.is_empty() && out.doctype_equal) {
        (true, _) => "exact",
        (false, true) => "equivalent",
        (false, false) => "different",
    };
    out
}

/// ZIP を読んで変換し、参照 HTML をデコードして返す
fn load(p: &Pair, oracle_dir: Option<&Path>) -> Result<(String, String, bool), String> {
    let bytes = aozora_core::zip::read_first_txt_from_zip(&p.zip)
        .map_err(|e| format!("ZIP を読めません: {e}"))?;
    let input = aozora_core::encoding::decode_to_utf8(&bytes);
    let generated = aozora2::html::convert(&input, &RenderOptions::new());

    let raw = read_reference_bytes(p, oracle_dir).ok_or_else(|| {
        match oracle_dir {
            Some(dir) => format!("基準 HTML を読めません: {}", oracle_path(dir, p).display()),
            None => format!("参照 HTML を読めません: {}", p.html.display()),
        }
    })?;
    let (reference, _, had_err) = SHIFT_JIS.decode(&raw);
    Ok((generated, reference.into_owned(), had_err))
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

fn oracle_path(dir: &Path, p: &Pair) -> PathBuf {
    dir.join(&p.card).join(format!("{}.html.gz", p.work))
}

/// 1 ペアの差分を人間向けに出力する
fn explain(zip: &Path, opts: &CheckOpts) {
    let dir = zip.parent().expect("ZIP の親ディレクトリがありません");
    let name = zip.file_name().unwrap().to_string_lossy().to_string();
    let id = text_zip_id(&name).expect("青空文庫の命名規約に合わない ZIP です");
    let card = dir
        .parent()
        .and_then(|d| d.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let htmls: Vec<String> = fs::read_dir(dir)
        .expect("ディレクトリを読めません")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| published_html_id(n).as_deref() == Some(id.as_str()))
        .collect();
    let zrev = revision(&name);
    let html = dir.join(
        htmls
            .iter()
            .min_by_key(|n| (revision(n) as i64 - zrev as i64).unsigned_abs())
            .expect("対応する公開 HTML が見つかりません"),
    );

    let pair = Pair {
        card,
        work: id,
        zip: zip.to_path_buf(),
        html,
        ambiguous: htmls.len() > 1,
    };
    let outcome = check(&pair, opts);

    println!("参照: {}", pair.html.display());
    println!("状態: {}", outcome.status);
    if let Some(e) = &outcome.error {
        println!("エラー: {e}");
        return;
    }
    println!("\n領域ごとの一致:");
    for (name, r) in &outcome.regions {
        let mark = if r.equal { "一致  " } else { "不一致" };
        println!("  {name:<32} {mark} ({}, 差分 {})", r.presence, r.diff_count);
    }
    if outcome.diffs.is_empty() {
        return;
    }
    println!("\n差分 ({} 件):", outcome.diffs.len());
    for d in outcome.diffs.iter().take(40) {
        println!("  [{:?}] {}", d.kind, d.path);
        if let Some(a) = &d.attr {
            println!("      属性: {a}");
        }
        if let Some(r) = &d.reference {
            println!("      参照 : {r}");
        }
        if let Some(g) = &d.generated {
            println!("      生成 : {g}");
        }
    }
}

fn summarize(outcomes: &[Outcome]) {
    let total = outcomes.len();
    let mut by_status: BTreeMap<&str, usize> = BTreeMap::new();
    for o in outcomes {
        *by_status.entry(o.status).or_default() += 1;
    }

    let pct = |n: usize| {
        if total == 0 {
            0.0
        } else {
            n as f64 * 100.0 / total as f64
        }
    };

    println!("\n=== 全体 ({total} 件) ===");
    for label in ["exact", "equivalent", "different", "error"] {
        let n = by_status.get(label).copied().unwrap_or(0);
        let desc = match label {
            "exact" => "バイト一致",
            "equivalent" => "構造的に等価",
            "different" => "構造差あり",
            _ => "変換エラー",
        };
        println!("  {desc:<14} {n:>7} ({:>5.2}%)", pct(n));
    }
    let ok = by_status.get("exact").copied().unwrap_or(0)
        + by_status.get("equivalent").copied().unwrap_or(0);
    println!("  {:<14} {ok:>7} ({:>5.2}%)", "合格計", pct(ok));

    println!("\n=== 領域ごと ===");
    for r in REGIONS {
        let mut equal = 0;
        let mut compared = 0;
        for o in outcomes {
            if let Some(res) = o.regions.get(r.name) {
                if res.presence == "absent" {
                    continue;
                }
                compared += 1;
                if res.equal {
                    equal += 1;
                }
            }
        }
        let p = if compared == 0 {
            0.0
        } else {
            equal as f64 * 100.0 / compared as f64
        };
        println!("  {:<32} {equal:>7}/{compared:<7} ({p:>6.2}%)", r.name);
    }

    println!("\n=== 差分の内訳 (上位 25) ===");
    let mut buckets: BTreeMap<String, usize> = BTreeMap::new();
    for o in outcomes {
        let mut seen = std::collections::HashSet::new();
        for d in &o.diffs {
            let key = match &d.attr {
                Some(a) => format!("{:?} {} @{a}", d.kind, generalize(&d.path)),
                None => format!("{:?} {}", d.kind, generalize(&d.path)),
            };
            if seen.insert(key.clone()) {
                *buckets.entry(key).or_default() += 1;
            }
        }
    }
    let mut sorted: Vec<_> = buckets.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, n) in sorted.into_iter().take(25) {
        println!("  {n:>7}  {k}");
    }
}

/// 差分パスから位置番号を落として、同種の差分をまとめられるようにする
fn generalize(path: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in path.chars() {
        match c {
            '[' => skip = true,
            ']' => skip = false,
            _ if !skip => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_aozora_file_naming() {
        assert_eq!(text_zip_id("53194_ruby_44732.zip").as_deref(), Some("53194"));
        assert_eq!(text_zip_id("1868_ruby.zip").as_deref(), Some("1868"));
        assert_eq!(text_zip_id("54238_txt_54479.zip").as_deref(), Some("54238"));
        assert_eq!(text_zip_id("kantou_syogo.zip"), None);
        assert_eq!(text_zip_id("5.ebk"), None);

        assert_eq!(published_html_id("53194_45356.html").as_deref(), Some("53194"));
        assert_eq!(published_html_id("card5.html"), None);
        assert_eq!(published_html_id("gokuchueno_tegami_jinbutsu.html"), None);
    }

    #[test]
    fn generalize_strips_positions() {
        assert_eq!(
            generalize("html > body > div.main_text > p[12] > br[3]"),
            "html > body > div.main_text > p > br"
        );
    }
}
