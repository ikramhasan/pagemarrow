"""Two-stage training with domain-grouped folds. Every lexicon / stage-1 score a row sees comes from folds that exclude its domain.
usage: train.py <tag> [--final]  -> prints CV F1 on wcxb_dev, writes engine model"""

import json
import os
import struct
import subprocess
import sys
import time
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from catboost import CatBoostClassifier, Pool

K = 3
C = ["wcxb_dev", "wmb_train"]
MAGIC = 0x574F524D
T1 = int(os.environ.get("T1", 120))
T2 = int(os.environ.get("T2", 200))
WMBW = float(os.environ.get("WMBW", 0.35))
DEPTH = int(os.environ.get("DEPTH", 6))
SUB = float(os.environ.get("SUB", 0.3))
TH = int(os.environ.get("TH", 3))
t0 = time.time()


def log(*a):
    return print(f"[{time.time() - t0:5.0f}s]", *a, flush=True)


class D:
    pass


def load():
    d = D()
    Y = []
    N = []
    pl = []
    src = []
    ids = []
    dom = []
    W = []
    wl = []
    Cc = []
    cl = []
    d.files = []
    for c in C:
        gd = {}
        for l in open(f"data/c/{c}/gt.jsonl"):
            g = json.loads(l)
            gd[g["id"]] = g
        for k in range(4):
            z = np.load(f"data/train/{c}.{k}.npz")
            Y.append(z["y"])
            N.append(z["n"])
            pl.append(np.diff(z["off"]))
            src += [c] * len(z["ids"])
            ids += list(z["ids"])
            W.append(z["W"])
            wl.append(np.diff(z["wo"]))
            Cc.append(z["C"])
            cl.append(np.diff(z["co"]))
            d.files += [l.rstrip("\n") for l in open(f"data/train/{c}.{k}.list")]
            dom += [reg(gd[i].get("domain") or i) for i in z["ids"]]
            d.__dict__.setdefault("oracle", []).append(z["oracle"])
            d.__dict__.setdefault("type", []).extend([gd[i]["type"] for i in z["ids"]])
            d.__dict__.setdefault("G", []).extend([gd[i]["text"] for i in z["ids"]])
    cat = np.concatenate
    d.y = cat(Y)
    d.n = cat(N)
    d.off = np.r_[0, np.cumsum(cat(pl))]
    d.src = np.array(src)
    d.ids = ids
    d.dom = np.array(dom)
    d.W = cat(W)
    d.wo = np.r_[0, np.cumsum(cat(wl))]
    d.C = cat(Cc)
    d.co = np.r_[0, np.cumsum(cat(cl))]
    d.oracle = cat(d.oracle)
    d.type = np.array(d.type)
    d.page = np.repeat(np.arange(len(ids)), np.diff(d.off))
    return d


def reg(h):
    p = h.split(".")
    n = (
        3
        if len(p) > 2 and len(p[-1]) == 2 and p[-2] in ("co", "com", "org", "net", "gov", "edu", "ac", "or", "ne", "go")
        else 2
    )
    return ".".join(p[-n:])


def lexicon(d, pages, cap=9000):
    """log-odds per token, counted once per domain-page with page-capped weight"""
    pm = np.zeros(len(d.ids), bool)
    pm[pages] = True
    rm = pm[d.page]
    lab = d.y >= 0.5
    out = {}
    for tk, o, minp, cp in ((d.W, d.wo, 6, cap), (d.C, d.co, 4, cap)):
        row = np.repeat(np.arange(len(d.y)), np.diff(o))
        s = rm[row]
        t = tk[s]
        r = row[s]
        pg = d.page[r]
        l = lab[r]
        # collapse to (token,page,label) with sqrt damping so one long page cannot own a token
        key = np.stack([t.astype("i8"), pg.astype("i8") * 2 + l], 1)
        u, c = np.unique(key[:, 0] * (1 << 22) + key[:, 1], return_counts=True)
        tt = u >> 22
        ll = u & 1
        pp = (u & ((1 << 22) - 1)) >> 1
        v = np.sqrt(c)
        order = np.argsort(tt, kind="stable")
        tt = tt[order]
        ll = ll[order]
        pp = pp[order]
        v = v[order]
        ut, st = np.unique(tt, return_index=True)
        pos = np.add.reduceat(v * ll, st)
        neg = np.add.reduceat(v * (1 - ll), st)
        doms = np.add.reduceat(np.r_[True, (tt[1:] != tt[:-1]) | (pp[1:] != pp[:-1])].astype(int), st)
        base = pos.sum() / neg.sum()
        lo = np.log((pos + 2 * base / (1 + base) * 2) / (neg + 2 / (1 + base) * 2) / base)
        ok = doms >= minp
        sc = np.abs(lo) * np.sqrt(np.minimum(pos + neg, 400))
        sc[~ok] = 0
        for j in np.argsort(-sc)[:cp]:
            if sc[j] > 0:
                out[int(ut[j])] = int(np.clip(round(lo[j] * 16), -127, 127))
    return out


