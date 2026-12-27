# Benchmarks

Measured on 2026-12-26 with version 0.1.0.

Word-level F1, official WCXB scorer. Pages from any domain in a held-out set were removed from training.

| | WCXB test (511) | WebMainBench test domains (1,457) | WCEB (3,985) | ScrapingHub (181) | mean ms |
|---|---|---|---|---|---|
| **pagemarrow** | **0.905** | **0.887** | **0.926** | 0.945 (0.956 with `title=False`) | **1.13** |
| rs-trafilatura | 0.891 | 0.767 | 0.822 | 0.951 | 31.7 |
| webforai 5.3 | 0.879 | 0.871 | 0.900 | 0.928 | 53.0 |
| trafilatura 2.4 | 0.864 | 0.832 | 0.903 | 0.948 | 27.9 |
| defuddle | 0.863 | 0.781 | 0.819 | 0.930 | 167 |
| websift | 0.842 | 0.739 | 0.805 | 0.937 | 5.9 |
| dom_smoothie (Readability) | 0.841 | 0.820 | 0.884 | 0.953 | 3.4 |
| Readability + linkedom | 0.838 | 0.821 | 0.853 | 0.954 | 29.7 |
| resiliparse | 0.802 | 0.814 | 0.868 | 0.915 | 2.7 |

Pages lost (F1 < 0.2) on WCXB test: pagemarrow 1.6%, webforai 2.0%, trafilatura 3.3%, defuddle 3.5%, rs-trafilatura 3.7%, Readability 5.5%.

By WCXB page type, held-out: articles 0.949, documentation 0.960, forums 0.906, services 0.854, products 0.814, listings 0.804, collections 0.789 (rs-trafilatura: 0.951, 0.973, 0.836, 0.832, 0.777, 0.748, 0.775).

Markdown structure on held-out WebMainBench pages (micro F1 against human-corrected Markdown, `bench/structure.py`):

| | headings | list items | table rows | maths |
|---|---|---|---|---|
| **pagemarrow** | **0.776** | **0.677** | 0.514 | 0.645 |
| webforai | 0.751 | 0.552 | **0.534** | 0.601 |
| defuddle | 0.601 | 0.406 | 0.493 | 0.589 |
| trafilatura | 0.506 | 0.338 | 0.433 | **0.689** |

Structure on defuddle's own 250 fixtures (development score, see below): pagemarrow 0.86 (0.83 before the second pass, same scorer), webforai 0.58, trafilatura 0.55, Readability 0.35, defuddle 0.99.

### What these numbers do not show
- The WCXB lead over rs-trafilatura is not statistically significant (+0.015, 95% CI -0.003 to +0.031). WCXB and rs-trafilatura have the same author. The leads over webforai and trafilatura on WCXB, WebMainBench and WCEB are significant.
- rs-trafilatura's lead on documentation is one page out of 42, typescriptlang.org/docs, an index whose link lists the label omits. Without the two worst pages the difference is +0.002 for pagemarrow.
- ScrapingHub is a tie between the top tools. Its labels exclude titles.
- The held-out sets have now been scored for more than one build. No setting was chosen on them, with one exception: always including the title was prompted by the aggregate count of missed headings on WebMainBench test pages.
- The renderer was developed against the defuddle fixtures. The rest of the gap to defuddle there is mostly hand-written handling of single sites (X, Reddit, Mastodon, ChatGPT, Substack) and formatting conventions.
- Shop, listing and collection labels are inconsistent. Labelling a WCXB dev product page with the rule its same-site sibling's label implies scores 0.77; collections 0.70 (`train/noise.py`). No parser can be expected to go far beyond that. On those pages pagemarrow scored 0.58 and 0.63 in cross-validation, so part of the gap is real.
- Word F1 ignores order and structure. WCXB and WebMainBench labels are partly LLM-assisted or idiosyncratic on shops and listings, where every tool stays at 0.75-0.82.
- Latency: i5-8400, 70 WCXB pages averaging 86 KB, one thread, minimum of 5 repeats, in process, on a machine with other work running.
- Rerunning websift's own benchmark was not attempted; its README claims 0.069 ms on one small example page.

## What the competition taught us
- **Defuddle**: excellent Markdown, but relies on long English pattern lists and re-parses up to four times when it removes too much. That costs speed and non-English pages.
- **Readability family**: assumes one article container, so forums, listings and shops collapse.
- **trafilatura / rs-trafilatura**: strong on prose, drops structure (code languages, footnotes, maths).
- **websift**: right idea (small tree model over blocks), but hash maps and scalar trees make it 5x slower than here on real pages.
- Bot-check pages look like short articles to an extractor, hence `warning`.

