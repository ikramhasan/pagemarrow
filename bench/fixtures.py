"""Structure benchmark on defuddle's 250 expected-Markdown fixtures (MIT). Element-level F1 for headings, links, images, code, tables, list items, footnotes, math + text F1.
NOTE: expectations were authored by the defuddle project, so defuddle itself scores near its ceiling here."""

import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

from mdtext import md2text
from score import prf, tok

R = Path(__file__).resolve().parent.parent


def sq(s):
    return " ".join(re.findall(r"\w+", md2text(s).lower()))


from urllib.parse import unquote


def nu(u):
    return unquote(re.sub(r"^https?://[^/]+", "", u.replace("\\", "").split("?")[0])).rstrip(
        "/"
    )  # path only: fixtures assume a synthetic host


def tx(x):  # equivalent TeX: whitespace, x^{2} = x^2, \left( = (
    x = "".join(re.sub(r"\\(left|right|displaystyle)(?![a-z])", "", x).split())
    return re.sub(r"([_^])\{(.|\\[a-zA-Z]+)\}", r"\1\2", x)


def h1s(i):  # tools differ on whether to repeat the page title, so it is ignored on both sides
    s = open(R / f"data/c/fixtures/html/{i}.html", errors="replace").read()
    from html import unescape

    return {
        sq(unescape(re.sub(r"<[^>]+>", "", x)))
        for x in re.findall(r"<h1[^>]*>(.*?)</h1>", s, flags=re.S)[:1]
        + re.findall(r"<title[^>]*>(.*?)</title>", s, flags=re.S)[:1]
    }


def els(m):
    o = defaultdict(list)
    code = re.findall(r"^[ >]*(`{3,}|~{3,})([^\n`]*)\n(.*?)^[ >]*\1[ ]*$", m, flags=re.S | re.M)
    for f, l, b in code:
        o["code"].append("".join(b.split()))
    for f, l, b in code:
        if l.strip():
            o["lang"].append((l.strip().split()[0].lower(), "".join(b.split())[:40]))
    x = re.sub(r"^[ >]*(`{3,}|~{3,})([^\n`]*)\n(.*?)^[ >]*\1[ ]*$", "", m, flags=re.S | re.M)
    for h in re.findall(r"^[ >]*(#{1,6}) +(.+?)\s*$", x, flags=re.M):
        o["heading"].append(sq(re.sub(r"\\(.)", r"\1", h[1])))  # text only: defuddle demotes h1 to h2 by convention
    for a in re.findall(r'!\[[^\]]*\]\((\S+?)(?: "[^"]*")?\)', x):
        o["image"].append(nu(a))
    for _t, u in re.findall(r'(?<!!)\[((?:[^\[\]]|!\[[^\]]*\]\([^)]*\))+)\]\((\S+?)(?: "[^"]*")?(?<!\\)\)', x):
        o["link"].append(nu(u) or u.lower().rstrip("/"))
    for r in re.findall(r"^[ >]*\|(.+)\|\s*$", x, flags=re.M):
        if not re.fullmatch(r"[\s|:-]+", r):
            o["tablerow"].append(sq(r))
    for l in re.findall(r"^[ >]*(?:[-*+]|\d+[.)]) +(.+)$", x, flags=re.M):
        o["listitem"].append(sq(l)[:80])
    for f in re.findall(r"\[\^([^\]]+)\]", x):
        o["footnote"].append(f)
    x = re.sub(r"\]\([^)\s]*\)", "](u)", x)  # a $ inside a URL is not maths
    for f in re.findall(r"\$\$(.+?)\$\$|(?<!\$)\$([^$\n]+)\$(?!\$)", x, flags=re.S):
        o["math"].append(tx(f[0] or f[1]))
    return o


def main():
    G = [json.loads(l) for l in open(R / "data/c/fixtures/gt.jsonl")]
    E = [a for a in (sys.argv[1 : sys.argv.index("--miss")] if "--miss" in sys.argv else sys.argv[1:]) if a[0] != "-"]
    K = ["heading", "link", "image", "code", "lang", "tablerow", "listitem", "footnote", "math"]
    print(f"{'engine':22}{'text':>8}" + "".join(f"{k:>10}" for k in K) + f"{'mean':>8}")
    for e in E:
        P = {json.loads(l)["id"]: json.loads(l) for l in open(R / f"results/fixtures/{e}.jsonl")}
        agg = defaultdict(lambda: [0, 0, 0])
        tf = []
        W = []
        for g in G:
            m = P[g["id"]].get("md") or P[g["id"]].get("text") or ""
            tf.append(prf(tok(md2text(m)), tok(md2text(g["text"])))[2])
            a, b = els(m), els(g["text"])
            hs = h1s(g["id"])
            a["heading"], b["heading"] = [[x for x in q["heading"] if x not in hs] for q in (a, b)]
            W.append((tf[-1], g["id"]))
            if "--miss" in sys.argv:
                for k in sys.argv[sys.argv.index("--miss") + 1 :]:
                    x, y = Counter(a[k]), Counter(b[k])
                    q = [(str(v)[:90]) for v in (y - x)]
                    r = [(str(v)[:90]) for v in (x - y)]
                    if q or r:
                        print(k, g["id"], "MISS", q[:3], "EXTRA", r[:3])
            for k in K:
                x, y = Counter(a[k]), Counter(b[k])
                z = agg[k]
                z[0] += sum((x & y).values())
                z[1] += sum(x.values())
                z[2] += sum(y.values())
        s = {k: 2 * z[0] / max(1, z[1] + z[2]) for k, z in agg.items()}
        print(
            f"{e:22}{sum(tf) / len(tf):8.3f}" + "".join(f"{s[k]:10.3f}" for k in K) + f"{sum(s.values()) / len(s):8.3f}"
        )
        if "--worst" in sys.argv:
            print(sorted(W)[:40])


if __name__ == "__main__":
    main()