def pack_forest(m):
    j = f"/tmp/cb{os.getpid()}.json" if False else f"data/train/cb{os.getpid()}.json"
    m.save_model(j, format="json")
    J = json.load(open(j))
    os.remove(j)
    ff = J["features_info"]["float_features"]
    used = defaultdict(set)
    for t in J["oblivious_trees"]:
        for s in t["splits"] or []:
            used[s["float_feature_index"]].add(s["border"])
    slot = {}
    b = bytearray(struct.pack("<H", len(used)))
    for i, f in enumerate(sorted(used)):
        bd = sorted(used[f])
        slot[f] = (i, {x: k for k, x in enumerate(bd)})
        col = ff[f]["flat_feature_index"]
        b += struct.pack("<HB", col, len(bd)) + struct.pack(f"<{len(bd)}f", *bd)
    mx = max(abs(v) for t in J["oblivious_trees"] for v in t["leaf_values"])
    sc = mx / 32000
    bias = J["scale_and_bias"][1]
    bias = bias[0] if isinstance(bias, list) else bias
    b += struct.pack("<Hff", len(J["oblivious_trees"]), sc, bias)
    for t in J["oblivious_trees"]:
        sp = t["splits"] or []
        b += struct.pack("<B", len(sp))
        for s in sp:
            i, bm = slot[s["float_feature_index"]]
            b += struct.pack("<HB", i, bm[s["border"]])
        b += struct.pack(f"<{len(t['leaf_values'])}h", *[round(v / sc) for v in t["leaf_values"]])
    return bytes(b)


def pack(lex, *fs):
    b = bytearray(struct.pack("<II", MAGIC, len(lex)))
    for k, v in lex.items():
        b += struct.pack("<Ib", k, v)
    return bytes(b + struct.pack("<B", len(fs)) + b"".join(fs))


def feats(d, pages, model, name):
    """run the real engine to produce features (no train/serve skew)"""
    mp = f"data/train/{name}.bin"
    open(mp, "wb").write(model)
    ch = np.array_split(np.asarray(pages), 5)

    def f(k):
        lp = f"data/train/{name}.{k}.fl"
        op = f"data/train/{name}.{k}.f32"
        open(lp, "w").write("".join(d.files[p] + "\n" for p in ch[k]))
        subprocess.run(["target/release/dump", "feats", lp, op, mp], check=True)
        raw = np.fromfile(op, "f4")
        os.remove(op)
        os.remove(lp)
        iv = raw.view("u4")
        i = 0
        out = []
        for p in ch[k]:
            n, c = int(iv[i]), int(iv[i + 1])
            assert n == d.off[p + 1] - d.off[p], (d.files[p], n)
            out.append((i + 2, n * c))
            i += 2 + n * c
        F = c
        return np.concatenate([raw[a : a + l] for a, l in out]).reshape(-1, F)

    with ThreadPoolExecutor(5) as ex:
        X = np.concatenate(list(ex.map(f, range(len(ch)))))
    return X


def rows(d, pages):
    return np.concatenate([np.arange(d.off[p], d.off[p + 1]) for p in pages])


def weights(d):
    np.zeros(len(d.ids))
    gt = np.add.reduceat(np.where(d.y >= 0.5, d.n, 0), d.off[:-1] * (np.diff(d.off) > 0))
    gt = np.maximum(gt, 30)
    w = (d.n + 1.5) / (gt[d.page] + 60.0)
    w = np.minimum(w, 0.5)
    amb = np.abs(d.y - 0.5) < 0.25
    w = w * np.where(amb, 0.3, 1)
    bad = d.oracle < 0.8
    w = w * np.where(bad[d.page], 0, 1)
    return w * np.where(d.src == "wcxb_dev", 1, WMBW)[d.page]


def fit(X, y, w, n, depth=DEPTH, lr=None, seed=1):
    m = CatBoostClassifier(
        iterations=n,
        depth=depth,
        learning_rate=lr or max(0.08, min(0.2, 22 / n)),
        l2_leaf_reg=6,
        border_count=48,
        thread_count=TH,
        random_seed=seed,
        verbose=0,
        bootstrap_type="Bernoulli",
        subsample=0.5,
        rsm=0.5,
        score_function="L2",
        leaf_estimation_iterations=1,
        allow_writing_files=False,
    )
    k = w > 0
    q = Pool(X[k], (y[k] >= 0.5).astype(int), weight=w[k] / w[k].mean())
    q.quantize(border_count=48, feature_border_type="GreedyLogSum")
    m.fit(q)
    return m


