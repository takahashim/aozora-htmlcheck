#!/usr/bin/env python3
"""現行 aozora2 の全件出力ハッシュを取る/比較する（木化リファクタの byte一致検証用）。"""
import json, subprocess, hashlib, sys, os
from concurrent.futures import ProcessPoolExecutor

BIN = os.environ.get("AOZORA2", "../aozora2/target/release/aozora2")
def h(zip_path):
    r = subprocess.run([BIN, "html", "--zip", zip_path], capture_output=True)
    return hashlib.sha1(r.stdout).hexdigest() if r.returncode == 0 else "ERR"

def run(out):
    pairs = json.load(open("pairs.json")) if os.path.exists("pairs.json") else None
    if pairs is None:
        # results-oracle.jsonl から zip 一覧
        zips = [json.loads(l)["zip"] for l in open("results-oracle.jsonl")]
    else:
        zips = [p["zip"] for p in pairs]
    with ProcessPoolExecutor() as ex:
        hs = list(ex.map(h, zips, chunksize=32))
    with open(out, "w") as f:
        for z, hh in zip(zips, hs):
            f.write(f"{hh} {z}\n")
    print(f"{len(zips)} 件 -> {out}", file=sys.stderr)

if __name__ == "__main__":
    run(sys.argv[1] if len(sys.argv) > 1 else "snapshot.txt")
