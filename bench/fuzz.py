"""Robustness: mutations, truncations and pathological inputs. Each case has a time budget; a panic, crash or invalid output fails."""

import glob
import random
import re
import sys
import time

import pagemarrow

random.seed(7)
files = sorted(glob.glob("data/c/fixtures/html/*.html")) + sorted(glob.glob("data/c/wcxb_dev/html/*.html"))[::60]
bad = []
n = 0
worst = (0, "")
t_end = time.time() + float(sys.argv[1])


def go(name, x, budget=2.0):
    global n, worst
    for f in ("markdown", "html", "text"):
        t = time.perf_counter()
        try:
            r = pagemarrow.extract(x, "https://e.com/a/b", format=f)
            r.content.encode("utf-8")
        except BaseException as e:
            bad.append((name, f, type(e).__name__, str(e)[:150]))
            continue
        dt = time.perf_counter() - t
        n += 1
        worst = max(worst, (dt, name))
        if dt > budget:
            bad.append((name, f, "slow", round(dt, 2)))
        if f == "html" and re.search(
            r'<script|(?:href|src)="\s*(?:javascript|data|vbscript):|<[a-z][^>]*\son\w+="',
            re.sub(r">[^<]*<", "><", r.content),
            re.I,
        ):
            bad.append((name, "unsafe html"))


N = 200000
P = {
    "empty": "",
    "ws": "   \n",
    "lt": "<" * N,
    "div": "<div>" * N,
    "closediv": "</div>" * N,
    "nestspan": "<span>" * N + "x",
    "b-p": "<b><p>" * 50000 + "text",
    "misnest": "<div>" * 3000 + "</span>" * N,
    "table": "<table><tr><td>" * 30000 + "x",
    "li": "<ul><li>" * 50000 + "x",
    "blockquote": "<blockquote>" * 50000 + "hello world",
    "attrs": "<div " + " ".join(f'a{i}="v"' for i in range(100000)) + ">x</div>",
    "unclosedattr": '<a href="' + "x" * N,
    "comment": "<!--" * N,
    "svg": "<svg>" * 50000,
    "svg2": "<svg><svg/>" * 50000,
    "amp": "&" * N,
    "ent": "&amp" * N,
    "num": "&#x110000;&#0;&#xD800;" * 1000,
    "bigp": "<p>" + "word " * 400000 + "</p>",
    "manyp": "<p>word here, there. </p>" * 60000,
    "links": '<a href="#fn1">[1]</a>' * 60000,
    "sups": "<p>a<sup>1</sup></p>" * 30000,
    "nul": "\0<p>a\0b</p>",
    "rtl": "<p>" + "مرحبا بالعالم " * 2000 + "</p>",
    "cjk": "<p>" + "你好世界，这是测试。" * 3000 + "</p>",
    "emoji": "<p>" + "👩‍👩‍👧‍👦 " * 3000 + "</p>",
    "colspan": "<table><tr><th colspan=999999999 rowspan=99999999>a</th></tr>"
    + "<tr><td>b<td>c</tr>" * 500
    + "</table>",
    "script": "<script>" + "<" * N,
    "xss": '<article><p>hello there my friend, this is an article with enough words to keep.</p><a href="javascript:alert(1)">x</a><a href=" jAvascript&colon;alert(1)">y</a><img src=x onerror=alert(1)><a href=\'https://a.com/"onmouseover="alert(1)\'>z</a></article>'
    * 3,
    "code": "<pre>" + "`" * 5000 + "</pre>",
    "ol": "<ol start=-9223372036854775808><li>a</ol><ol start=99999999999999999999><li>b</ol>",
    "maxstart": "<ol start=9223372036854775807><li>aaa<li>bbb</ol>",
    "math": "<math>" + "<mrow>" * 50000,
}
for k, v in P.items():
    go("P:" + k, v)
go("P:bytes", bytes(range(256)) * 2000)
go("P:utf16", "<p>héllo wörld</p>".encode("utf-16"))
go("P:latin1", "<meta charset=iso-8859-1><p>caf\xe9 au lait, s\xe2ns sucre.</p>".encode("latin-1"))
while time.time() < t_end:
    f = random.choice(files)
    b = bytearray(open(f, "rb").read()[:400000])
    k = random.random()
    if k < 0.3:
        b = b[: random.randrange(1, len(b) + 1)]
    elif k < 0.6:
        for _ in range(random.randrange(1, 60)):
            b[random.randrange(len(b))] = random.choice(b"<>/=\"' &;-!\x00\xffa1")
    elif k < 0.85:
        for _ in range(8):
            i = random.randrange(len(b))
            j = min(len(b), i + random.randrange(1, 3000))
            o = random.randrange(len(b))
            b[o:o] = b[i:j]
    else:
        t = re.split(rb"(?=<)", bytes(b))
        random.shuffle(t)
        b = bytearray(b"".join(t[:20000]))
    m = len(bad)
    go("F:" + f.split("/")[-1], bytes(b))
    if len(bad) > m:
        open(f".tmp/crash{len(bad)}.html", "wb").write(b)
print("cases", n, "failures", len(bad), "slowest", worst)
[print(x) for x in bad[:25]]
