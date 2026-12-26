from rules import *


def B(p, n, st):
    return choose(peers(p, n, st, 2, 0.6), n)


def table(st, i):
    return st[i, 1] in TD


def isl(p, n, s, st, which, th=0.6, floor=0.05):
    s = s.copy()
    cw = np.r_[0, np.cumsum(n * s)]
    tw = np.r_[0, np.cumsum(n)]
    for i in np.where(~s & (p > floor) & which(st))[0]:
        for k in range(6):
            a, b = st[i, 6 + 2 * k], st[i, 7 + 2 * k]
            if tw[b] - tw[a] < 60:
                continue
            o = which(st[a:b])
            ow = (n[a:b] * (~s[a:b]) * o).sum()  # other islands do not count against it
            if cw[b] - cw[a] >= th * (tw[b] - tw[a] - ow) and s[a:i].any() and s[i:b].any():
                s[i] = True
            elif tw[b] - tw[a] - ow < 60:
                continue
            break
    return s


def orphan(n, s, st):
    s = s.copy()
    L = st[:, 5]
    if n[s & (L > 0)].sum() > 0.1 * n[s].sum():
        return s
    for i in np.where(s & (L > 0))[0][::-1]:
        j = i + 1
        while j < len(s) and not s[j]:
            j += 1
        if n[i + 1 : j].sum() > 0 and (
            j == len(s) or (L[j] > 0 and L[j] < L[i]) or (L[j] == L[i] and (s & (L == L[i])).sum() <= 3)
        ):
            s[i] = False
    return s


def headfill(p, n, s, st, floor=0.1, gap=1):
    s = s.copy()
    L = st[:, 5]
    for i in np.where(~s & (L > 1) & (p > floor))[0][::-1]:
        if i + 1 < len(s) and s[i + 1 : i + 1 + gap].any() and s[:i].any():
            if L[i + 1] == 0 or L[i + 1] > L[i]:
                s[i] = True
    return s


def pre(st):
    return st[:, 4] > 0


def cells(st):
    return np.isin(st[:, 1], TD)


if __name__ == "__main__":
    c = Counter()
    for s in S:
        c.update(zip(s[4][:, 1].tolist(), (s[4][:, 5] > 0).tolist()))
    print("tag ids", c.most_common(14))
    TD = [int(x) for x in A[1].split(",")] if len(A) > 1 else []
    b = score(lambda p, n, st, y: B(p, n, st))
    T = sorted(set(ty))
    print("peers", b.mean().round(4))
    R = [
        ("pre", lambda p, n, st, y: isl(p, n, B(p, n, st), st, pre)),
        ("orphan", lambda p, n, st, y: orphan(n, B(p, n, st), st)),
    ] + [(f"head {f}", lambda p, n, st, y, f=f: headfill(p, n, B(p, n, st), st, f)) for f in (0.05, 0.15, 0.25)]
    if TD:
        R += [
            ("cells", lambda p, n, st, y: isl(p, n, B(p, n, st), st, cells)),
            (
                "all",
                lambda p, n, st, y: headfill(
                    p, n, orphan(n, isl(p, n, B(p, n, st), st, lambda x: pre(x) | cells(x)), st), st, 0.05
                ),
            ),
        ]
    for nm, r in R:
        x = score(r)
        e = x - b
        print(
            f"{nm:10}{x.mean():.4f} {e.mean():+.4f} ±{e.std() / len(e) ** 0.5:.4f}",
            {t[:4]: float(round((x - b)[ty == t].mean(), 4)) for t in T},
            flush=True,
        )
