//! 正規化木どうしの構造比較。
//!
//! 子ノード列は LCS で対応付けてから再帰するので、1 ノードのずれが
//! 以降すべてを不一致にしてしまうことがない。

use serde::Serialize;

use crate::dom::{Element, NNode, snippet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// 参照側にしか存在しないノード
    Missing,
    /// 生成側にしか存在しないノード
    Extra,
    /// 同じ位置だが要素名が違う
    ElementName,
    /// テキスト内容が違う
    Text,
    /// 参照側にしかない属性
    AttrMissing,
    /// 生成側にしかない属性
    AttrExtra,
    /// 属性値が違う
    AttrValue,
    /// 片方がテキストで片方が要素
    NodeType,
}

#[derive(Debug, Clone, Serialize)]
pub struct Diff {
    /// 差分位置（`html > body > div.main_text > p[3]` 形式）
    pub path: String,
    pub kind: DiffKind,
    /// 属性差分のときの属性名
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated: Option<String>,
}

/// 比較を打ち切るまでに集める差分の数
const MAX_DIFFS: usize = 200;
/// LCS を諦めて位置比較に切り替える子ノード数
const LCS_LIMIT: usize = 1500;
const SNIPPET: usize = 120;

pub fn compare(reference: &NNode, generated: &NNode) -> Vec<Diff> {
    let mut diffs = Vec::new();
    compare_node(reference, generated, "", &mut diffs);
    diffs
}

fn compare_node(r: &NNode, g: &NNode, path: &str, out: &mut Vec<Diff>) {
    if out.len() >= MAX_DIFFS {
        return;
    }
    match (r, g) {
        (NNode::Text(a), NNode::Text(b)) => {
            if a != b {
                out.push(Diff {
                    path: path.to_string(),
                    kind: DiffKind::Text,
                    attr: None,
                    reference: Some(truncate(a)),
                    generated: Some(truncate(b)),
                });
            }
        }
        (NNode::Element(a), NNode::Element(b)) => {
            if a.name != b.name {
                out.push(Diff {
                    path: path.to_string(),
                    kind: DiffKind::ElementName,
                    attr: None,
                    reference: Some(a.name.clone()),
                    generated: Some(b.name.clone()),
                });
                return;
            }
            compare_attrs(a, b, path, out);
            compare_children(&a.children, &b.children, path, out);
        }
        _ => out.push(Diff {
            path: path.to_string(),
            kind: DiffKind::NodeType,
            attr: None,
            reference: Some(snippet(r, SNIPPET)),
            generated: Some(snippet(g, SNIPPET)),
        }),
    }
}

fn compare_attrs(a: &Element, b: &Element, path: &str, out: &mut Vec<Diff>) {
    for (k, va) in &a.attrs {
        match b.attrs.get(k) {
            None => out.push(Diff {
                path: path.to_string(),
                kind: DiffKind::AttrMissing,
                attr: Some(k.clone()),
                reference: Some(truncate(va)),
                generated: None,
            }),
            Some(vb) if vb != va => out.push(Diff {
                path: path.to_string(),
                kind: DiffKind::AttrValue,
                attr: Some(k.clone()),
                reference: Some(truncate(va)),
                generated: Some(truncate(vb)),
            }),
            _ => {}
        }
    }
    for k in b.attrs.keys() {
        if !a.attrs.contains_key(k) {
            out.push(Diff {
                path: path.to_string(),
                kind: DiffKind::AttrExtra,
                attr: Some(k.clone()),
                reference: None,
                generated: Some(truncate(&b.attrs[k])),
            });
        }
    }
}

/// 対応付け用の署名。これが等しいノードどうしを「同じ位置のもの」とみなす。
fn signature(n: &NNode) -> String {
    match n {
        NNode::Text(t) => {
            let head: String = t.chars().take(24).collect();
            format!("#text:{head}")
        }
        NNode::Element(e) => e.selector(),
    }
}

fn compare_children(ra: &[NNode], gb: &[NNode], path: &str, out: &mut Vec<Diff>) {
    if out.len() >= MAX_DIFFS {
        return;
    }
    let ops = align(ra, gb);
    let mut counter = std::collections::HashMap::<String, usize>::new();
    for op in ops {
        if out.len() >= MAX_DIFFS {
            return;
        }
        match op {
            Op::Both(i, j) => {
                let child_path = child_path(path, &ra[i], &mut counter);
                compare_node(&ra[i], &gb[j], &child_path, out);
            }
            Op::Ref(i) => {
                let child_path = child_path(path, &ra[i], &mut counter);
                out.push(Diff {
                    path: child_path,
                    kind: DiffKind::Missing,
                    attr: None,
                    reference: Some(snippet(&ra[i], SNIPPET)),
                    generated: None,
                });
            }
            Op::Gen(j) => {
                let child_path = child_path(path, &gb[j], &mut counter);
                out.push(Diff {
                    path: child_path,
                    kind: DiffKind::Extra,
                    attr: None,
                    reference: None,
                    generated: Some(snippet(&gb[j], SNIPPET)),
                });
            }
        }
    }
}

