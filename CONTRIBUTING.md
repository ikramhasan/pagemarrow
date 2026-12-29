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

## Releasing to npm

`bindings/node` is published to npm as `pagemarrow`, with [changesets](https://changesets.dev).

1. In a pull request that changes what npm users get, including changes to the extractor, run `npm install && npm run changeset`. Pick the bump, describe the change, and commit the file it writes to `.changeset/`.
2. When it is merged to `main`, the Release workflow opens a "chore: version packages" pull request, or updates the open one. It holds the new version and changelog.
3. Merging that pull request builds the addon for every platform, publishes to npm, tags the commit and makes a GitHub release.

The Rust and Python packages are not published, and their version in `Cargo.toml` does not follow npm's.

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
