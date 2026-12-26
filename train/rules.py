"""Decision-rule experiments on cross-validated predictions (WCXB dev)."""

import json
import sys

import numpy as np

sys.path.insert(0, "train")
A = sys.argv[1:]
sys.argv = ["x"]
from collections import Counter

from label import tok

from train import choose, load

d = load()
z = np.load(f"data/train/{A[0]}.cv.npz")
P = z["p"]
pages = z["pages"]
ST = {}
BL = {}
for k in range(4):
    raw = np.fromfile(f"data/train/wcxb_dev.{k}.st", "u4")
    i = 0
    for l, q in zip(open(f"data/train/wcxb_dev.{k}.tok"), open(f"data/train/wcxb_dev.{k}.list")):
        n = int(raw[i])
        ST[q.rstrip("\n")] = raw[i + 1 : i + 1 + n * 18].reshape(n, 18)
        i += 1 + n * 18
        BL[q.rstrip("\n")] = l
S = []
for p in pages:
    f = d.files[p]
    a, b = d.off[p], d.off[p + 1]
    bl = [Counter(tok(x["t"])) for x in json.loads(BL[f])]
    S.append((bl, Counter(tok(d.G[p])), P[a:b], d.n[a:b].astype(float), ST[f], d.y[a:b] >= 0.5))
ty = d.type[pages]


def score(rule):
    r = []
    for bl, G, p, n, st, y in S:
        s = rule(p, n, st, y)
        c = Counter()
        for b, x in zip(bl, s):
            if x:
                c.update(b)
        a, g = sum(c.values()), sum(G.values())
        o = sum((c & G).values())
        r.append(float(not a) if not g else 2 * o / (a + g) if a else 0)
    return np.array(r)


def lg(p):
    return np.log(np.clip(p, 1e-4, 1 - 1e-4) / (1 - np.clip(p, 1e-4, 1 - 1e-4)))


def sg(x):
    return 1 / (1 + np.exp(-x))


def peers(p, n, st, col=2, a=0.5, mn=3):
    u, iv, c = np.unique(st[:, col], return_inverse=True, return_counts=True)
    w = np.sqrt(n + 1)
    m = np.bincount(iv, lg(p) * w) / np.bincount(iv, w)
    t = np.where(c[iv] >= mn, a, 0)
    return sg((1 - t) * lg(p) + t * m[iv])


def fill(p, n, s, st, th=0.8, pre=False, floor=0.15):
    cw = np.r_[0, np.cumsum(n * s)]
    tw = np.r_[0, np.cumsum(n)]
    s = s.copy()
    for i in np.where(~s & (p > floor))[0]:
        if pre and not st[i, 4]:
            continue
        for k in range(4):
            a, b = st[i, 6 + 2 * k], st[i, 7 + 2 * k]
            if tw[b] - tw[a] < 60:
                continue
            if cw[b] - cw[a] >= th * (tw[b] - tw[a]) and s[a:i].any() and s[i:b].any():
                s[i] = True
            break
    return s


def maj(p, n, st, y):  # ceiling for any rule that treats identical siblings alike
    u, iv = np.unique(st[:, 2], return_inverse=True)
    m = np.bincount(iv, n * y) / np.maximum(1e-9, np.bincount(iv, n))
    return m[iv] >= 0.5


if __name__ == "__main__":
    base = score(lambda p, n, st, y: choose(p, n))
    T = sorted(set(ty))
    print(f"{'base':16}{base.mean():.4f}         ", {t[:4]: round(base[ty == t].mean(), 3) for t in T})
    R = (
        [("siblings-ceil", maj)]
        + [(f"path a={a}", lambda p, n, st, y, a=a: choose(peers(p, n, st, 2, a), n)) for a in (0.3, 0.6, 1)]
        + [("sig .6", lambda p, n, st, y: choose(peers(p, n, st, 3, 0.6), n))]
        + [(f"fillpre {t}", lambda p, n, st, y, t=t: fill(p, n, choose(p, n), st, t, True, 0.05)) for t in (0.6, 0.8)]
        + [(f"fill {t}", lambda p, n, st, y, t=t: fill(p, n, choose(p, n), st, t)) for t in (0.7, 0.85, 0.93)]
    )
    for nm, r in R:
        x = score(r)
        e = x - base
        print(
            f"{nm:16}{x.mean():.4f} {e.mean():+.4f} ±{e.std() / len(e) ** 0.5:.4f}",
            {t[:4]: round(x[ty == t].mean(), 3) for t in T},
            flush=True,
        )
