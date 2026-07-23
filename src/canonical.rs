//! 公開 HTML の「生成器の世代差」だけを両側から取り除く正規化。
//!
//! 青空文庫の公開 HTML は生成時期によってテンプレートが違う（旧世代は
//! `default.css` を読み、`div.metadata` も図書カードの footer も持たない）。
//! 回帰テストではこの世代差は雑音でしかないので、参照側と生成側の
//! **両方**に同じ変換をかけて同じ形に寄せてから比較する。
//!
//! 変換は冪等で、現行テンプレどうし・旧テンプレどうしのどちらに適用しても
//! 同じ正規形に落ちる。「aozora2 に旧テンプレ出力モードを足す」のとは違い、
//! 変換器そのものは触らないし、規格非適合なマークアップを出す必要もない。
//!
//! ここで吸収する差は [`MASKED`] に列挙してある。ここに載っていない差は
//! すべて差分として報告される。

use crate::dom::{Element, NNode};

/// この正規化によって検出できなくなる差の一覧（README とテストのための記録）
pub const MASKED: &[&str] = &[
    "jQuery の script タグの有無",
    "meta[name=DC.Title] の有無",
    "div.metadata でくくるかどうか",
    "div#contents の有無",
    "div#card（図書カードへのリンク）の有無",
    "スタイルシート名が default.css か aozora.css か",
    "Dublin Core のスキーマ宣言が rel=DC.Schema か rel=Schema.DC か",
    "圏点・傍点を <strong class=\"SESAME_DOT\"> と書くか <em class=\"sesame_dot\"> と書くか",
    "外字 img の非標準 gaiji 属性の有無",
];

/// 世代差を取り除いた正規形にする
pub fn canonicalize(root: &mut NNode) {
    canonicalize_head(root);
    canonicalize_body(root);
    canonicalize_content(root);
}

/// head の世代差:
/// 旧世代は default.css を読み、jQuery を読まず、スキーマ宣言が `rel="DC.Schema"`、
/// `meta[name=DC.Title]` を持たない。
fn canonicalize_head(root: &mut NNode) {
    let Some(head) = find_mut(root, &|e| e.name == "head") else {
        return;
    };
    head.children.retain(|c| {
        let NNode::Element(e) = c else { return true };
        let is_jquery =
            e.name == "script" && e.attrs.get("src").is_some_and(|s| s.contains("jquery"));
        let is_dc_title =
            e.name == "meta" && e.attrs.get("name").map(String::as_str) == Some("DC.Title");
        !is_jquery && !is_dc_title
    });
    for c in head.children.iter_mut() {
        let NNode::Element(e) = c else { continue };
        if e.name != "link" {
            continue;
        }
        if let Some(href) = e.attrs.get_mut("href") {
            *href = href.replace("default.css", "aozora.css");
        }
        if e.attrs.get("rel").map(String::as_str) == Some("DC.Schema") {
            e.attrs.insert("rel".into(), "Schema.DC".into());
        }
    }
}

/// body の世代差:
/// 旧世代は見出しを body 直下に置き、区切りの `<br>` を `div.main_text` の
/// 先頭に置く。現行は見出しと `<br>` を `div.metadata` でくくる。
/// どちらも「見出しは body 直下、`<br>` は main_text の先頭」に寄せる。
/// `div#contents` と `div#card` は旧世代に存在しないので落とす。
fn canonicalize_body(root: &mut NNode) {
    let Some(body) = find_mut(root, &|e| e.name == "body") else {
        return;
    };

    let mut headings: Vec<NNode> = Vec::new();
    let mut separators: Vec<NNode> = Vec::new();
    let mut metadata_at: Option<usize> = None;

    for (i, c) in body.children.iter().enumerate() {
        if let NNode::Element(e) = c
            && e.has_class("metadata")
        {
            metadata_at = Some(i);
            for child in &e.children {
                match child {
                    NNode::Element(ce) if ce.name == "br" => separators.push(child.clone()),
                    _ => headings.push(child.clone()),
                }
            }
            break;
        }
    }
    if let Some(i) = metadata_at {
        body.children.splice(i..=i, headings);
    }

    body.children.retain(|c| {
        let NNode::Element(e) = c else { return true };
        let id = e.attrs.get("id").map(String::as_str);
        id != Some("contents") && id != Some("card")
    });

    if !separators.is_empty()
        && let Some(main) = find_in_children(&mut body.children, &|e| e.has_class("main_text"))
    {
        main.children.splice(0..0, separators);
    }
}

