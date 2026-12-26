"""Cached-feature experiments on stage 1. exp.py cache | exp.py run 'name:key=val,...' ... | exp.py final <out> key=val,..."""

import hashlib
import os
import sys

import numpy as np

sys.path.insert(0, "train")
A = sys.argv[1:]
sys.argv = ["x"]
import train as T
from train import *

S = float(os.environ.get("SUB", 0.3))
CA = os.environ.get("CA", "data/train/cache")


def setup():
    d = load()
    fold = np.array([int(hashlib.md5(x.encode()).hexdigest(), 16) % K for x in d.dom])
    al = np.arange(len(d.ids))
    wc = d.src == "wcxb_dev"
    nz = np.diff(d.off) > 0
    nz &= (wc | (np.random.default_rng(5).random(len(wc)) < S)) & ((d.oracle >= 0.8) | wc)
    return d, fold, al, wc, nz


def cache():
    d, fold, al, wc, nz = setup()
    os.makedirs(CA, exist_ok=True)
    for k in range(K):
        np.save(f"{CA}/x{k}.npy", feats(d, al[(fold == k) & nz], pack(lexicon(d, al[fold != k])), f"c{k}").astype("f4"))
        log("cached", k)


def cfg(s):
    return {k: float(v) for k, v in (x.split("=") for x in s.split(",") if x)}


def prep(d, X, r, c):
    if c.get("src", 0):
        X = X.copy()
        X[:, -1] = (d.src[d.page[r]] == "wcxb_dev").astype("f4")  # engine emits src=1 as its last column
    return X


IMP = None


def model(X, y, w, c, seed=1):
    ig = None
    if c.get("top") and os.path.exists("data/train/imp.npy"):
        im = np.load("data/train/imp.npy")
        ig = [int(i) for i in np.argsort(-im)[int(c["top"]) :] if i < X.shape[1]]
    n = int(c.get("n", 120))
    q = Pool(X[w > 0], (y[w > 0] >= 0.5).astype(int), weight=w[w > 0] / w[w > 0].mean())
    q.quantize(border_count=int(c.get("b", 48)))
    m = CatBoostClassifier(
        iterations=n,
        depth=int(c.get("d", 6)),
        learning_rate=c.get("lr") or max(0.05, min(0.2, 22 / n)),
        l2_leaf_reg=c.get("l2", 6),
        border_count=int(c.get("b", 48)),
        thread_count=TH,
        random_seed=seed,
        verbose=0,
        bootstrap_type="Bernoulli",
        subsample=c.get("ss", 0.5),
        rsm=c.get("rsm", 0.5),
        score_function="L2",
        leaf_estimation_iterations=1,
        ignored_features=ig,
        allow_writing_files=False,
    )
    m.fit(q)
    return m


def wts(d, c):
    """clean: ignore rows whose ground truth is demonstrably cut off or empty (train/noise.py). shop: weight of shop-like page types. ws: share of wmb pages used."""
    T.WMBW = c.get("wmb", 0.35)
    w = weights(d)
    if c.get("clean"):
        z = np.load("data/train/noise.npz")
        for i, p in enumerate(z["pages"]):
            w[d.off[p] : d.off[p + 1]][z["mask"][z["off"][i] : z["off"][i + 1]]] = 0
    if c.get("shop"):
        w = w * np.where(np.isin(d.type, ["product", "collection", "listing"]), c["shop"], 1)[d.page]
    if c.get("doc"):
        w = w * np.where(np.isin(d.type, ["documentation"]), c["doc"], 1)[d.page]
    if c.get("ws", 1) < 1:
        w = w * ((d.src == "wcxb_dev") | (np.random.default_rng(9).random(len(d.src)) < c["ws"]))[d.page]
    return w


if __name__ == "__main__":
    if A[0] == "cache":
        cache()
    elif A[0] == "run":
        d, fold, al, wc, nz = setup()
        rw = [rows(d, al[(fold == k) & nz]) for k in range(K)]
        X = [np.load(f"{CA}/x{k}.npy") for k in range(K)]
        base = None
        for a in A[1:]:
            nm, _, s = a.partition(":")
            c = cfg(s)
            w = wts(d, c)
            P = np.zeros(len(d.y))
            for k in range(K):
                o = [j for j in range(K) if j != k]
                r = np.concatenate([rw[j] for j in o])
                tr = np.concatenate([X[j] for j in o])
                kp = w[r] > 0
                m = model(prep(d, tr[kp], r[kp], c), d.y[r[kp]], w[r[kp]], c)
                te = X[k]
                e = prep(d, te, rw[k], c)
                P[rw[k]] = m.predict_proba(e)[:, 1]
                del tr
                imp = (imp if k else 0) + m.get_feature_importance()
            if not c.get("top") and c.get("src"):
                np.save("data/train/imp.npy", imp)
            f = evalp(d, al[wc & nz], P, show=False)
            ty = d.type[al[wc & nz]]
            base = f[:, 0] if base is None else base
            dd = f[:, 0] - base
            np.savez(f"data/train/{nm}.cv.npz", p=P, f=f, pages=al[wc & nz])
            log(
                f"{nm:14} F1 {f[:, 0].mean():.4f} ({dd.mean():+.4f} ±{dd.std() / len(dd) ** 0.5:.4f})",
                {t[:4]: round(float(f[ty == t, 0].mean()), 3) for t in sorted(set(ty))},
            )
    elif A[0] == "final":
        d, fold, al, wc, nz = setup()
        c = cfg(A[2])
        w = wts(d, c)
        # no domain of any held-out corpus may be seen in training, neither by the lexicon nor by the forest
        ex = set()
        for h in ("wcxb_test", "wmb_test", "scrapinghub", "wceb"):
            for l in open(f"data/c/{h}/gt.jsonl"):
                g = json.loads(l)
                if g.get("domain"):
                    ex.add(reg(g["domain"]))
        ok = np.array([x not in ex for x in d.dom])
        log("held-out domains", len(ex), "training pages dropped", int((~ok & nz).sum()), "of", int(nz.sum()))
        w = w * ok[d.page]
        X = np.concatenate([np.load(f"{CA}/x{k}.npy") for k in range(K)])
        r = np.concatenate([rows(d, al[(fold == k) & nz]) for k in range(K)])
        kp = w[r] > 0
        b = pack(lexicon(d, al[(wc | nz) & ok]), pack_forest(model(prep(d, X[kp], r[kp], c), d.y[r[kp]], w[r[kp]], c)))
        open(A[1], "wb").write(b)
        log("bytes", len(b))