## Reproduce

Corpora go in `data/`, competitors in `vendor/`, `bench/js/node_modules` and `bench/py/.venv`. None of them are in the repository. Put WebMainBench at `data/dl_wmb/webmainbench.jsonl` and WCEB at `data/dl_wceb/`, clone the other sources listed in `bench/prepare.py` into `vendor/`, then `cargo build --release`.

`bench/prepare.py`, `bench/prep_wmb.py` (strips WebMainBench's annotator markers, which leak the answer), `bench/run.py <engine> <corpus>`, `bench/score.py <corpus> --by-type`, `bench/signif.py`, `bench/fixtures.py`, `bench/fuzz.py <seconds>`.
Train: `bench/dump_tokens.sh wcxb_dev wmb_train`, `train/label.py wcxb_dev wmb_train`, `SUB=1 train/exp.py cache`, `train/exp.py run full:src=1,n=200` (writes `imp.npy`), `dump struct` for each list, `train/noise.py full` (finds cut-off labels), then `SUB=1 train/exp.py final engine/model/pagemarrow.bin src=1,n=600,d=7,top=125,clean=1,shop=1.5`. Decision rules are tested with `train/post2.py` and `train/both.py`, failures are read with `train/why.py`.

## Live links

`bench/live-urls.tsv` has 6,400 links from 390 web searches on 2026-12-26 and 128 on 2026-12-27, with the result of fetching and reading each one: `ok`, or why it failed (`http 403`, `needs_js`, `short` for under 80 words, and so on). `tinyfish` is what TinyFish's fetch API made of the same link, for the 954 where it was asked. On the last check 5,064 (79%) were `ok`.

A browser-free recheck on 2026-12-27 used the exact 954-link subset sent to TinyFish. The recorded pagemarrow baseline extracted 738. HTTP/2, static-documentation redirects, open publisher APIs, and substantive public archive copies recovered 98 of the 134 links where TinyFish had previously been ahead. That brings pagemarrow to **836 of 954 (87.6%)**, matching TinyFish's **836 of 954 (87.6%)** on the same URLs. Archive candidates are accepted only when the normal extractor returns at least 80 words without a challenge or client-shell warning, and the output passes control-character, replacement-character, and common mojibake checks. Results still vary with the live network and archive availability; saved copies can be older than the requested page.

### Against Tavily

On 2026-12-27 the same 1,220 links went to Tavily's extract API (`advanced`) and to this build, from a cloud server: 720 new links from 128 searches, and 500 drawn at random from the 954 TinyFish links. Usable means at least 80 words and no bot check.

| | links | pagemarrow, live page | with archive copies | Tavily | TinyFish (2026-12-26) |
|---|---|---|---|---|---|
| New links | 720 | 586 (81%) | 644 (89%) | 669 (93%) | |
| TinyFish links | 500 | 404 (81%) | 460 (92%) | 454 (91%) | 453 (91%) |
| All | 1,220 | 990 (81%) | 1,104 (90%) | 1,123 (92%) | |

- Tavily had 165 links that we could not read live: 122 sites refused us, 18 pages no longer exist and came from its cache, 13 were network errors, 6 need JavaScript and 6 were short. We had 32 that it did not.
- Both columns are a little generous. Some archive copies are years old, which matters for a news site's front page, and some of Tavily's texts are stubs, such as 201 words of a 6,600-word guide.
- Archive lookups are slow: half of the successful ones took over 10 s in this run, which asked for several at a time.
- Tavily returns menus, comments, related links and cookie notices with the text. On 32 pages opened in a browser, what we left out of the main area was nearly all of that kind.
- `tavily` in `live-urls.tsv` is empty where it was not asked. For the links added that day, `result` is the live page only, without archive copies.

```sh
node bench/js/live.mjs              # try the failed ones again and update the file
node bench/js/live.mjs "http 403"   # only those
```

Links that were `ok` are not tried again without `--all`, and results change with the network and the day. In a sample of 150, 4 that had worked failed later.

Every Monday the "Live links" workflow tries the links in `bench/live-sample.txt`, one per site, all of which worked from GitHub's servers on 2026-12-26 (`node bench/js/live.mjs --sample`). Failures are tried twice more. The run fails if too many sites answer but give us less text than before (`reading`), or if too many cannot be fetched (`fetching`). The same few words from three or more sites count as `fetching`: hosts show GitHub's servers a block page on some days. It is not part of CI, because a site that is down says nothing about a change. Delete a link from the file once its page is gone for good.
