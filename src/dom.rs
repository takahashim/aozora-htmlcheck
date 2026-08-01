//! HTML Living Standard に従ったパース結果を、構造比較用に正規化した木に変換する。
//!
//! パースそのものは html5ever（WHATWG HTML パースアルゴリズムの実装）に任せる。
//! これにより省略可能な終了タグ・暗黙の `tbody`・文字参照・属性の書式ゆれなどは
//! パーサ側で仕様どおりに解決され、比較対象は「同じ DOM になるか」に絞られる。

use std::collections::BTreeMap;

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// 正規化済みノード
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NNode {
    Element(Element),
    Text(String),
}

/// 正規化済み要素
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// 要素名。HTML 名前空間以外は `svg:rect` のように接頭辞を付ける
    pub name: String,
    /// 属性（順序は仕様上無意味なので名前でソートして保持）
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<NNode>,
}

impl Element {
    pub fn class_list(&self) -> Vec<&str> {
        self.attrs
            .get("class")
            .map(|c| c.split_ascii_whitespace().collect())
            .unwrap_or_default()
    }

    pub fn has_class(&self, name: &str) -> bool {
        self.class_list().contains(&name)
    }

    /// 差分表示用の短い識別子（`div.main_text`, `a#goAZLibCard` など）
    pub fn selector(&self) -> String {
        let mut s = self.name.clone();
        if let Some(id) = self.attrs.get("id") {
            s.push('#');
            s.push_str(id);
        }
        for c in self.class_list() {
            s.push('.');
            s.push_str(c);
        }
        s
    }
}

/// 正規化オプション
#[derive(Debug, Clone)]
pub struct NormOpts {
    /// CSS `white-space: normal` 相当の空白畳み込みを行う
    pub collapse_whitespace: bool,
    /// 行ボックス境界（ブロック要素の端・`<br>`）に隣接する空白を除去する
    pub trim_at_boundaries: bool,
    /// `class` 属性をトークン集合として扱う（順序・重複を無視）
    pub class_as_set: bool,
    /// `style` 属性を宣言リストとして正規化する
    pub normalize_style: bool,
    /// `<script>` / `<style>` の中身を無視する
    pub ignore_script_content: bool,
}

impl Default for NormOpts {
    fn default() -> Self {
        Self {
            collapse_whitespace: true,
            trim_at_boundaries: true,
            class_as_set: true,
            normalize_style: true,
            ignore_script_content: false,
        }
    }
}

impl NormOpts {
    /// 空白の扱いを仕様の字面どおりにする（畳み込みも境界除去もしない）
    pub fn strict() -> Self {
        Self {
            collapse_whitespace: false,
            trim_at_boundaries: false,
            ..Self::default()
        }
    }
}

/// 文書をパースして正規化木を返す
#[cfg(test)]
pub fn parse_and_normalize(html: &str, opts: &NormOpts) -> NNode {
    parse_document_tree(html, opts).0
}

/// 正規化木と、あわせて DOCTYPE を返す。
/// DOCTYPE は木からは落とすが、quirks モードの有無を左右する規格上有意な情報なので
/// 別途取り出して比較できるようにする。
pub fn parse_document_tree(html: &str, opts: &NormOpts) -> (NNode, Option<String>) {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let doctype = dom.document.children.borrow().iter().find_map(|c| {
        if let NodeData::Doctype {
            name,
            public_id,
            system_id,
        } = &c.data
        {
            Some(format!("{name}|{public_id}|{system_id}"))
        } else {
            None
        }
    });
    let mut root = convert(&dom.document, opts).unwrap_or(NNode::Element(Element {
        name: "#document".into(),
        attrs: BTreeMap::new(),
        children: vec![],
    }));
    if opts.collapse_whitespace {
        collapse(&mut root);
    }
    if opts.trim_at_boundaries {
        trim_boundaries(&mut root);
    }
    drop_empty_text(&mut root);
    (root, doctype)
}

