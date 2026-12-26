"""Where F1 is lost per page type on WCXB dev, from cross-validated predictions. why.py <cv name> [type n seed [min_loss]]"""

import json
import sys

import numpy as np

sys.path.insert(0, "train")
A = sys.argv[1:]
sys.argv = ["x"]

from train import choose, load

d = load()
z = np.load(f"data/train/{A[0]}.cv.npz")
P = z["p"]
pages = z["pages"]
F = z["f"][:, 0]
T = {}
for k in range(4):
    for l, q in zip(open(f"data/train/wcxb_dev.{k}.tok"), open(f"data/train/wcxb_dev.{k}.list")):
        T[q.rstrip("\n")] = l


def pg(p):
    a, b = d.off[p], d.off[p + 1]
    n = d.n[a:b]
    s = choose(P[a:b], n)
    y = d.y[a:b] >= 0.5
    return a, b, n, s, y


rows = []
for p, f in zip(pages, F):
    a, b, n, s, y = pg(p)
    q = P[a:b]

    def e(s):
        return 2 * (q * n * s).sum() / max(1e-9, (n * s).sum() + (q * n).sum())

    allF = 2 * n[y].sum() / max(1, n.sum() + n[y].sum())
    rows.append(
        (
            d.type[p],
            f,
            d.oracle[p],
            n[s & ~y].sum() / max(1, n[s].sum()),
            n[y & ~s].sum() / max(1, n[y].sum()),
            e(s),
            n[y].sum(),
            allF,
        )
    )
if len(A) == 1:
    print("type          n   F1   oracle  extra% missed%  selfest  <.5   gt-words(med)  keep-everything")
    ty = np.array([r[0] for r in rows])
    R = np.array([r[1:] for r in rows], float)
    for t in sorted(set(ty)):
        m = ty == t
        r = R[m]
        print(
            f"{t:14}{m.sum():4} {r[:, 0].mean():.3f} {r[:, 1].mean():.3f} {r[:, 2].mean():.3f} {r[:, 3].mean():.3f} {r[:, 4].mean():.3f} {(r[:, 0] < 0.5).mean():.3f} {np.median(r[:, 5]):7.0f} {r[:, 6].mean():.3f}"
        )
else:
    r = np.random.default_rng(int(A[3]))
    mn = float(A[4]) if len(A) > 4 else 0.15
    w = [(p, f) for p, f in zip(pages, F) if d.type[p] == A[1] and 1 - f > mn]
    print(len(w), "pages with loss >", mn)
    for i in r.choice(len(w), min(len(w), int(A[2])), replace=False):
        p, f = w[i]
        a, b, n, s, y = pg(p)
        bl = json.loads(T[d.files[p]])
        print(
            f"\n### {d.ids[p]} {d.files[p].split(chr(9))[1][:90]} F1={f:.2f} oracle={d.oracle[p]:.2f} right={n[s & y].sum()} extra={n[s & ~y].sum()} missed={n[~s & y].sum()}"
        )
        print("   GT:", " ".join(d.G[p].split())[:260])
        for nm, m in (("+EXTRA", s & ~y), ("-MISS", ~s & y)):
            ix = [i for i in np.where(m)[0] if n[i]]
            ix = sorted(sorted(ix, key=lambda i: -n[i])[:7])
            [print("  ", nm, i, n[i], f"{P[a + i]:.2f}", repr(" ".join(bl[i]["t"].split())[:110])) for i in ix]
