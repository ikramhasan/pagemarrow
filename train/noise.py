"""How consistent are WCXB dev labels? (1) same-site transfer: label a page with its sibling page's own ground truth. (2) cut-off or empty ground truth."""

import sys

A = sys.argv[1:]
sys.path.insert(0, "train")
from collections import defaultdict

import numpy as np

sys.argv = ["x", A[0] if A else "base"]
from rules import *


def f1w(n, s, y):
    return 2 * n[s & y].sum() / max(1e-9, n[s].sum() + n[y].sum()) if n[y].sum() or n[s].sum() else 1.0


by = defaultdict(list)
for i, p in enumerate(pages):
    by[d.dom[p]].append(i)
R = defaultdict(list)
for _dm, ix in by.items():
    for i in ix:
        for j in ix:
            if i == j or ty[i] != ty[j]:
                continue
            _, _, p, n, st, y = S[i]
            _, _, _, m, su, yy = S[j]
            if n[y].sum() < 30 or m[yy].sum() < 30:
                continue
            u, iv = np.unique(su[:, 2], return_inverse=True)
            fr = dict(zip(u, np.bincount(iv, m * yy) / np.maximum(1e-9, np.bincount(iv, m))))
            sh = np.array([x in fr for x in st[:, 2]])
            if n[sh].sum() < 0.7 * n.sum():
                continue  # same template
            t = np.array([fr.get(x, 0) >= 0.5 for x in st[:, 2]])
            R[ty[i]].append((f1w(n[sh], t[sh], y[sh]), f1w(n[sh], choose(p, n)[sh], y[sh]), i))
print(
    "same-site label transfer (template-matched pairs): what a parser that knew the site-specific answer would score, vs ours"
)
for t, v in sorted(R.items()):
    v = np.array(v)
    print(
        f"  {t:14} pairs {len(v):4} pages {len(set(v[:, 2])):3}  sibling-label {v[:, 0].mean():.3f}  ours {v[:, 1].mean():.3f}"
    )
cut = np.zeros(len(pages))
emp = np.zeros(len(pages), bool)
MASK = []
for i, (_bl, G, p, n, st, y) in enumerate(S):
    m = np.zeros(len(n), bool)
    if not G:
        emp[i] = n[p > 0.5].sum() > 40
        m[:] = True
    elif y.any():
        k = np.where(y)[0]
        good = set(st[y & (n >= 8), 2])
        tail = np.arange(len(n)) > k[-1]
        head = np.arange(len(n)) < k[0]
        same = np.array([x in good for x in st[:, 2]])
        c = (tail | head) & same & (p > 0.8) & (n >= 8)
        w = n[c].sum()
        if w > 0.2 * n[y].sum() and w > 100:
            cut[i] = w / n[y].sum()
            m = (tail if n[c & tail].sum() > n[c & head].sum() else head) & (p > 0.3)
        # wrong page: almost nothing we are sure of is labelled
    MASK.append(m)
print(
    "labels that stop part-way (same template continues, >20% more text):",
    {t: f"{(cut[ty == t] > 0).sum()}/{(ty == t).sum()}" for t in sorted(set(ty))},
)
print("empty label on a page with text:", {t: int(emp[ty == t].sum()) for t in sorted(set(ty))})
bad = (cut > 0) | emp
b = score(lambda p, n, st, y: choose(p, n))
print(
    "F1 all",
    b.mean().round(4),
    "on pages with intact labels",
    b[~bad].mean().round(4),
    {t: (b[(ty == t)].mean().round(3), b[(ty == t) & ~bad].mean().round(3)) for t in sorted(set(ty))},
)
np.savez(
    "data/train/noise.npz",
    pages=pages,
    bad=bad,
    mask=np.concatenate(MASK),
    off=np.r_[0, np.cumsum([len(m) for m in MASK])],
)
print("masked rows", int(sum(m.sum() for m in MASK)))
print(
    [
        d.ids[pages[i]] + " " + d.files[pages[i]].split("\t")[1][:60] + f" {cut[i]:.2f}"
        for i in np.where(cut > 0)[0][:40]
    ]
)
