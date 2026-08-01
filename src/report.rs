//! 結果を人に読める形で出す。集計・基準との突き合わせ・1 ペアの詳細表示。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::check::{Outcome, Status};
use crate::pairs::Pair;
use crate::region::REGIONS;

pub fn summarize(outcomes: &[Outcome]) {
    let total = outcomes.len();
    let mut by_status: BTreeMap<Status, usize> = BTreeMap::new();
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
    for status in Status::ALL {
        let n = by_status.get(&status).copied().unwrap_or(0);
        println!("  {:<14} {n:>7} ({:>5.2}%)", status.label(), pct(n));
    }
    let ok = outcomes.iter().filter(|o| o.status.passed()).count();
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
        let mut seen = HashSet::new();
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

/// 過去の結果と現在の結果を突き合わせる。作品 (card, work) をキーにするので
/// 公開ファイルの版が変わっても追跡できる。
#[derive(Deserialize)]
struct BaselineEntry {
    card: String,
    work: String,
    status: Status,
}

/// 悪化した作品数を返す
pub fn compare_with_baseline(path: &Path, outcomes: &[Outcome]) -> usize {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("\n基準ファイルを読めません {}: {e}", path.display());
            return 0;
        }
    };
    let mut before: BTreeMap<(String, String), Status> = BTreeMap::new();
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
    let mut seen = HashSet::new();

    for o in outcomes {
        let key = (o.card.clone(), o.work.clone());
        seen.insert(key.clone());
        match before.get(&key) {
            None => added += 1,
            Some(old) => {
                if old.passed() && !o.status.passed() {
                    regressed.push((o, *old));
                } else if !old.passed() && o.status.passed() {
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
        println!(
            "  [悪化] {} ({} → {})",
            o.zip.display(),
            status_name(*old),
            status_name(o.status)
        );
    }
    if regressed.len() > 50 {
        println!("  … 他 {} 件", regressed.len() - 50);
    }
    regressed.len()
}

/// JSON に出るのと同じ綴り（基準ファイルと突き合わせるときの表示に使う）
fn status_name(s: Status) -> &'static str {
    match s {
        Status::Exact => "exact",
        Status::Equivalent => "equivalent",
        Status::Different => "different",
        Status::Error => "error",
    }
}

/// 1 ペアの検査結果を人向けに出す
pub fn explain(pair: &Pair, outcome: &Outcome) {
    println!("参照: {}", outcome.html.display());
    println!("状態: {}", status_name(outcome.status));
    if let Some(e) = &outcome.error {
        println!("エラー: {e}");
        return;
    }
    if pair.ambiguous {
        println!("（同じ作品に複数の版があるため、版番号の近さで対応付けました）");
    }
    println!("\n領域ごとの一致:");
    for (name, r) in &outcome.regions {
        let mark = if r.equal { "一致  " } else { "不一致" };
        println!(
            "  {name:<32} {mark} ({}, 差分 {})",
            r.presence, r.diff_count
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generalize_strips_positions() {
        assert_eq!(
            generalize("html > body > div.main_text > p[12] > br[3]"),
            "html > body > div.main_text > p > br"
        );
    }

    /// 基準ファイルに書く綴りと JSON の綴りが食い違うと、突き合わせが静かに壊れる。
    #[test]
    fn status_name_matches_the_json_spelling() {
        for s in Status::ALL {
            let json = serde_json::to_string(&s).unwrap();
            assert_eq!(json, format!("\"{}\"", status_name(s)));
        }
    }
}