/// rcdom の Handle を正規化ノードに変換する。
/// コメント・DOCTYPE・処理命令は構造比較の対象外なので落とす。
fn convert(handle: &Handle, opts: &NormOpts) -> Option<NNode> {
    match &handle.data {
        NodeData::Document => Some(NNode::Element(Element {
            name: "#document".into(),
            attrs: BTreeMap::new(),
            children: convert_children(handle, opts),
        })),
        NodeData::Text { contents } => Some(NNode::Text(contents.borrow().to_string())),
        NodeData::Element { name, attrs, .. } => {
            let mut tag = name.local.to_string();
            let ns = name.ns.to_string();
            if !ns.is_empty() && ns != "http://www.w3.org/1999/xhtml" {
                let prefix = match ns.as_str() {
                    "http://www.w3.org/2000/svg" => "svg",
                    "http://www.w3.org/1998/Math/MathML" => "math",
                    _ => "ns",
                };
                tag = format!("{prefix}:{tag}");
            }

            let mut map = BTreeMap::new();
            for attr in attrs.borrow().iter() {
                let key = attr.name.local.to_string();
                let mut value = attr.value.to_string();
                if key == "class" && opts.class_as_set {
                    let mut toks: Vec<&str> = value.split_ascii_whitespace().collect();
                    toks.sort_unstable();
                    toks.dedup();
                    value = toks.join(" ");
                } else if key == "style" && opts.normalize_style {
                    value = normalize_style(&value);
                }
                map.insert(key, value);
            }

            let children =
                if opts.ignore_script_content && matches!(tag.as_str(), "script" | "style") {
                    vec![]
                } else {
                    convert_children(handle, opts)
                };

            Some(NNode::Element(Element {
                name: tag,
                attrs: map,
                children,
            }))
        }
        // コメント・DOCTYPE・処理命令はレンダリング結果に影響しないため無視する
        NodeData::Comment { .. }
        | NodeData::Doctype { .. }
        | NodeData::ProcessingInstruction { .. } => None,
    }
}

fn convert_children(handle: &Handle, opts: &NormOpts) -> Vec<NNode> {
    handle
        .children
        .borrow()
        .iter()
        .filter_map(|c| convert(c, opts))
        .collect()
}

/// `style` 属性を宣言単位に分解し、順序とスペースのゆれを吸収する
fn normalize_style(value: &str) -> String {
    let mut decls: Vec<String> = value
        .split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| match d.split_once(':') {
            Some((p, v)) => format!(
                "{}:{}",
                p.trim().to_ascii_lowercase(),
                v.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
            ),
            None => d.to_string(),
        })
        .collect();
    decls.sort();
    decls.join(";")
}

/// HTML 標準でブロックボックスを生成する（＝行ボックスの境界になる）要素
fn is_boundary_element(name: &str) -> bool {
    matches!(
        name,
        "#document"
            | "html"
            | "head"
            | "body"
            | "title"
            | "meta"
            | "link"
            | "script"
            | "style"
            | "div"
            | "p"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "li"
            | "dl"
            | "dt"
            | "dd"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "caption"
            | "blockquote"
            | "figure"
            | "figcaption"
            | "hr"
            | "pre"
            | "address"
            | "header"
            | "footer"
            | "main"
            | "section"
            | "article"
            | "nav"
            | "aside"
            | "form"
            | "fieldset"
            | "legend"
            // 強制改行も行ボックスを切る
            | "br"
    )
}

/// `white-space` が `pre` 系（空白を保存する）要素
fn preserves_whitespace(name: &str) -> bool {
    matches!(name, "pre" | "textarea")
}

/// CSS `white-space: normal` の空白畳み込み。
/// ASCII 空白の連続を 1 個の U+0020 にする。全角空白 (U+3000) は
/// HTML の空白文字ではないので畳み込まない。
fn collapse(node: &mut NNode) {
    match node {
        NNode::Text(s) => {
            if s.chars()
                .any(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c'))
            {
                let mut out = String::with_capacity(s.len());
                let mut in_ws = false;
                for c in s.chars() {
                    if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                        if !in_ws {
                            out.push(' ');
                            in_ws = true;
                        }
                    } else {
                        out.push(c);
                        in_ws = false;
                    }
                }
                *s = out;
            }
        }
        NNode::Element(e) => {
            if preserves_whitespace(&e.name) {
                return;
            }
            for c in e.children.iter_mut() {
                collapse(c);
            }
        }
    }
}

/// 空白の削り取りは「木の形」ではなく「行ボックスの並び」の問題なので、木をたどり
/// ながらではなく**平らな列**にしてから処理する。前後のテキストを同時に触る必要が
/// あり、木の再帰では借用が重なって書けないため。
enum Slot<'a> {
    Text(&'a mut String),
    Boundary,
}

/// 行ボックスの境界に接した空白を落とす（CSS の空白処理相当）。
/// `A<br />` と `A\n<br />` のような、レンダリング上等価な差を吸収する。
fn trim_boundaries(root: &mut NNode) {
    let mut slots: Vec<Slot> = Vec::new();
    collect_slots(root, &mut slots);

    let mut at_boundary = true;
    let mut last_text: Option<usize> = None;
    for i in 0..slots.len() {
        match &slots[i] {
            Slot::Boundary => {
                if let Some(j) = last_text
                    && let Slot::Text(s) = &mut slots[j]
                    && s.ends_with(' ')
                {
                    s.pop();
                }
                at_boundary = true;
                last_text = None;
            }
            Slot::Text(_) => {
                let non_empty = {
                    let Slot::Text(s) = &mut slots[i] else {
                        unreachable!()
                    };
                    if at_boundary && s.starts_with(' ') {
                        s.remove(0);
                    }
                    !s.is_empty()
                };
                if non_empty {
                    at_boundary = false;
                    last_text = Some(i);
                }
            }
        }
    }
    if let Some(j) = last_text
        && let Slot::Text(s) = &mut slots[j]
        && s.ends_with(' ')
    {
        s.pop();
    }
}

