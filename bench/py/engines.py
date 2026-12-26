import io
import json
import logging
import sys
import time

logging.disable(logging.CRITICAL)
out = sys.stdout
sys.stdout = sys.stderr
e = sys.argv[1]
import lxml.html


def strip(h):
    if not h:
        return ""
    t = lxml.html.fromstring(h)
    for b in t.iter("p", "div", "li", "h1", "h2", "h3", "h4", "h5", "h6", "tr", "br", "td", "pre", "blockquote"):
        b.tail = "\n" + (b.tail or "")
    return t.text_content()


if e in ("trafilatura", "trafilatura-recall"):
    import trafilatura

    def fn(h, u):
        return (
            trafilatura.extract(h, url=u or None, include_comments=True, favor_recall=e.endswith("recall")),
            None,
        )
elif e == "trafilatura-md":
    import trafilatura

    def fn(h, u):
        return (
            None,
            trafilatura.extract(
                h,
                url=u or None,
                output_format="markdown",
                include_links=True,
                include_formatting=True,
                include_images=True,
            ),
        )
elif e == "readability-lxml":
    from readability import Document

    def fn(h, u):
        return (strip(Document(h).summary()), None)
elif e == "resiliparse":
    from resiliparse.extract.html2text import extract_plain_text

    def fn(h, u):
        return (extract_plain_text(h, main_content=True, alt_texts=False, links=False), None)
elif e == "justext":
    import justext

    sl = justext.get_stoplist("English")

    def fn(h, u):
        return (
            "\n".join(p.text for p in justext.justext(h.encode(), sl, encoding="utf-8") if not p.is_boilerplate),
            None,
        )
elif e == "newspaper4k":
    import newspaper

    def fn(h, u):
        a = newspaper.Article(u or "http://x.com/")
        a.download(input_html=h)
        a.parse()
        return a.text, None
elif e == "goose3":
    from goose3 import Goose

    g = Goose({"enable_image_fetching": False})

    def fn(h, u):
        return (g.extract(raw_html=h).cleaned_text, None)
elif e == "boilerpy3":
    from boilerpy3 import extractors as x

    b = x.ArticleExtractor()

    def fn(h, u):
        return (b.get_content(h), None)
elif e == "html2text":
    import html2text

    def fn(h, u):
        t = html2text.HTML2Text()
        t.body_width = 0
        return None, t.handle(h)
elif e == "markitdown":
    from markitdown import MarkItDown

    m = MarkItDown()

    def fn(h, u):
        return (None, m.convert_stream(io.BytesIO(h.encode()), file_extension=".html").text_content)


import os

REP = int(os.environ.get("REP", 1))
for line in sys.stdin:
    q = json.loads(line)
    h = open(q["path"], "rb").read().decode("utf-8", "replace")
    er = None
    r = (None, None)
    ms = 9e9
    for _ in range(REP):
        t0 = time.perf_counter()
        try:
            r = fn(h, q["url"])
        except BaseException as x:
            er = type(x).__name__ + ": " + str(x)[:200]
        ms = min(ms, (time.perf_counter() - t0) * 1e3)
    d = {"id": q["id"], "ms": ms}
    if r[1] is not None:
        d["md"] = r[1]
    else:
        d["text"] = r[0] or ""
    if er:
        d["error"] = er
    print(json.dumps(d, ensure_ascii=False).encode("utf-8", "replace").decode(), file=out, flush=True)
