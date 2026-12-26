"""Align block tokens to ground truth. Writes data/train/<c>.<k>.npz : y (matched fraction), n (tokens), page offsets, plus token hash lists."""

import json
import re
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

import numpy as np
from rapidfuzz.distance import LCSseq

CJK = re.compile(r"[\u3040-\u30ff\u3400-\u9fff]")


def tok(s):
    return re.findall(r"\w+", CJK.sub(lambda m: " " + m[0] + " ", s).lower())


def f1(p, r):
    if not p or not r:
        return float(not p and not r)
    o = sum((Counter(p) & Counter(r)).values())
    return 2 * o / (len(p) + len(r))


def page(bl, gt):
    G = tok(gt)
    T = [tok(b["t"]) for b in bl]
    S = [t for x in T for t in x]
    n = np.array([len(t) for t in T])
    if not G:
        return np.zeros(len(T)), n, (f1([], G))
    voc = {}

    def ids(x):
        return [voc.setdefault(t, len(voc)) for t in x]

    a, b = ids(S)[:60000], ids(G)[:60000]
    hit = np.zeros(len(S), bool)
    for o in LCSseq.opcodes(a, b):
        if o.tag == "equal":
            hit[o.src_start : o.src_end] = True
    off = np.r_[0, np.cumsum(n)]
    g3 = set(zip(G, G[1:], G[2:]))
    g2 = set(zip(G, G[1:]))
    y = np.zeros(len(T))
    seen = Counter()
    for i, t in enumerate(T):
        if not t:
            continue
        l = hit[off[i] : off[i + 1]].mean()
        if len(t) >= 6:
            c = np.mean([x in g3 for x in zip(t, t[1:], t[2:])])
            k = tuple(t)
            # order differs from the page: trust n-gram containment, but only for the first copy
            y[i] = max(l if c > 0.3 else min(l, c), c if (l > 0.15 or seen[k] == 0) and l < 0.5 and seen[k] == 0 else 0)
            seen[k] += 1
        elif len(t) >= 3:
            y[i] = l if any(x in g2 for x in zip(t, t[1:])) else 0
        else:
            y[i] = l
    # isolated one/two word hits far from any other match are coincidences
    ok = y >= 0.6
    for i, t in enumerate(T):
        if len(t) <= 2 and y[i] > 0:
            w = ok[max(0, i - 3) : i + 4]
            if w.sum() - ok[i] == 0:
                y[i] = 0
    keep = [t for i in range(len(T)) if y[i] >= 0.5 for t in T[i]]
    return y, n, f1(keep, G)


def shard(a):
    c, k = a
    gt = {}
    for l in open(f"data/c/{c}/gt.jsonl"):
        d = json.loads(l)
        gt[d["id"]] = d
    Y = []
    N = []
    off = [0]
    O = []
    ids = []
    W = []
    wo = [0]
    C = []
    co = [0]
    for l, p in zip(open(f"data/train/{c}.{k}.tok"), open(f"data/train/{c}.{k}.list")):
        i = p.split("\t")[0].rsplit("/", 1)[1][:-5]
        bl = json.loads(l)
        y, n, o = page(bl, gt[i]["text"])
        Y.append(y)
        N.append(n)
        off.append(off[-1] + len(y))
        O.append(o)
        ids.append(i)
        for b in bl:
            W += b["w"]
            wo.append(len(W))
            C += b["c"]
            co.append(len(C))
    np.savez(
        f"data/train/{c}.{k}.npz",
        y=np.concatenate(Y).astype("f4"),
        n=np.concatenate(N).astype("i4"),
        off=np.array(off),
        oracle=np.array(O),
        ids=np.array(ids),
        W=np.array(W, "u4"),
        wo=np.array(wo),
        C=np.array(C, "u4"),
        co=np.array(co),
    )
    return c, k, O, ids


if __name__ == "__main__":
    from collections import defaultdict

    with ProcessPoolExecutor(4) as ex:
        R = list(ex.map(shard, [(c, k) for c in sys.argv[1:] for k in range(4)]))
    for c in sys.argv[1:]:
        ty = {}
        for l in open(f"data/c/{c}/gt.jsonl"):
            d = json.loads(l)
            ty[d["id"]] = d["type"]
        a = defaultdict(list)
        low = []
        for cc, _k, O, ids in R:
            if cc == c:
                for o, i in zip(O, ids):
                    a[ty[i]].append(o)
                    a["ALL"].append(o)
                    low.append((o, i))
        print(c, {t: (len(v), round(float(np.mean(v)), 3)) for t, v in a.items()})
        print(sorted(low)[:25])