fn collect_slots<'a>(node: &'a mut NNode, out: &mut Vec<Slot<'a>>) {
    match node {
        NNode::Text(s) => out.push(Slot::Text(s)),
        NNode::Element(e) => {
            if preserves_whitespace(&e.name) {
                out.push(Slot::Boundary);
                return;
            }
            let boundary = is_boundary_element(&e.name);
            if boundary {
                out.push(Slot::Boundary);
            }
            for c in e.children.iter_mut() {
                collect_slots(c, out);
            }
            if boundary {
                out.push(Slot::Boundary);
            }
        }
    }
}

fn drop_empty_text(node: &mut NNode) {
    if let NNode::Element(e) = node {
        e.children
            .retain(|c| !matches!(c, NNode::Text(s) if s.is_empty()));
        for c in e.children.iter_mut() {
            drop_empty_text(c);
        }
    }
}

/// 木の中から最初に条件を満たす要素を深さ優先で探し、その**ノード**を借用で返す。
/// 部分木を複製せずに比較へ渡せるようにするため、`&Element` ではなく `&NNode`。
pub fn find<'a>(node: &'a NNode, pred: &dyn Fn(&Element) -> bool) -> Option<&'a NNode> {
    if let NNode::Element(e) = node {
        if e.name != "#document" && pred(e) {
            return Some(node);
        }
        for c in &e.children {
            if let Some(found) = find(c, pred) {
                return Some(found);
            }
        }
    }
    None
}

/// 要素をおおまかな HTML 文字列に戻す（差分表示用の抜粋）
pub fn snippet(node: &NNode, max: usize) -> String {
    let mut s = String::new();
    write_snippet(node, &mut s, max);
    if s.chars().count() > max {
        s = s.chars().take(max).collect::<String>() + "…";
    }
    s
}

fn write_snippet(node: &NNode, out: &mut String, max: usize) {
    if out.chars().count() > max {
        return;
    }
    match node {
        NNode::Text(t) => out.push_str(t),
        NNode::Element(e) => {
            out.push('<');
            out.push_str(&e.name);
            for (k, v) in &e.attrs {
                out.push_str(&format!(" {k}=\"{v}\""));
            }
            if e.children.is_empty() {
                out.push_str(" />");
                return;
            }
            out.push('>');
            for c in &e.children {
                write_snippet(c, out, max);
            }
            out.push_str(&format!("</{}>", e.name));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(html: &str) -> NNode {
        parse_and_normalize(html, &NormOpts::default())
    }

    #[test]
    fn optional_end_tags_are_resolved_by_the_parser() {
        assert_eq!(norm("<p>a<p>b"), norm("<p>a</p><p>b</p>"));
    }

    #[test]
    fn character_references_and_raw_characters_are_equivalent() {
        assert_eq!(norm("<p>&#x91CE;&amp;</p>"), norm("<p>野&#38;</p>"));
    }

    #[test]
    fn attribute_order_and_quoting_are_insignificant() {
        assert_eq!(
            norm("<img src=a.png class='x y' alt=\"z\">"),
            norm("<img alt=z class=\"y x\" src='a.png' />")
        );
    }

    #[test]
    fn whitespace_around_line_boundaries_is_collapsed() {
        assert_eq!(
            norm("<div>底本\n<br />次</div>"),
            norm("<div>底本<br />次</div>")
        );
    }

    #[test]
    fn ideographic_space_is_significant() {
        assert_ne!(norm("<p>あ\u{3000}い</p>"), norm("<p>あい</p>"));
    }

    #[test]
    fn extra_break_element_is_a_real_difference() {
        assert_ne!(norm("<div><br />a</div>"), norm("<div>a</div>"));
    }

    #[test]
    fn style_declaration_order_is_insignificant() {
        assert_eq!(
            norm("<div style='display:none; margin:0'></div>"),
            norm("<div style='margin: 0;display : none'></div>")
        );
    }

    #[test]
    fn implied_tbody_is_inserted_by_the_parser() {
        assert_eq!(
            norm("<table><tr><td>a</td></tr></table>"),
            norm("<table><tbody><tr><td>a</td></tr></tbody></table>")
        );
    }
}
