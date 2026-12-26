"""score.py <corpus> [engine...] : official WCXB word-F1, snippet rates, failure rates, latency. --by-type for breakdown."""

import json
import re
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from mdtext import md2text

R = Path(__file__).resolve().parent.parent


def tok(s):
    return re.findall(r"\w+", s.lower())


CJK = re.compile(r"[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]")


def prf(p, r):
    if not r:
        return (1.0, 1.0, 1.0) if not p else (0.0, 0.0, 0.0)
    if not p:
        return 0.0, 0.0, 0.0
    o = sum((Counter(p) & Counter(r)).values())
    a, b = o / len(p), o / len(r)
    return a, b, 2 * a * b / (a + b) if o else 0.0


def toks(s, cjk):
    return tok(CJK.sub(lambda m: " " + m[0] + " ", s)) if cjk else tok(s)


def one(a):
    e, c = a
    G = [json.loads(l) for l in open(R / "data/c" / c / "gt.jsonl")]
    cj = c.startswith("wmb")
    rows = []
    P = {}
    for l in open(R / "results" / c / f"{e}.jsonl"):
        d = json.loads(l)
        P[d["id"]] = d
    if len(P) < len(G):
        return e, None
    for g in G:
        d = P[g["id"]]
        t = d["text"] if d.get("text") is not None else md2text(d.get("md") or "")
        ref = md2text(g["text"]) if g.get("md") else g["text"]
        p, r, f = prf(toks(t, cj), toks(ref, cj))
        lo = t.lower()
        w = sum(s.lower() in lo for s in g["with"]) / len(g["with"]) if g.get("with") else None
        x = sum(s.lower() in lo for s in g["without"]) / len(g["without"]) if g.get("without") else None
        rows.append(
            dict(
                id=g["id"],
                type=g["type"],
                p=p,
                r=r,
                f=f,
                ms=d["ms"],
                err=bool(d.get("error")),
                empty=bool(ref.strip()) and not t.strip(),
                w=w,
                x=x,
            )
        )
    return e, rows


if __name__ == "__main__":
    A = [a for a in sys.argv[1:] if a[0] != "-"]
    c = A[0]
    es = A[1:] or sorted(p.stem for p in (R / "results" / c).glob("*.jsonl"))

    def m(v):
        return sum(v) / max(1, len(v))

    def q(v, z):
        return sorted(v)[int(z * (len(v) - 1))]

    with ProcessPoolExecutor(3) as ex:
        res = [(e, r) for e, r in ex.map(one, [(e, c) for e in es]) if r]
    res.sort(key=lambda t: -m([x["f"] for x in t[1]]))
    print(
        f"{c}  n={len(res[0][1])}\n{'engine':22}{'F1':>7}{'P':>7}{'R':>7}{'with':>7}{'w/out':>7}{'F1<.2':>7}{'err%':>6}{'empty%':>7}{'p50ms':>9}{'p95ms':>9}{'mean':>9}"
    )
    for e, r in res:

        def g(k):
            return [x[k] for x in r if x[k] is not None]

        print(
            f"{e:22}{m(g('f')):7.4f}{m(g('p')):7.3f}{m(g('r')):7.3f}{m(g('w')):7.3f}{m(g('x')):7.3f}{100 * m([x < 0.2 for x in g('f')]):7.1f}{100 * m(g('err')):6.1f}{100 * m(g('empty')):7.1f}{q(g('ms'), 0.5):9.2f}{q(g('ms'), 0.95):9.2f}{m(g('ms')):9.2f}"
        )
    if "--by-type" in sys.argv:
        T = sorted({x["type"] for x in res[0][1]})
        print("\n" + " " * 22 + "".join(f"{t[:11]:>12}" for t in T))
        for e, r in res:
            print(f"{e:22}" + "".join(f"{m([x['f'] for x in r if x['type'] == t]):12.3f}" for t in T))
