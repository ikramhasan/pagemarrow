"""Held-out Markdown structure: WebMainBench test domains, scored against the human-corrected Markdown. structure.py <engine>...
Per element type, micro F1 over pages. Pages where the reference has none of a type still count against engines that invent it."""

import json
import re
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

A = sys.argv
sys.argv = ["x"]
import contextlib
import io

with contextlib.redirect_stdout(io.StringIO()):
    import fixtures as F
R = Path(__file__).resolve().parent.parent
K = ["heading", "code", "lang", "tablerow", "listitem", "math", "image", "link"]


def gt():
    ids = {json.loads(l)["id"] for l in open(R / "data/c/wmb_test/gt.jsonl")}
    c = R / "data/c/wmb_test/md.jsonl"
    if not c.exists():
        with open(c, "w") as f:
            for l in open(R / "data/dl_wmb/webmainbench.jsonl"):
                d = json.loads(l)
                i = d.get("id") or d.get("track_id")
                if i in ids:
                    f.write(json.dumps({"id": i, "md": d["convert_main_content"] or ""}, ensure_ascii=False) + "\n")
    return {json.loads(l)["id"]: json.loads(l)["md"] for l in open(c)}


def pipes(m):  # the reference writes tables as "a | b" under a ---|--- rule
    o = []
    t = False
    for l in m.split("\n"):
        if re.fullmatch(r"\s*:?-{3,}:?(\s*\|\s*:?-{3,}:?)+\s*", l):
            if o and "|" in o[-1] and o[-1].strip()[:1] != "|":
                o[-1] = "|" + o[-1] + "|"
            t = True
            continue
        if t and "|" in l and l.strip()[:1] != "|":
            l = "|" + l + "|"
        elif "|" not in l:
            t = False
        o.append(l)
    return "\n".join(o)


def one(e):
    G = gt()
    P = {json.loads(l)["id"]: json.loads(l) for l in open(R / f"results/wmb_test/{e}.jsonl")}
    z = defaultdict(lambda: [0, 0, 0])
    for i, g in G.items():
        a, b = F.els(P[i].get("md") or P[i].get("text") or ""), F.els(pipes(g))
        for k in K:
            x, y = Counter(a[k]), Counter(b[k])
            q = z[k]
            q[0] += sum((x & y).values())
            q[1] += sum(x.values())
            q[2] += sum(y.values())
    return e, {k: tuple(v) for k, v in z.items()}


if __name__ == "__main__":
    gt()
    E = A[1:]
    with ProcessPoolExecutor(3) as ex:
        R_ = list(ex.map(one, E))
    print(f"{'engine':18}" + "".join(f"{k:>10}" for k in K))
    print(f"{'(in reference)':18}" + "".join(f"{R_[0][1][k][2]:10}" for k in K))
    for e, z in R_:
        print(f"{e:18}" + "".join(f"{2 * z[k][0] / max(1, z[k][1] + z[k][2]):10.3f}" for k in K))
