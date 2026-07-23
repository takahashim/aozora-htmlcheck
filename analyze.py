#!/usr/bin/env python3
"""results.jsonl を参照 HTML の世代で切り分けて集計する。

青空文庫の公開 HTML は生成時期によって外枠のテンプレートが違う。
旧世代の参照と比べても aozora2 の変換品質は測れないので、
世代を分けたうえで本文まわりの一致率と差分クラスタを出す。
"""
import collections
import json
import re
import sys

PATH = sys.argv[1] if len(sys.argv) > 1 else "results.jsonl"
ROWS = [json.loads(line) for line in open(PATH)]
for r in ROWS:
    r.setdefault("diffs", [])

BODY_REGIONS = (
    "main_text",
    "bibliographical_information",
    "notation_notes",
    "after_text",
)


def generation(r):
    """参照 HTML のテンプレート世代。div.metadata が生成側にしかなければ旧世代。"""
    if r["status"] == "exact":
        return "current"
    if not r["doctype_equal"]:
        return "legacy-handmade"
    if r["regions"].get("metadata", {}).get("presence") == "generated_only":
        return "old"
    return "current"


def shorten(path):
    return (
        re.sub(r"\[\d+\]", "", path)
        .replace("html > body > div.", "")
        .replace("html > body > ", "")
        .replace("html > head > ", "head/")
    )


def signature(diff):
    key = (diff["kind"], shorten(diff["path"]))
    return key + ((diff["attr"],) if diff.get("attr") else ())


def pct(n, d):
    return f"{n * 100 / d:6.2f}%" if d else "     -"


def main():
    groups = collections.defaultdict(list)
    for r in ROWS:
        groups[generation(r)].append(r)

    print(f"# 参照 HTML の世代別集計 ({len(ROWS)} 件)\n")
    for name in ("current", "old", "legacy-handmade"):
        sub = groups.get(name, [])
        if not sub:
            continue
        st = collections.Counter(r["status"] for r in sub)
        ok = st["exact"] + st["equivalent"]
        print(f"## {name}: {len(sub)} 件")
        print(f"  バイト一致    {st['exact']:6}  {pct(st['exact'], len(sub))}")
        print(f"  構造的に等価  {st['equivalent']:6}  {pct(st['equivalent'], len(sub))}")
        print(f"  合格計        {ok:6}  {pct(ok, len(sub))}")
        for reg in BODY_REGIONS:
            tot = sum(
                1 for r in sub if r["regions"].get(reg, {}).get("presence") != "absent"
            )
            eq = sum(
                1
                for r in sub
                if r["regions"].get(reg, {}).get("presence") != "absent"
                and r["regions"][reg]["equal"]
            )
            print(f"    {reg:30} {eq:6}/{tot:<6} {pct(eq, tot)}")
        print()

    current_bad = [r for r in groups["current"] if r["status"] == "different"]
    print(f"# 現行テンプレの参照で不一致の {len(current_bad)} 件: 差分クラスタ\n")
    clusters = collections.Counter(
        tuple(sorted({signature(d) for d in r["diffs"]})) for r in current_bad
    )
    cumulative = 0
    for sig, n in clusters.most_common(15):
        cumulative += n
        print(f"{n:5} 件 (累積 {pct(cumulative, len(current_bad))})")
        for s in sig[:4]:
            attr = f" @{s[2]}" if len(s) > 2 else ""
            print(f"        {s[0]:13} {s[1]}{attr}")
        if len(sig) > 4:
            print(f"        … 他 {len(sig) - 4} 種")
        print()


if __name__ == "__main__":
    main()
