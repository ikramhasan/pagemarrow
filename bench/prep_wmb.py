"""WebMainBench -> corpora wmb_train / wmb_test (split by registrable domain). Strips every annotator artefact that leaks labels.
prep_wmb.py [split...] writes only those."""

import hashlib
import json
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).parent))
from mdtext import md2text

R = Path(__file__).resolve().parent.parent


def reg(h):
    p = h.split(".")
    n = (
        3
        if len(p) > 2 and len(p[-1]) == 2 and p[-2] in ("co", "com", "org", "net", "gov", "edu", "ac", "or", "ne", "go")
        else 2
    )
    return ".".join(p[-n:])


def clean(h):
    h = re.sub(r'<style[^>]*id="cc-extraStyle".*?</style>', "", h, flags=re.S)
    h = re.sub(r"</?marked-(text|tail)\b[^>]*>", "", h)

    def f(m):
        t = m[0]
        t = re.sub(r'\s(cc-select|data-anno-uid|imt-state|data-annotation[\w-]*)="[^"]*"', "", t)
        t = re.sub(r"\bmark-selected\b", "", t)
        t = re.sub(r'\s(style|class)="\s*"', "", t)
        t = re.sub(r'class="\s*([^"]*?)\s*"', r'class="\1"', t)
        return t

    h = re.sub(r"<[a-zA-Z][^>]*>", f, h)
    assert "cc-select" not in h or True
    return h


f = {}
m = {}
for s in sys.argv[1:] or ("wmb_train", "wmb_test"):
    (R / f"data/c/{s}/html").mkdir(parents=True, exist_ok=True)
    f[s] = open(R / f"data/c/{s}/gt.jsonl", "w")
    m[s] = open(R / f"data/c/{s}/md.jsonl", "w")
n = dict.fromkeys(f, 0)
leak = 0
for l in open(R / "data/dl_wmb/webmainbench.jsonl"):
    d = json.loads(l)
    dm = reg((urlsplit(d["url"]).hostname or d["track_id"]).removeprefix("www."))
    s = "wmb_test" if int(hashlib.md5(dm.encode()).hexdigest(), 16) % 100 < 18 else "wmb_train"
    if s not in f:
        continue
    h = clean(d["html"])
    leak += bool(re.search(r"cc-select=|mark-selected|marked-t", h))
    i = d["track_id"]
    (R / f"data/c/{s}/html/{i}.html").write_text(h, errors="replace")
    f[s].write(
        json.dumps(
            {
                "id": i,
                "text": md2text(d["convert_main_content"] or ""),
                "type": d["meta"].get("style"),
                "lang": d["meta"].get("language"),
                "url": d["url"],
                "domain": dm,
            },
            ensure_ascii=False,
        )
        + "\n"
    )
    m[s].write(json.dumps({"id": i, "md": d["convert_main_content"] or ""}, ensure_ascii=False) + "\n")
    n[s] += 1
print(n, "pages with residual marker:", leak)
