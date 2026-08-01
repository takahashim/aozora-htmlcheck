//! 文書を意味のある領域に切り分ける。
//!
//! 青空文庫の公開 HTML は生成された年代によって外枠（`head` の中身、
//! 図書カードへのリンク、`div.metadata` の有無）が異なる。本文の変換品質を
//! 外枠の世代差に埋もれさせないため、領域ごとに合否を出せるようにする。

use crate::dom::{Element, NNode, find};

pub struct Region {
    pub name: &'static str,
    pub kind: RegionKind,
}

pub enum RegionKind {
    /// 文書全体
    Document,
    /// 要素名で探す
    Tag(&'static str),
    /// class で探す
    Class(&'static str),
    /// id で探す
    Id(&'static str),
}

pub const REGIONS: &[Region] = &[
    Region {
        name: "document",
        kind: RegionKind::Document,
    },
    Region {
        name: "head",
        kind: RegionKind::Tag("head"),
    },
    Region {
        name: "body",
        kind: RegionKind::Tag("body"),
    },
    Region {
        name: "main_text",
        kind: RegionKind::Class("main_text"),
    },
    Region {
        name: "metadata",
        kind: RegionKind::Class("metadata"),
    },
    Region {
        name: "bibliographical_information",
        kind: RegionKind::Class("bibliographical_information"),
    },
    Region {
        name: "after_text",
        kind: RegionKind::Class("after_text"),
    },
    Region {
        name: "notation_notes",
        kind: RegionKind::Class("notation_notes"),
    },
    Region {
        name: "card",
        kind: RegionKind::Id("card"),
    },
];

/// 領域に対応する部分木を借用で取り出す（比較に渡すだけなので複製しない）
pub fn extract<'a>(root: &'a NNode, region: &Region) -> Option<&'a NNode> {
    match region.kind {
        RegionKind::Document => Some(root),
        RegionKind::Tag(t) => find(root, &|e: &Element| e.name == t),
        RegionKind::Class(c) => find(root, &|e: &Element| e.has_class(c)),
        RegionKind::Id(i) => find(root, &|e: &Element| {
            e.attrs.get("id").map(String::as_str) == Some(i)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{NormOpts, parse_and_normalize};

    /// 名前で領域を引く。`REGIONS[3]` のような添字だと並べ替えで別の領域を
    /// 検査してしまうため。
    fn by_name(name: &str) -> &'static Region {
        REGIONS
            .iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("そんな領域はありません: {name}"))
    }

    #[test]
    fn extracts_main_text_only() {
        let tree = parse_and_normalize(
            "<html><head><title>t</title></head><body><div class=\"metadata\">m</div><div class=\"main_text\">本文</div></body></html>",
            &NormOpts::default(),
        );
        let main = extract(&tree, by_name("main_text")).expect("main_text が取れること");
        assert_eq!(
            crate::dom::snippet(main, 200),
            "<div class=\"main_text\">本文</div>"
        );
    }

    #[test]
    fn missing_region_is_none() {
        let tree = parse_and_normalize("<html><body><p>x</p></body></html>", &NormOpts::default());
        assert!(extract(&tree, by_name("main_text")).is_none());
    }
}
