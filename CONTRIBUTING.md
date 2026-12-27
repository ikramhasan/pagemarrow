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

CI runs the same checks, with the tests on Linux, Windows and macOS.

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
