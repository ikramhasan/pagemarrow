import json
import re
import sys

import pagemarrow

c = sys.argv[1]
G = [json.loads(l) for l in open(f"data/c/{c}/gt.jsonl")]


def n(s):
    return re.sub(r"\W+", " ", (s or "").lower()).strip()


T = [[0, 0] for _ in "tad"]
for g in G:
    m = pagemarrow.extract(open(f"data/c/{c}/html/{g['id']}.html", "rb").read(), g["url"] or None, format="text")
    for k, (v, ok) in enumerate(
        [
            (g["title"], n(m.title) == n(g["title"])),
            (g["author"], n(m.author) != "" and (n(g["author"]) in n(m.author) or n(m.author) in n(g["author"]))),
            (g["date"], (m.published or "")[:10] == (g["date"] or "")[:10]),
        ]
    ):
        if v:
            T[k][0] += ok
            T[k][1] += 1
print(c, {k: f"{a / b:.3f} ({b})" for k, (a, b) in zip(["title", "author", "date"], T)})
