"""Block-level F1 of decision rules on cross-validated predictions, for WCXB dev AND WebMainBench training pages. rules_two_corpora.py <cv>..."""

import sys

AR = sys.argv[1:]
sys.path.insert(0, "train")
sys.argv = ["x", AR[0], "99,103"]
import numpy as np
import rules_ablation
from rules_ablation import *

rules_ablation.TD = [99, 103]
W = {}
for k in range(4):
    raw = np.fromfile(f"data/train/wmb_train.{k}.st", "u4")
    i = 0
    for q in open(f"data/train/wmb_train.{k}.list"):
        n = int(raw[i])
        W[q.rstrip("\n")] = raw[i + 1 : i + 1 + n * 18].reshape(n, 18)
        i += 1 + n * 18
W.update(ST)
Z = [np.load(f"data/train/{a}.cv.npz")["p"] for a in AR]
use = [
    p
    for p in range(len(d.ids))
    if d.off[p + 1] > d.off[p] and all(z[d.off[p] : d.off[p + 1]].any() for z in Z) and d.oracle[p] >= 0.8
]
src = d.src[use]
print({s: int((src == s).sum()) for s in set(src)})


def f1(n, s, y):
    t = n[s].sum() + n[y].sum()
    return 2 * n[s & y].sum() / t if t else 1.0


def title(st, s, n):
    k = np.where(s)[0]
    s = s.copy()
    if len(k):
        h = [i for i in range(max(0, k[0] - 40), min(len(s), k[0] + 4)) if st[i, 5] == 1]
        if h:
            s[h[-1]] = True
    return s


V = {
    "raw": lambda p, n, st: choose(p, n),
    "peers.3": lambda p, n, st: choose(peers(p, n, st, 2, 0.3), n),
    "peers.6": lambda p, n, st: choose(peers(p, n, st, 2, 0.6), n),
}


def q(p, n, st):
    return choose(peers(p, n, st, 2, 0.6), n)


V |= {
    "+isl": lambda p, n, st: isl(p, n, q(p, n, st), st, lambda x: pre(x) | cells(x)),
    "+pre only": lambda p, n, st: isl(p, n, q(p, n, st), st, pre),
    "+orphan": lambda p, n, st: orphan(n, q(p, n, st), st),
    "+headfill": lambda p, n, st: headfill(p, n, q(p, n, st), st, 0.05),
    "+title": lambda p, n, st: title(st, q(p, n, st), n),
}
for a, z in zip(AR, Z):
    for nm, v in V.items():
        if a != AR[0] and nm not in ("raw", "peers.6"):
            continue
        r = np.array(
            [
                f1(n, v(z[x:y_], n, W[d.files[p]]), d.y[x:y_] >= 0.5)
                for p in use
                for x, y_ in [(d.off[p], d.off[p + 1])]
                for n in [d.n[x:y_].astype(float)]
            ]
        )
        if nm == "raw":
            b = r
        print(
            f"{a:4}{nm:10}",
            {s: f"{r[src == s].mean():.4f} ({(r - b)[src == s].mean():+.4f})" for s in sorted(set(src))},
            flush=True,
        )
