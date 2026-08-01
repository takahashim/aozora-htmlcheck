//! 青空文庫の書庫から (テキスト ZIP, 公開 HTML) の対を作る。
//!
//! 命名規約は `<作品ID>_(ruby|txt|etc)[_<版>].zip` と `<作品ID>_<版>.html`。
//! 同じ作品に複数の版が置かれていることがあるので、対応付けの規則をここ 1 箇所に
//! 置く（全件列挙と `--explain` の両方が同じ規則を使う）。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Pair {
    pub card: String,
    pub work: String,
    pub zip: PathBuf,
    pub html: PathBuf,
    /// 同じ作品に複数の版があり、対応付けを版番号の近さで推定した
    pub ambiguous: bool,
}

impl Pair {
    /// `cards/*/files/` を走査して全ペアを作る。
    pub fn collect(cards: &Path) -> Vec<Pair> {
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
            let Some((zips, htmls)) = list_by_id(&files) else {
                continue;
            };
            let card = dir.file_name().unwrap().to_string_lossy().to_string();
            for (id, zs) in &zips {
                let Some(hs) = htmls.get(id) else { continue };
                // 最新（版番号が最大）の ZIP を選ぶ。
                let zip = zs
                    .iter()
                    .max_by_key(|n| revision(n))
                    .expect("候補は空でない");
                if let Some(pair) = build(&card, id, &files, zip, zs.len(), hs) {
                    pairs.push(pair);
                }
            }
        }
        pairs
    }

    /// ZIP のパスから対を作る（`--explain` 用）。**渡された ZIP をそのまま使う**ので、
    /// 同じ作品に新しい版があっても指定どおりに比較できる。
    pub fn for_zip(zip: &Path) -> Option<Pair> {
        let files = zip.parent()?;
        let name = zip.file_name()?.to_string_lossy().to_string();
        let id = text_zip_id(&name)?;
        let card = files
            .parent()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let (zips, htmls) = list_by_id(files)?;
        let zip_count = zips.get(&id).map_or(1, Vec::len);
        build(&card, &id, files, &name, zip_count, htmls.get(&id)?)
    }
}

/// 作品 ID => そのファイル名の一覧
type ById = BTreeMap<String, Vec<String>>;

/// ディレクトリを 1 度だけ走査し、作品 ID ごとの ZIP / HTML を集める。
fn list_by_id(files: &Path) -> Option<(ById, ById)> {
    let rd = fs::read_dir(files).ok()?;
    let mut zips = ById::new();
    let mut htmls = ById::new();
    for entry in rd.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(id) = text_zip_id(&name) {
            zips.entry(id).or_default().push(name);
        } else if let Some(id) = published_html_id(&name) {
            htmls.entry(id).or_default().push(name);
        }
    }
    Some((zips, htmls))
}

/// ZIP を決めたあと、対にする HTML を選んで [`Pair`] にする。
///
/// **ZIP と HTML は同時に生成されるので版番号が隣接する**。これが対応付けの唯一の
/// 手掛かりなので、規則をここだけに置く。
fn build(
    card: &str,
    id: &str,
    files: &Path,
    zip: &str,
    zip_count: usize,
    htmls: &[String],
) -> Option<Pair> {
    let zrev = revision(zip);
    let html = htmls
        .iter()
        .min_by_key(|n| (revision(n) as i64 - zrev as i64).unsigned_abs())?;
    Some(Pair {
        card: card.to_string(),
        work: id.to_string(),
        zip: files.join(zip),
        html: files.join(html),
        ambiguous: zip_count > 1 || htmls.len() > 1,
    })
}

pub fn text_zip_id(name: &str) -> Option<String> {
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

pub fn published_html_id(name: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_aozora_file_naming() {
        assert_eq!(
            text_zip_id("53194_ruby_44732.zip").as_deref(),
            Some("53194")
        );
        assert_eq!(text_zip_id("1868_ruby.zip").as_deref(), Some("1868"));
        assert_eq!(text_zip_id("54238_txt_54479.zip").as_deref(), Some("54238"));
        assert_eq!(text_zip_id("kantou_syogo.zip"), None);
        assert_eq!(text_zip_id("5.ebk"), None);

        assert_eq!(
            published_html_id("53194_45356.html").as_deref(),
            Some("53194")
        );
        assert_eq!(published_html_id("card5.html"), None);
        assert_eq!(published_html_id("gokuchueno_tegami_jinbutsu.html"), None);
    }

    /// 対応付けは「ZIP の版番号にいちばん近い HTML」。全件列挙と --explain が
    /// 同じ規則を使うことを、この 1 つのテストで縛る。
    #[test]
    fn pairs_the_html_whose_revision_is_nearest() {
        let htmls = vec![
            "902_10000.html".to_string(),
            "902_70100.html".to_string(),
            "902_50000.html".to_string(),
        ];
        let p = build(
            "000001",
            "902",
            Path::new("/x"),
            "902_ruby_70096.zip",
            1,
            &htmls,
        )
        .expect("対を作れること");
        assert_eq!(p.html, Path::new("/x/902_70100.html"));
        assert!(p.ambiguous, "HTML が複数あるので推定したと記録する");

        // 候補が 1 つずつなら推定ではない。
        let one = build(
            "000001",
            "902",
            Path::new("/x"),
            "902_ruby_1.zip",
            1,
            &["902_1.html".to_string()],
        )
        .unwrap();
        assert!(!one.ambiguous);
    }

    #[test]
    fn marks_ambiguous_when_several_versions_exist() {
        let htmls = vec!["902_1.html".to_string(), "902_2.html".to_string()];
        let p = build(
            "000001",
            "902",
            Path::new("/x"),
            "902_ruby_2.zip",
            2,
            &htmls,
        )
        .unwrap();
        assert!(p.ambiguous);
    }
}