/// 本文マークアップの世代差:
/// 旧世代は圏点・傍点を `<strong class="SESAME_DOT">` のように大文字クラス＋
/// `strong` で書き、外字 `<img>` に非標準の `gaiji` 属性を付ける。
/// 現行の `<em class="sesame_dot">` ／ 属性なしに寄せる。
fn canonicalize_content(node: &mut NNode) {
    let NNode::Element(e) = node else { return };

    if e.name == "img" {
        e.attrs.remove("gaiji");
    }
    if e.name == "strong"
        && let Some(class) = e.attrs.get("class")
        && is_legacy_style_class(class)
    {
        let lowered = class.to_ascii_lowercase();
        e.name = "em".into();
        e.attrs.insert("class".into(), lowered);
    }

    for c in e.children.iter_mut() {
        canonicalize_content(c);
    }
}

/// 旧世代の圏点・傍点クラス名（`SESAME_DOT` `WHITE_CIRCLE` など、英大文字と `_` だけ）
fn is_legacy_style_class(class: &str) -> bool {
    !class.is_empty()
        && class
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
        && class.chars().any(|c| c.is_ascii_uppercase())
}

fn find_mut<'a>(node: &'a mut NNode, pred: &dyn Fn(&Element) -> bool) -> Option<&'a mut Element> {
    let NNode::Element(e) = node else { return None };
    if e.name != "#document" && pred(e) {
        return Some(e);
    }
    find_in_children(&mut e.children, pred)
}

fn find_in_children<'a>(
    children: &'a mut [NNode],
    pred: &dyn Fn(&Element) -> bool,
) -> Option<&'a mut Element> {
    for c in children.iter_mut() {
        if let Some(found) = find_mut(c, pred) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{NormOpts, parse_and_normalize, snippet};

    const CURRENT: &str = r#"<html><head>
        <link rel="stylesheet" type="text/css" href="../../aozora.css" />
        <title>T</title>
        <script type="text/javascript" src="../../jquery-1.4.2.min.js"></script>
        <link rel="Schema.DC" href="http://purl.org/dc/elements/1.1/" />
        <meta name="DC.Title" content="題" />
        <meta name="DC.Creator" content="著" /></head>
        <body><div class="metadata"><h1 class="title">題</h1><h2 class="author">著</h2><br /><br /></div>
        <div id="contents" style="display:none"></div><div class="main_text"><br />
        <em class="sesame_dot">傍点</em><img src="g.png" alt="※(x)" class="gaiji" /></div>
        <div id="card"><hr /><a href="JavaScript:goLibCard();">●図書カード</a></div></body></html>"#;

    const OLD: &str = r#"<html><head>
        <link rel="stylesheet" type="text/css" href="../../default.css" />
        <title>T</title>
        <link rel="DC.Schema" href="http://purl.org/dc/elements/1.1/" />
        <meta name="DC.Creator" content="著" /></head>
        <body><h1 class="title">題</h1><h2 class="author">著</h2>
        <div class="main_text"><br /><br /><br />
        <strong class="SESAME_DOT">傍点</strong><img gaiji="gaiji" src="g.png" alt="※(x)" class="gaiji" /></div>
        </body></html>"#;

    fn canon(html: &str) -> NNode {
        let mut t = parse_and_normalize(html, &NormOpts::default());
        canonicalize(&mut t);
        t
    }

    #[test]
    fn both_generations_reach_the_same_canonical_form() {
        assert_eq!(
            canon(CURRENT),
            canon(OLD),
            "実際: {}",
            snippet(&canon(OLD), 2000)
        );
    }

    #[test]
    fn canonicalization_is_idempotent() {
        let once = canon(CURRENT);
        let mut twice = once.clone();
        canonicalize(&mut twice);
        assert_eq!(once, twice);
    }

    #[test]
    fn real_differences_still_survive() {
        // 本文が違えば当然差が残る
        assert_ne!(canon(OLD), canon(&OLD.replace("傍点", "傍點")));
        // 圏点の種類の取り違えは吸収されない
        assert_ne!(
            canon(r#"<em class="sesame_dot">x</em>"#),
            canon(r#"<em class="white_circle">x</em>"#)
        );
        // 想定外のスタイルシート名は吸収されない
        assert_ne!(
            canon(r#"<link rel="stylesheet" href="../../aozora.css" />"#),
            canon(r#"<link rel="stylesheet" href="../../other.css" />"#)
        );
        // br の数の違いは吸収されない
        assert_ne!(
            canon(r#"<div class="main_text"><br />a</div>"#),
            canon(r#"<div class="main_text">a</div>"#)
        );
    }

    #[test]
    fn legacy_style_class_detection_is_narrow() {
        assert!(is_legacy_style_class("SESAME_DOT"));
        assert!(is_legacy_style_class("WHITE_CIRCLE"));
        assert!(!is_legacy_style_class("sesame_dot"));
        assert!(!is_legacy_style_class("Sesame_Dot"));
        assert!(!is_legacy_style_class(""));
    }
}
