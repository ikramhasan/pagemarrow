# Development notes

What was tried, what worked and what did not. Read this before changing the model or the selection rules.

## Steps
1. Benchmarked about 20 tools on WCXB, ScrapingHub and defuddle's fixtures; the best 8 also on WebMainBench and WCEB. The harness reproduces a published rs-trafilatura score exactly (0.8471 on WCXB dev).
2. Wrote the parser, segmentation, features, tree model, renderer, metadata, CLI and both bindings.
3. Tuned only with domain-grouped cross-validation on WCXB dev (0.8685 to 0.8746). Then froze the model and scored the held-out sets.

## Worked
- Oracle check first: perfect block choices would score 0.975, so effort went to the model, not segmentation.
- Expected-F1 block selection: +0.02 over a 0.5 cut-off.
- Top-120 feature selection: faster and slightly better.
- Rewriting the forest kernel without per-byte shifts: 5x faster, identical output.
- Fuzzing: found a quadratic scan on unclosed `<svg>` (50 s, now fixed).

## Did not work
- A second stacked model: no gain on CV, dropped (`features::stack` is still there, unused).
- More WebMainBench data or different weights: within noise on WCXB.
- Threshold tweaks: none beat plain expected F1.
- First held-out run crashed on every page because the training script duplicated a feature column. Only the column index in the model file was remapped; no retraining.

## Second pass: why were we behind on docs, defuddle's pages and shops?
Findings
- Docs: mostly label errors. WCXB dev labels stop part-way on long pages, and one is for a different page. Using a same-site sibling's label scores 0.911, we score 0.957. We also really did drop code samples and table cells in the middle of docs.
- Defuddle's pages: about half of the heading gap was convention (it moves the title to metadata). The rest was real: footnote styles, linked images, code viewers, MathJax output, MathML, Wikipedia [edit] links.
- Shops: blocks were judged one by one, so lists came out with holes. Labels are also inconsistent (sibling-label score 0.77 products, 0.70 collections).

Worked
- Blending each block with its siblings (+0.001 on dev, many standard errors), filling code/table/heading holes (docs +0.004), dropping cut-off labels from training (+0.002).
- Held out: docs 0.944 to 0.960, listings 0.766 to 0.804, heading F1 0.706 to 0.776. Products and collections did not move (0.814, 0.789).

Did not work
- Averaging three models, heavier shop weights, pooling by class only (-0.013), dropping every heading without text below it (hurts pages of headlines).
- Training on 40% of WebMainBench to save time: looked fine on WCXB dev, lost 0.0026 on WCEB. Always check `train/both.py`, not only WCXB dev.
- Adding feature columns without retraining: the model reads columns by index, so scores collapse silently.

