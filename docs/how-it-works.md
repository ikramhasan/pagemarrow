# How it works

1. `dom.rs` zero-copy parser into one preorder array (a subtree is a contiguous range).
2. `blocks.rs` splits text into blocks and gathers statistics, class/id evidence and a learned lexicon in one pass.
3. `features.rs` computes features per block: position, link density, ancestors, repeated siblings, governing heading, neighbours, page shape.
4. `forest.rs` runs 600 oblivious trees over byte-quantised columns, 32 blocks at a time (AVX2 when available).
5. `extract.rs` first blends each block with its siblings on the same element path, so lists are kept or dropped as a whole, then keeps the set of blocks with the highest expected F1, so there is no fixed threshold.
6. `render.rs` writes the output from the original DOM.

Afterwards code, table cells and headings inside kept text are filled in, and footnotes follow their references.

The 257 KB model is embedded. Training data: WCXB dev (CC-BY-4.0, Murrough Foley) and WebMainBench (Apache-2.0).

Only the choice of blocks is learned. Parsing, Markdown, footnotes, code, maths and metadata are ordinary code.

| Path | |
|---|---|
| `crates/pagemarrow` | the library and the `pagemarrow` command |
| `crates/pagemarrow-dev` | benchmark adapter, training dump, profiler |
| `bindings/python`, `bindings/node` | bindings |
| `bench/`, `train/` | benchmark harness and model training |
| `site/` | local page for trying links |
