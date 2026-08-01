//! aozora2 の HTML 変換結果を、青空文庫が公開している HTML と構造比較する。
//!
//! バイト一致ではなく、HTML Living Standard のパースアルゴリズム（html5ever）で
//! 両方を DOM に落とし、CSS の空白処理・属性順序の非依存性といった
//! 「規格上の等価性」を織り込んだうえで木を突き合わせる。
//!
//! 層の分け方:
//!
//! - [`pairs`] … 書庫の命名規約と (ZIP, HTML) の対応付け
//! - [`dom`] … パースと正規化    [`canonical`] … 公開 HTML の世代差の吸収
//! - [`diff`] … 木の比較         [`region`] … 領域の切り出し
//! - [`check`] … 1 ペアの検査    [`report`] … 集計と人向け出力
//!
//! このファイルは引数の解釈と手順だけを持つ。

mod canonical;
mod check;
mod diff;
mod dom;
mod pairs;
mod region;
mod report;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use clap::Parser;
use rayon::prelude::*;

use check::{CheckOpts, Outcome};
use dom::NormOpts;
use pairs::Pair;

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
    /// 世代差を潰した木を比べるので、この指定があるとバイト一致（exact）は出ない。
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
    let opts = CheckOpts {
        norm: &norm,
        canonical: args.canonical,
        oracle_dir: args.oracle_dir.as_deref(),
    };

    if args.list_pairs {
        for p in Pair::collect(&args.cards) {
            println!("{} {} {}", p.zip.display(), p.card, p.work);
        }
        return;
    }

    if let Some(zip) = &args.explain {
        let pair = Pair::for_zip(zip).expect("青空文庫の命名規約に合う ZIP と対の HTML が要ります");
        let outcome = check::check(&pair, &opts);
        report::explain(&pair, &outcome);
        return;
    }

    let pairs = select_pairs(&args);
    announce(&args, pairs.len());
    let outcomes = check_all(&pairs, &opts);
    write_results(&args.out, &outcomes);
    if let Some(path) = &args.baseline_out {
        write_baseline(path, &outcomes);
    }
    report::summarize(&outcomes);
    eprintln!("\n詳細: {}", args.out.display());

    if let Some(baseline) = &args.baseline
        && report::compare_with_baseline(baseline, &outcomes) > 0
    {
        std::process::exit(1);
    }
}

/// 検査するペアを選ぶ（絞り込みだけで、読み書きはしない）
fn select_pairs(args: &Args) -> Vec<Pair> {
    let mut pairs = Pair::collect(&args.cards);
    if let Some(f) = &args.filter {
        pairs.retain(|p| p.zip.to_string_lossy().contains(f.as_str()));
    }
    if args.limit > 0 {
        pairs.truncate(args.limit);
    }
    pairs
}

/// これから何をするかを先に伝える（正規化で見えなくなる差があるなら明示する）
fn announce(args: &Args, count: usize) {
    eprintln!("{count} 件のペアを比較します");
    if args.canonical {
        eprintln!("世代差を正規化して比較します。次の差は検出されません:");
        for m in canonical::MASKED {
            eprintln!("  - {m}");
        }
    }
}

fn check_all(pairs: &[Pair], opts: &CheckOpts) -> Vec<Outcome> {
    pairs.par_iter().map(|p| check::check(p, opts)).collect()
}

fn write_results(path: &Path, outcomes: &[Outcome]) {
    let mut f = fs::File::create(path).expect("failed to create the output file");
    for o in outcomes {
        writeln!(f, "{}", serde_json::to_string(o).unwrap()).unwrap();
    }
}

/// 回帰テストの基準（作品と合否だけ）
fn write_baseline(path: &Path, outcomes: &[Outcome]) {
    let mut f = fs::File::create(path).expect("failed to create the baseline file");
    for o in outcomes {
        writeln!(
            f,
            "{}",
            serde_json::json!({"card": o.card, "work": o.work, "status": o.status})
        )
        .unwrap();
    }
    eprintln!("基準: {}", path.display());
}