## Reported pages
- webcontentextraction.org (2026-12-26): the BibTeX box under the final "Citation" heading was lost. Code was only rescued between kept text, and the heading was then dropped as empty. `islands` now keeps code directly under a kept heading. No development page got worse. Held-out sets were not rescored for this change.
- Live search results (2026-12-26): captions of kept images are now kept (`captions`), notes cited dozens of times resolve, folding checkboxes are not task lists, and empty shells, bare menus and robot-policy pages set `warning`. WCXB dev went from 0.8978 to 0.8974 because its labels hold only 91 of 944 figure captions; WebMainBench labels hold 796 of 1333, and its score did not move.
- Second round of live results (2026-12-26): headings made only of a button (FAQ accordions) or of their own permalink (MDN) were dropped from Markdown and HTML; plain-text output and the scores never showed it. Folded questions inside kept text (`questions`) and lists announced by a kept line ending in a colon (`introduced`) are now kept, and more block pages set `warning`. WCXB dev 0.8974 to 0.8975, WebMainBench unchanged.
- Third round (2026-12-26): a column of line numbers beside a column with one element per line is now one code block (`listings`), three or more kept questions in a row bring their answers (`answers`), and captions of kept tables stay. WCXB dev 0.8975 to 0.8974, WebMainBench unchanged.
- Fourth round (2026-12-26): in long reviews every score sits at the cut-off, so paragraphs were lost at random. Dropped paragraphs in a run of kept siblings, with kept text on both sides, now stay (`paragraphs`); JSON settings left in the page as text go (`data`); tabs hidden inside a custom element until its script runs (AWS docs) are no longer treated as hidden. WCXB dev and WebMainBench unchanged.
- Fifth round (2026-12-26): text that a shell carries only as data is recovered (`embedded.rs`). Of 301 live pages with `needs_js`, 136 now have their text (127 YouTube, 4 rtings, 2 PBS, 2 Facebook, 1 Stats NZ), and 9 Instructables pages have their steps but keep the warning, because their JSON-LD cuts each step after about 250 characters. The rest are bot checks, missing pages and playlists with nothing in the data. WCXB dev and WebMainBench unchanged.
- Sixth round (2026-12-27): compared with Tavily's output on about 740 live pages; most of what only it had was menus, comments and adverts. Fixed: a self-closed frame inside `noscript` swallowed the rest of the page (`raw_end`); headings that ask, with their answers, dropped as a group, and answers folded under a kept question (`answers`); lists cut at random and definitions without their terms (`level`); a label above a kept list (`labels`); label and caption beside a table without `figcaption` (`beside`); captions of videos; images lost because MediaWiki numbered their section `mwBio`. WCXB dev 0.8974 to 0.8977, WebMainBench unchanged.
- Seventh round (2026-12-27): a scan of 1,187 live pages for short dropped blocks between kept ones. Fixed: questions marked only as a heading or button by `role`, or not marked while their answers were kept, also when the first is open and so has a class of its own, or the whole article carries a keyword such as `related` (`answers`); terms of kept definitions (`terms`); headings that hold their own date (`headings`); text that the page holds twice for two screen sizes (`copies`). WCXB dev 0.8977 to 0.8983, WebMainBench 0.9038 to 0.9036, because its labels contain both copies.
- Tried in that round and left out: completing any group of blocks on one element path that is cut at the threshold (of the words added on WebMainBench, 7,420 were not in the labels and 1,258 were), keeping tables that score just above the page's own cut-off (table rows -0.002: navigation boxes), captions known only by their class (mostly photo credits), and sections of short items under a confident heading (one live page changed, with related links).
- Ignoring MediaWiki's numbered ids in the features too was tried: it drops some navigation boxes but also bibliographies and headings, because the model was trained with them. Only the rule for images ignores them.
- Choosing the longest prose in the data would be wrong: on those pages it was often translations, e-mail templates, reviews or a "not found" page. The object has to name the page.
- YouTube leaves `videoDetails` out for clients it distrusts, but the panel beside the video still has the description, with long links shortened.
- Wider versions of `paragraphs` were tried: any paragraph between kept blocks (under half of the added words were in the labels: promos, reviews, disclaimers), runs without kept text after them, and single paragraphs under a kept heading. All added more noise than content. Dropping JSON where it is most of the output fixes shop pages (WebMainBench +0.0002) but costs 0.0004 on WCXB dev through one label that contains the JSON, so such pages are left alone.
- Recipe cards that repeat the article can be cut in half, because their scores sit right at the cut-off. Keeping whole sections just below it cost 0.0012 to 0.0018 on WCXB dev, and completing half-kept lists gained nothing. Neither was kept.
- `--blocks` without `--url` can score differently from a run with it, because the URL feeds the features. Keeping confident headings whose section was dropped was tried: about half are in the labels, no gain.

## Known gaps
- No special handling of single sites (X, Reddit, ChatGPT, Substack), which is most of what defuddle still does better.
- No JavaScript execution. Data that is JSON inside a JSON string (Discourse), Nuxt's indexed arrays and rich text split into nodes are not read, so such pages come back nearly empty.
- Shops, listings and collections are the weakest types (0.79-0.81 held out).
- Title metadata matches exactly on 73% of WCXB test pages, author 80%, date 85%.
- Built and tested on Linux x86-64 only. No WASM build.
- newspaper4k was stopped part-way on WCXB dev (about 4 s per page).
