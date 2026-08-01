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
            let Some(cands) = Candidates::scan(&dir.join("files")) else {
                continue;
            };
            for id in cands.ids() {
                // 全件列挙では最新（版番号が最大）の ZIP を採る。
                if let Some(zip) = cands.newest_zip(id)
                    && let Some(pair) = cands.pair_for(id, zip)
                {
                    pairs.push(pair);
                }
            }
        }
        pairs
    }

    /// ZIP のパスから対を作る（`--explain` 用）。**渡された ZIP をそのまま使う**ので、
    /// 同じ作品に新しい版があっても指定どおりに比較できる。
    pub fn for_zip(zip: &Path) -> Option<Pair> {
        let name = zip.file_name()?.to_string_lossy().to_string();
        let id = text_zip_id(&name)?;
        Candidates::scan(zip.parent()?)?.pair_for(&id, &name)
    }
}

/// 作品 ID => そのファイル名の一覧
type ById = BTreeMap<String, Vec<String>>;

/// `files` ディレクトリ 1 つぶんの候補。**対応付けの規則はここだけが持つ**
/// （全件列挙と `--explain` が同じ規則を通る）。
struct Candidates {
    card: String,
    files: PathBuf,
    zips: ById,
    htmls: ById,
}

impl Candidates {
    /// ディレクトリを 1 度だけ走査して、作品 ID ごとに ZIP と HTML を集める。
    fn scan(files: &Path) -> Option<Candidates> {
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
        Some(Candidates {
            // files ディレクトリの親が図書カード番号。
            card: files
                .parent()
                .and_then(|d| d.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            files: files.to_path_buf(),
            zips,
            htmls,
        })
    }

    fn ids(&self) -> impl Iterator<Item = &String> {
        self.zips.keys()
    }

    /// その作品でいちばん新しい ZIP
    fn newest_zip(&self, id: &str) -> Option<&String> {
        self.zips.get(id)?.iter().max_by_key(|n| revision(n))
    }

    /// 指定の ZIP に対応する HTML を選んで [`Pair`] にする。
    ///
    /// **ZIP と HTML は同時に生成されるので版番号が隣接する**。これが対応付けの
    /// 唯一の手掛かり。候補が複数あれば推定したことを `ambiguous` に残す。
    fn pair_for(&self, id: &str, zip: &str) -> Option<Pair> {
        let htmls = self.htmls.get(id)?;
        let zrev = revision(zip);
        let html = htmls
            .iter()
            .min_by_key(|n| (revision(n) as i64 - zrev as i64).unsigned_abs())?;
        Some(Pair {
            card: self.card.clone(),
            work: id.to_string(),
            zip: self.files.join(zip),
            html: self.files.join(html),
            ambiguous: self.zips.get(id).is_some_and(|z| z.len() > 1) || htmls.len() > 1,
        })
    }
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

    fn candidates(zips: &[&str], htmls: &[&str]) -> Candidates {
        let group = |names: &[&str]| {
            let mut m = ById::new();
            for n in names {
                m.entry("902".to_string())
                    .or_default()
                    .push((*n).to_string());
            }
            m
        };
        Candidates {
            card: "000001".into(),
            files: PathBuf::from("/x"),
            zips: group(zips),
            htmls: group(htmls),
        }
    }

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
    /// 同じ規則を通ることを、この 1 つのテストで縛る。
    #[test]
    fn pairs_the_html_whose_revision_is_nearest() {
        let c = candidates(
            &["902_ruby_70096.zip"],
            &["902_10000.html", "902_70100.html", "902_50000.html"],
        );
        let p = c
            .pair_for("902", "902_ruby_70096.zip")
            .expect("対を作れること");
        assert_eq!(p.html, Path::new("/x/902_70100.html"));
        assert!(p.ambiguous, "HTML が複数あるので推定したと記録する");
    }

    #[test]
    fn a_single_candidate_on_each_side_is_not_ambiguous() {
        let c = candidates(&["902_ruby_1.zip"], &["902_1.html"]);
        assert!(!c.pair_for("902", "902_ruby_1.zip").unwrap().ambiguous);
    }

    #[test]
    fn several_zip_versions_also_count_as_ambiguous() {
        let c = candidates(&["902_ruby_1.zip", "902_ruby_2.zip"], &["902_1.html"]);
        assert!(c.pair_for("902", "902_ruby_2.zip").unwrap().ambiguous);
    }

    /// 全件列挙は最新の ZIP を採る（--explain は渡されたものを使うので採り直さない）
    #[test]
    fn collect_uses_the_newest_zip() {
        let c = candidates(&["902_ruby_1.zip", "902_ruby_70096.zip"], &["902_1.html"]);
        assert_eq!(c.newest_zip("902").unwrap(), "902_ruby_70096.zip");
    }
}
