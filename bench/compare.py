"""Did extraction get worse? compare.py <old wcp-bench> <new wcp-bench>: both builds on the development corpora.
Prints a Markdown report; exits with 1 if a score fell by more than its limit, many pages collapsed,
or a page newly crashes or hangs."""

import json
import sys
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

import score
import structure
from run import run

R = Path(__file__).resolve().parent.parent
CORPORA = {"wcxb_dev": "WCXB dev", "wmb_train": "WebMainBench"}
ELEMENTS = {"heading": "headings", "listitem": "list items", "tablerow": "table rows"}
TEXT, STRUCTURE = 0.001, 0.002  # the same pages always score the same, so there is no noise to allow for
COLLAPSE, COLLAPSED = 0.3, 10  # an average can hide this many pages losing this much each
WORST = 15


def f1(z):
    return 2 * z[0] / max(1, z[1] + z[2])


def rows(e, c):
    return [json.loads(l) for l in open(R / f"results/{c}/{e}.jsonl")]


def main():
    builds = dict(zip(("old", "new"), sys.argv[1:3]))
    jobs = [(b, m, c) for c in CORPORA for b in builds for m in ("", "-md")]
    with ThreadPoolExecutor(4) as ex:
        list(ex.map(lambda j: run([builds[j[0]], "ours" + j[1]], j[0] + j[1], j[2]), jobs))
    with ProcessPoolExecutor(4) as ex:
        s = {b: ex.submit(structure.one, b + "-md", "wmb_train") for b in builds}
        t = {(b, c): ex.submit(score.one, (b, c)) for c in reversed(CORPORA) for b in builds}
        t = {k: v.result()[1] for k, v in t.items()}
        s = {k: v.result()[1] for k, v in s.items()}

    table, failed, crashed, pages, notes = [], [], [], [], []

    def line(name, old, new, limit):
        bad = old - new > limit
        table.append(
            f"| {name} | {old:.4f} | {new:.4f} | {new - old:+.4f} | {limit} | {'**worse**' if bad else 'ok'} |"
        )
        if bad:
            failed.append(f"{name} fell by {old - new:.4f}")

    for c, name in CORPORA.items():
        old, new = t["old", c], t["new", c]
        line(f"{name}, text", *(sum(x["f"] for x in r) / len(r) for r in (old, new)), TEXT)
        url = {g["id"]: g["url"] for g in map(json.loads, open(R / f"data/c/{c}/gt.jsonl"))}
        d = [(b["f"] - a["f"], a["f"], b["f"], url[a["id"]] or a["id"]) for a, b in zip(old, new)]
        pages += d
        md = sum(a.get("md") != b.get("md") for a, b in zip(rows("old-md", c), rows("new-md", c)))
        up, down = sum(x[0] > 0 for x in d), sum(x[0] < 0 for x in d)
        notes.append(f"- {name}: {len(d)} pages, {up} better, {down} worse, Markdown differs on {md}")
        for m in ("", "-md"):
            was = {x["id"] for x in rows("old" + m, c) if x.get("error")}
            for x in rows("new" + m, c):
                if x.get("error") and x["id"] not in was:
                    crashed.append(f"{x['error']} on {url[x['id']] or x['id']}")
    for k, name in ELEMENTS.items():
        line(f"WebMainBench, {name}", f1(s["old"][k]), f1(s["new"][k]), STRUCTURE)

    n = sum(x[0] <= -COLLAPSE for x in pages)
    notes.append(f"- {n} pages lost {COLLAPSE} or more (limit {COLLAPSED})")
    if n > COLLAPSED:
        failed.append(f"{n} pages lost {COLLAPSE} or more")
    failed += dict.fromkeys(crashed)  # once per page, though text and Markdown both fail
    print("## Extraction quality\n")
    more = [f"- and {len(failed) - WORST} more"] if len(failed) > WORST else []
    print(
        "\n".join([f"- **Failed:** {x}" for x in failed[:WORST]] + more) or "Nothing got worse by more than its limit."
    )
    print("\n| F1 | before | after | change | limit | |\n|---|---|---|---|---|---|")
    print("\n".join([*table, "", *notes]))
    worst = [x for x in sorted(pages)[:WORST] if x[0] < 0]
    if worst:
        print("\nPages that lost most:\n\n| before | after | page |\n|---|---|---|")
        print("\n".join(f"| {a:.3f} | {b:.3f} | {u.replace('|', '%7C')} |" for _, a, b, u in worst))
    return bool(failed)


if __name__ == "__main__":
    sys.exit(main())