def choose(p, n):
    """expected-F1 optimal prefix"""
    o = np.argsort(-p, kind="stable")
    pn = p[o] * n[o]
    tot = pn.sum()
    f = 2 * np.cumsum(pn) / (np.cumsum(n[o]) + tot + 1e-9)
    k = np.argmax(f) + 1
    s = np.zeros(len(p), bool)
    s[o[:k]] = True
    return s


def evalp(d, pages, P, show=True):
    sys.path.insert(0, "train")
    from label import f1, tok

    B = {}
    for p in pages:
        B[p] = None
    need = defaultdict(dict)
    for p in pages:
        need[d.files[p]] = p
    R = {}
    for k in range(4):
        for l, f in zip(open(f"data/train/wcxb_dev.{k}.tok"), open(f"data/train/wcxb_dev.{k}.list")):
            p = need.get(f.rstrip("\n"))
            if p is None:
                continue
            q = P[d.off[p] : d.off[p + 1]]
            bl = json.loads(l)
            G = tok(d.G[p])
            r = []
            for s in (choose(q, d.n[d.off[p] : d.off[p + 1]]) if len(q) else [], q >= 0.5):
                r.append(f1([t for b, x in zip(bl, s) if x for t in tok(b["t"])], G))
            R[p] = r
    a = np.array([R[p] for p in pages])
    ty = d.type[pages]
    if show:
        log(
            "  F1 expected-F1 cut {:.4f} | fixed .5 {:.4f} |".format(*tuple(a.mean(0))),
            {t: round(float(a[ty == t, 0].mean()), 3) for t in sorted(set(ty))},
        )
    return a


def main():
    tag = sys.argv[1]
    d = load()
    w = weights(d)
    log("rows", len(d.y), "pages", len(d.ids))
    # folds by domain
    import hashlib

    fold = np.array([int(hashlib.md5(x.encode()).hexdigest(), 16) % K for x in d.dom])
    al = np.arange(len(d.ids))
    wc = d.src == "wcxb_dev"
    nz = np.diff(d.off) > 0
    nz &= (wc | (np.random.default_rng(5).random(len(wc)) < SUB)) & ((d.oracle >= 0.8) | wc)
    # stage 1: K-fold; each row's features use a lexicon without its fold
    lex = [lexicon(d, al[fold != k]) for k in range(K)]
    log("lexicons", [len(x) for x in lex])
    X1 = [feats(d, al[(fold == k) & nz], pack(lex[k]), f"{tag}l{k}") for k in range(K)]
    rw = [rows(d, al[(fold == k) & nz]) for k in range(K)]
    log("features", X1[0].shape)
    s1 = []
    P1 = np.zeros(len(d.y))
    for k in range(K):
        o = [j for j in range(K) if j != k]
        r = np.concatenate([rw[j] for j in o])
        m = fit(np.concatenate([X1[j] for j in o]), d.y[r], w[r], T1)
        s1.append(m)
        P1[rw[k]] = m.predict_proba(X1[k])[:, 1]
        log(" s1 fold", k)
    log("stage1")
    wp = al[wc & nz]
    evalp(d, wp, P1)
    X2 = [feats(d, al[(fold == k) & nz], pack(lex[k], pack_forest(s1[k])), f"{tag}s{k}") for k in range(K)]
    del X1
    P2 = np.zeros(len(d.y))
    if "--nocv" not in sys.argv:
        for k in range(K):
            o = [j for j in range(K) if j != k]
            r = np.concatenate([rw[j] for j in o])
            m = fit(np.concatenate([X2[j] for j in o]), d.y[r], w[r], T2)
            P2[rw[k]] = m.predict_proba(X2[k])[:, 1]
            log(" s2 fold", k)
        log("stage2 CV")
        a = evalp(d, wp, P2)
        np.savez(f"data/train/{tag}.cv.npz", p=P2, f=a, pages=wp)
        names = subprocess.run(
            [
                "target/release/dump",
                "feats",
                "data/train/wcxb_dev.0.list",
                "/dev/null",
                f"data/train/{tag}s0.bin",
                "names",
            ],
            capture_output=True,
            text=True,
        ).stdout.split()
        im = m.get_feature_importance()
        log("top", [(names[i], round(im[i], 1)) for i in np.argsort(-im)[:30]])
        log("useless", [names[i] for i in np.argsort(im)[:25]])
    if "--final" in sys.argv:
        L = lexicon(d, al)
        Xa = np.concatenate(X2)
        ra = np.concatenate(rw)
        f2 = pack_forest(fit(Xa, d.y[ra], w[ra], T2))
        n1 = Xa.shape[1] - NS(Xa)
        f1_ = pack_forest(fit(Xa[:, :n1], d.y[ra], w[ra], T1))
        b = pack(L, f1_, f2)
        open(f"crates/pagemarrow/model/{tag}.bin", "wb").write(b)
        log("model bytes", len(b))


def NS(X):
    return 34


if __name__ == "__main__":
    main()
