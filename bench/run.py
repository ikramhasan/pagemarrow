"""Supervisor: run.py <engine> <corpus> [--timeout s]. Engine process reads ids on stdin, writes one JSON line per doc.
A hang (> timeout) or crash is recorded as an error for that doc and the engine restarted."""

import json
import selectors
import subprocess
import sys
from pathlib import Path

R = Path(__file__).resolve().parent.parent
B = R / "bench"
RS = {"rs-trafilatura", "dom_smoothie", "websift", "fast_html2md", "html-to-markdown"}
JS = {"defuddle", "readability-jsdom", "readability-linkedom", "webforai", "turndown", "node-html-markdown"}


def cmd(e):
    if e.startswith("ours"):
        return [str(R / "target/release/wcp-bench"), e]
    if e in RS:
        return [str(B / "rs/target/release/bench"), e]
    if e in JS:
        return ["node", str(B / "js/run.mjs"), e]
    return [str(B / "py/.venv/bin/python"), str(B / "py/engines.py"), e]


def run(command, e, c, to=20):
    """Run one engine over a corpus into results/<c>/<e>.jsonl and return the number of errors."""
    d = R / "data/c" / c
    ids = [json.loads(l)["id"] for l in open(d / "gt.jsonl")]
    urls = {json.loads(l)["id"]: json.loads(l).get("url", "") for l in open(d / "gt.jsonl")}
    o = R / "results" / c
    o.mkdir(parents=True, exist_ok=True)
    i = 0
    errs = 0
    with open(o / f"{e}.jsonl", "w") as f:
        while i < len(ids):
            p = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            s = selectors.DefaultSelector()
            s.register(p.stdout, selectors.EVENT_READ)
            first = True
            while i < len(ids):
                try:
                    p.stdin.write(
                        (
                            json.dumps({"id": ids[i], "path": str(d / "html" / f"{ids[i]}.html"), "url": urls[ids[i]]})
                            + "\n"
                        ).encode()
                    )
                    p.stdin.flush()
                except BrokenPipeError:
                    line = b""
                else:
                    line = p.stdout.readline() if s.select(to + (30 if first else 0)) else None
                first = False
                if not line:
                    p.kill()
                    p.wait()
                    r = {
                        "id": ids[i],
                        "text": "",
                        "ms": to * 1000 if line is None else 0,
                        "error": "timeout" if line is None else "crash",
                    }
                    f.write(json.dumps(r) + "\n")
                    i += 1
                    errs += 1
                    break
                r = json.loads(line)
                errs += bool(r.get("error"))
                f.write(json.dumps(r, ensure_ascii=False) + "\n")
                i += 1
            else:
                p.stdin.close()
                p.wait()
    print(e, c, len(ids), "errors", errs, file=sys.stderr)
    return errs


if __name__ == "__main__":
    e, c = sys.argv[1:3]
    run(cmd(e), e, c, float(sys.argv[4]) if len(sys.argv) > 4 else 20)
