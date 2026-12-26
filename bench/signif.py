"""Paired bootstrap of page-level F1 differences: ours vs each engine."""

import random
import sys
from concurrent.futures import ProcessPoolExecutor

from score import one


def main():
    c = sys.argv[1]
    E = sys.argv[2:]
    with ProcessPoolExecutor(2) as ex:
        R = dict(ex.map(one, [(e, c) for e in ["ours"] + E]))
    import statistics as st

    random.seed(1)
    o = [r["f"] for r in R["ours"]]
    n = len(o)
    for e in E:
        d = [a - r["f"] for a, r in zip(o, R[e])]
        b = sorted(st.fmean(random.choices(d, k=n)) for _ in range(2000))
        print(
            f"{c:11} ours - {e:21} {st.fmean(d):+.4f}  95% CI [{b[50]:+.4f}, {b[1949]:+.4f}]  wins/losses {sum(x > 0.005 for x in d)}/{sum(x < -0.005 for x in d)}"
        )


if __name__ == "__main__":
    main()
