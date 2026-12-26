"""Normalise corpora to data/c/<name>/{html/<id>.html,gt.jsonl}. usage: prepare.py name..."""

import gzip
import json
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

R = Path(__file__).resolve().parent.parent
V = R / "vendor"
C = R / "data/c"


def dom(u):
    return (urlsplit(u or "").hostname or "").removeprefix("www.")


def w(name, rows):
    d = C / name
    (d / "html").mkdir(parents=True, exist_ok=True)
    n = 0
    with open(d / "gt.jsonl", "w") as f:
        for i, html, gt in rows:
            (d / "html" / f"{i}.html").write_bytes(html if isinstance(html, bytes) else html.encode("utf-8", "replace"))
            f.write(json.dumps({"id": i, **gt}, ensure_ascii=False) + "\n")
            n += 1
    print(name, n)


def wcxb(split):
    b = V / "Murrough-Foley_web-content-extraction-benchmark" / split
    for p in sorted((b / "ground-truth").glob("*.json")):
        d = json.loads(p.read_text())
        g = d["ground_truth"]
        t = (d.get("_internal") or {}).get("page_type") or {}
        t = t.get("primary", "article") if isinstance(t, dict) else t
        yield (
            p.stem,
            gzip.decompress((b / "html" / f"{p.stem}.html.gz").read_bytes()),
            dict(
                text=g.get("main_content") or "",
                type="collection" if t == "category" else t,
                url=d.get("url") or "",
                domain=dom(d.get("url")),
                title=g.get("title"),
                author=g.get("author"),
                date=g.get("publish_date"),
                **{"with": g.get("with") or [], "without": g.get("without") or []},
            ),
        )


def sh():
    b = V / "scrapinghub_article-extraction-benchmark"
    for k, g in json.loads((b / "ground-truth.json").read_text()).items():
        yield (
            k,
            gzip.decompress((b / "html" / f"{k}.html.gz").read_bytes()),
            dict(text=g["articleBody"], type="article", url=g.get("url", ""), domain=dom(g.get("url", ""))),
        )


def fixtures():
    b = V / "kepano_defuddle/tests"
    for p in sorted((b / "fixtures").glob("*.html")):
        e = b / "expected" / f"{p.stem}.md"
        if e.exists():
            t = e.read_text()
            t = re.sub(r"^```json\n.*?\n```\n+", "", t, flags=re.S)
            m = re.match(r"<!-- (\{.*?\}) -->", p.read_text(errors="replace"))
            u = json.loads(m[1]).get("url", "") if m else ""
            yield p.stem.replace("/", "_"), p.read_bytes(), dict(text=t, type="fixture", url=u, domain=dom(u), md=True)


def wceb():
    b = R / "data/dl_wceb/combined"
    for tj in sorted((b / "ground-truth").glob("*.json*")):
        for line in filter(None, tj.read_text().split("\n")):
            g = json.loads(line)
            i = g["page_id"]
            h = b / "html" / tj.stem / f"{i}.html"
            if h.exists():
                yield (
                    f"{tj.stem}__{i}",
                    h.read_bytes(),
                    dict(text=g["plaintext"], type=tj.stem, url=g.get("url") or "", domain=dom(g.get("url"))),
                )


S = dict(wcxb_dev=lambda: wcxb("dev"), wcxb_test=lambda: wcxb("test"), scrapinghub=sh, fixtures=fixtures, wceb=wceb)
for n in sys.argv[1:]:
    w(n, S[n]())
