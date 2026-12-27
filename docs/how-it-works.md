# How it works

1. `dom.rs` zero-copy parser into one preorder array (a subtree is a contiguous range).
2. `blocks.rs` splits text into blocks and gathers statistics, class/id evidence and a learned lexicon in one pass.
3. `features.rs` computes features per block: position, link density, ancestors, repeated siblings, governing heading, neighbours, page shape.
4. `forest.rs` runs 600 oblivious trees over byte-quantised columns, 32 blocks at a time (AVX2 when available).
5. `extract.rs` first blends each block with its siblings on the same element path, so lists are kept or dropped as a whole, then keeps the set of blocks with the highest expected F1, so there is no fixed threshold.
6. `render.rs` writes the output from the original DOM.

Afterwards code, table cells and headings inside kept text are filled in, footnotes follow their references, and a second copy of the same text is dropped.

The 257 KB model is embedded. Training data: WCXB dev (CC-BY-4.0, Murrough Foley) and WebMainBench (Apache-2.0).

When the result is a client-rendered shell (`needs_js`, or almost no text), `embedded.rs` looks for the text in the page's data: JSON in scripts, `name = {...}` assignments, data-* attributes and Next.js flight rows. It takes text only from an object whose title or address is that of the page, skips interface text, settings and related items, and otherwise leaves the result and its warning alone. YouTube has a small reader of its own. If the data holds only the beginning of the text, the warning stays. Pages that extract normally never reach this step.

Only the choice of blocks is learned. Parsing, Markdown, footnotes, code, maths and metadata are ordinary code.

| Path | |
|---|---|
| `crates/pagemarrow` | the library and the `pagemarrow` command |
| `crates/pagemarrow-dev` | benchmark adapter, training dump, profiler |
| `bindings/python`, `bindings/node` | bindings |
| `bench/`, `train/` | benchmark harness and model training |
| `site/` | local page for trying links |