fn child_path(
    parent: &str,
    node: &NNode,
    counter: &mut std::collections::HashMap<String, usize>,
) -> String {
    let label = match node {
        NNode::Text(_) => "#text".to_string(),
        NNode::Element(e) => e.selector(),
    };
    let n = counter.entry(label.clone()).or_insert(0);
    *n += 1;
    let indexed = if *n > 1 {
        format!("{label}[{n}]")
    } else {
        label
    };
    if parent.is_empty() {
        indexed
    } else {
        format!("{parent} > {indexed}")
    }
}

enum Op {
    Both(usize, usize),
    Ref(usize),
    Gen(usize),
}

/// 共通前後を削ってから LCS で対応付ける
fn align(a: &[NNode], b: &[NNode]) -> Vec<Op> {
    let sa: Vec<String> = a.iter().map(signature).collect();
    let sb: Vec<String> = b.iter().map(signature).collect();

    let mut head = 0;
    while head < sa.len() && head < sb.len() && sa[head] == sb[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < sa.len() - head
        && tail < sb.len() - head
        && sa[sa.len() - 1 - tail] == sb[sb.len() - 1 - tail]
    {
        tail += 1;
    }

    let mut ops: Vec<Op> = (0..head).map(|i| Op::Both(i, i)).collect();

    let ma = &sa[head..sa.len() - tail];
    let mb = &sb[head..sb.len() - tail];

    if ma.len() > LCS_LIMIT || mb.len() > LCS_LIMIT {
        // 巨大な差分は LCS が重くなるので位置比較にフォールバックする
        let n = ma.len().min(mb.len());
        for k in 0..n {
            ops.push(Op::Both(head + k, head + k));
        }
        for k in n..ma.len() {
            ops.push(Op::Ref(head + k));
        }
        for k in n..mb.len() {
            ops.push(Op::Gen(head + k));
        }
    } else {
        // 標準的な LCS DP
        let (n, m) = (ma.len(), mb.len());
        let mut dp = vec![0u32; (n + 1) * (m + 1)];
        let idx = |i: usize, j: usize| i * (m + 1) + j;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[idx(i, j)] = if ma[i] == mb[j] {
                    dp[idx(i + 1, j + 1)] + 1
                } else {
                    dp[idx(i + 1, j)].max(dp[idx(i, j + 1)])
                };
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < n && j < m {
            if ma[i] == mb[j] {
                ops.push(Op::Both(head + i, head + j));
                i += 1;
                j += 1;
            } else if dp[idx(i + 1, j)] >= dp[idx(i, j + 1)] {
                ops.push(Op::Ref(head + i));
                i += 1;
            } else {
                ops.push(Op::Gen(head + j));
                j += 1;
            }
        }
        while i < n {
            ops.push(Op::Ref(head + i));
            i += 1;
        }
        while j < m {
            ops.push(Op::Gen(head + j));
            j += 1;
        }
    }

    for k in 0..tail {
        ops.push(Op::Both(sa.len() - tail + k, sb.len() - tail + k));
    }
    ops
}

fn truncate(s: &str) -> String {
    if s.chars().count() <= SNIPPET {
        s.to_string()
    } else {
        s.chars().take(SNIPPET).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{NormOpts, parse_and_normalize};

    fn diffs(a: &str, b: &str) -> Vec<Diff> {
        let opts = NormOpts::default();
        compare(
            &parse_and_normalize(a, &opts),
            &parse_and_normalize(b, &opts),
        )
    }

    #[test]
    fn identical_documents_have_no_diffs() {
        assert!(diffs("<p>あ<br />い</p>", "<p>あ<br />い</p>").is_empty());
    }

    #[test]
    fn an_extra_element_does_not_cascade() {
        let d = diffs(
            "<div><p>a</p><p>b</p><p>c</p></div>",
            "<div><p>a</p><hr /><p>b</p><p>c</p></div>",
        );
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].kind, DiffKind::Extra);
    }

    #[test]
    fn attribute_value_mismatch_is_located() {
        let d = diffs(
            "<link href=\"../../default.css\" />",
            "<link href=\"../../aozora.css\" />",
        );
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].kind, DiffKind::AttrValue);
        assert_eq!(d[0].attr.as_deref(), Some("href"));
    }
}
