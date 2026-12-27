# Contributing

You need Rust 1.88 or newer. Python 3.9+ and Node.js 20+ are needed only for their bindings. The link-reading site requires Node.js 22.23.4 or newer.

```sh
cargo test                                               # library, snapshots, broken input
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
uvx ruff@0.17.8 check . && uvx ruff@0.17.8 format .      # Python
npx @biomejs/biome@2.6.12 check --write .                # JavaScript
(cd bindings/node && npm run build && npm test)
npm ci --prefix site && node --test site/*.test.mjs
```

CI runs the same checks, with the tests on Linux and Windows.

It also runs the extractor from before and after your change on 7,849 development pages, and fails if a score falls by more than its limit in `bench/compare.py`, more than 10 pages collapse, or a page newly crashes. If a drop is intended, explain it in the pull request and raise the limit there. The job summary lists the pages that lost most. To run it yourself (downloads 1.4 GB the first time):

```sh
bench/fetch_dev.sh
cargo build --release -p pagemarrow-dev && cp target/release/wcp-bench /tmp/new
git worktree add /tmp/before origin/main
(cd /tmp/before && cargo build --release -p pagemarrow-dev && cp target/release/wcp-bench /tmp/old)
python3 bench/compare.py /tmp/old /tmp/new
```

## A page comes out wrong

1. See how each block was judged: `pagemarrow --blocks page.html`.
2. Reduce it to a small case and add a test to `crates/pagemarrow/tests/basic.rs`.
3. If whole-page output changes on purpose, run `UPDATE_SNAPSHOTS=1 cargo test --test pages` and review the diff.

Do not commit third-party pages. Write a small page that shows the same problem.

## Changing the model or the selection rules

Read [docs/development-notes.md](docs/development-notes.md) first.

- Never tune on the held-out sets. Choose by cross-validation on both training corpora (`train/rules_two_corpora.py`).
- The model reads feature columns by position. Adding or moving a column in `features.rs` means retraining.
- Report accuracy and speed before and after.
