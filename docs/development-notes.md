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

## Known gaps
- No special handling of single sites (X, Reddit, ChatGPT, Substack), which is most of what defuddle still does better.
- No JavaScript execution. Some Discourse pages ship posts only as JSON and come back nearly empty.
- Shops, listings and collections are the weakest types (0.79-0.81 held out).
- Title metadata matches exactly on 73% of WCXB test pages, author 80%, date 85%.
- Built and tested on Linux x86-64 only. No WASM build.
- newspaper4k was stopped part-way on WCXB dev (about 4 s per page).
