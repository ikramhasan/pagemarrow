# Failed Page Extraction Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Recover useful content from the failed URLs in `bench/live-urls.tsv` without a browser while preserving the fetcher's SSRF protections and low extraction latency.

**Architecture:** Fix protocol-level misses in the generic fetcher first, then use small adapters only for sites that publish an official machine-readable representation. Immediate HTML redirects stay in the existing redirect budget. API responses are converted to ordinary HTML so the same Rust extractor remains the single rendering path.

**Tech Stack:** Node.js HTTP/1.1 and HTTP/2 clients, public JSON APIs, Rust/N-API pagemarrow extractor, Node test runner.

## Global Constraints

- Do not use a browser, execute page JavaScript, or solve anti-bot challenges.
- Keep DNS/private-network checks on every redirect and fallback request.
- Prefer generic protocol fixes and official public APIs over site-specific HTML scraping.
- Run every new behavior through a failing test before implementation.
- Measure live recovery count, fetch time, extraction time, and output word count.

---

### Task 1: Follow immediate HTML redirects

**Files:**
- Modify: `site/fetch.mjs`
- Modify: `site/fetch.test.mjs`

**Interfaces:**
- Consumes: fetched HTML body and current response URL.
- Produces: `immediateRedirect(html: Buffer, base: URL): URL | undefined`, used inside the existing 12-hop redirect loop.

- [x] **Step 1: Write the failing tests**

Add cases that serve a small page containing either `<meta http-equiv="refresh" content="0; url=...">` or the ReadTheDocs `var target = "..."` redirect shell. Assert that `getPage()` fetches the target and returns its HTML. Add a negative case where a normal article contains a delayed refresh and must be returned unchanged.

- [x] **Step 2: Run tests to verify they fail**

Run: `node --test site/fetch.test.mjs`

Expected: the redirect-shell assertions receive the shell rather than the target page.

- [x] **Step 3: Implement the minimal redirect detector**

Decode only the first 4 KiB as UTF-8. Accept a refresh only when the delay is zero. Accept `var target` only in a short no-content shell. Resolve the value with `new URL(value, currentUrl)`, require `http:` or `https:`, and continue through the existing redirect loop so DNS checks and the hop limit still apply.

- [x] **Step 4: Verify the tests and live docs failures**

Run: `node --test site/fetch.test.mjs`

Then run `open()` for the four failed Redis and Ansible links. Expected: final pages contain at least 80 words and no `needs_js` warning where the destination is still published.

### Task 2: Prefer HTTP/2 with a safe HTTP/1.1 fallback

**Files:**
- Modify: `site/fetch.mjs`
- Modify: `site/fetch.test.mjs`

**Interfaces:**
- Consumes: the same URL, abort signal, and cookie jar as the existing `once()` request.
- Produces: a Node-readable response with normalized `statusCode` and headers, regardless of HTTP version.

- [x] **Step 1: Write failing transport tests**

Mock `node:http2.connect` and assert that HTTPS requests send `:method`, `:path`, the honest user agent, accepted encodings, and redirect cookies. Add a failure case for an origin that does not negotiate HTTP/2 and assert that the existing HTTPS path is tried immediately afterward. Assert that both paths keep the custom DNS lookup function.

- [x] **Step 2: Run tests to verify they fail**

Run: `node --test site/fetch.test.mjs`

Expected: no HTTP/2 connection is attempted.

- [x] **Step 3: Implement HTTP/2 transport**

Use `http2.connect(url.origin, { lookup })` for HTTPS. Adapt response headers and stream events to the shape consumed by `load()`. Fall back to `https.get()` only for protocol/connection failures, never because a server returned a refusal status. Close or evict failed sessions, and keep the existing total timeout and decompressed-byte limit.

- [x] **Step 4: Verify tests and live publisher recovery**

Run the unit tests, then the stored failure URLs for CNN, Allrecipes, The Kitchn, and PCMag. Count only status 200 pages whose extracted title is not a challenge and whose output has at least 80 words. Report median network and extraction milliseconds.

### Task 3: Add official API fallbacks for machine-rendered pages

**Files:**
- Modify: `site/api.mjs`
- Modify: `site/api.test.mjs`
- Modify: `site/read.mjs`
- Create: `site/read.test.mjs`

**Interfaces:**
- Consumes: a failed/challenged/shell page URL.
- Produces: `{ html: string, via: string } | undefined` from `fromApi(url)`.

- [x] **Step 1: Write failing API tests**

Mock `fetch` and cover:

```js
await fromApi('https://registry.terraform.io/browse/modules')
await fromApi('https://registry.terraform.io/namespaces/terraform-aws-modules')
await fromApi('https://www.nature.com/articles/s41586-021-03819-2')
await fromApi('https://link.springer.com/article/10.1186/s40537-023-00876-4')
```

Assert that Terraform calls `/v1/modules` with an optional encoded namespace and renders names, providers, descriptions, versions, and source links. Assert that DOI pages call Crossref/OpenAlex, reconstruct an abstract in word order, and render title, authors, year, and abstract. Return nothing when an API has no substantive description or abstract.

- [x] **Step 2: Run tests to verify they fail**

Run: `node --test site/api.test.mjs site/read.test.mjs`

Expected: all new URLs return `undefined`, and shell pages do not invoke a fallback.

- [x] **Step 3: Implement minimal adapters and fallback policy**

Extract DOI only from explicit `/doi/10...`, Springer `/article/10...`, and Nature `/articles/<id>` forms. Query Crossref and OpenAlex in parallel with the configured honest user agent. Require at least 50 abstract words. Add Terraform API rendering. In `open()`, try `fromApi()` for non-200 responses, `challenge`, and `needs_js`; preserve the direct result if no adapter succeeds.

- [x] **Step 4: Verify tests and live URLs**

Run all site tests. Recheck every matching failed Terraform and DOI URL. Require a non-challenge title and at least 50 words, and record API latency.

### Task 4: Regression, speed, and list-wide verification

**Files:**
- Modify: `bench/js/live.mjs` only if a non-writing verification mode is required.
- Modify: `docs/benchmarks.md` with the measured recovery summary.

**Interfaces:**
- Consumes: `bench/live-urls.tsv`.
- Produces: reproducible before/after counts and timing evidence.

- [x] **Step 1: Add a non-destructive focused verification command if needed**

The command must select failed rows by supported mechanism, run with existing per-host throttling, and print status, warning, words, network milliseconds, and extraction milliseconds without rewriting the TSV unless explicitly requested.

- [x] **Step 2: Run focused live verification**

Require every deterministic fixture to pass. Treat dead/404 pages, private pages, explicit access refusals, and anti-bot challenges as out of scope rather than fabricating content.

- [x] **Step 3: Run full checks**

Run:

```sh
node --test site/*.test.mjs
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
npx @biomejs/biome@2.6.12 check site bench/js
```

Expected: all commands exit 0 with no warnings.

- [x] **Step 4: Record measured results**

Document recovered URLs by mechanism, unrecoverable categories, median network latency, and pagemarrow extraction latency. Do not claim recovery for metadata-only output below the minimum content threshold.

### Task 5: Match TinyFish on its exact comparison subset

**Files:**
- Create: `site/copies.mjs`
- Create: `site/copies.test.mjs`
- Modify: `site/fetch.mjs`
- Modify: `site/read.mjs`
- Modify: `docs/benchmarks.md`

- [x] **Step 1: Establish the exact baseline**

Compare only the 954 rows with a recorded TinyFish result. Confirm TinyFish and pagemarrow independently on the same URLs rather than extrapolating to all 3,850 links.

- [x] **Step 2: Add browser-free public archive fallbacks**

Race the Internet Archive and Arquivo.pt for pages that remain refused, short, or client-rendered after direct and official-API reads. Route archive requests through the protected transport, rate-limit each provider, retry one transient failure, and preserve the original URL for link resolution and metadata.

- [x] **Step 3: Reject bad saved copies**

Run every candidate through pagemarrow and require status 200, at least 80 words, no challenge or `needs_js` warning, and no control-character evidence of a garbled compressed response.

- [x] **Step 4: Verify parity**

Recheck the exact TinyFish subset. Confirm 98 additional unique successes over the recorded 738-link baseline, for 836 of 954 (87.6%), matching TinyFish's 836 of 954 without a browser.

### Task 6: Add the measured Lightpanda fallback

**Files:**
- Create: `site/lightpanda.mjs`
- Create: `site/lightpanda.test.mjs`
- Modify: `site/read.mjs`
- Modify: `site/package.json`
- Modify: `site/package-lock.json`
- Modify: `README.md`

- [x] **Step 1: Keep the dependency optional**

Install the official `@lightpanda/browser` dependency so supported users receive the matching browser binary through the normal site install. Keep `LIGHTPANDA_BIN` as an override and leave the existing path unchanged when no binary is available.

- [x] **Step 2: Build a prewarmed direct-CDP pool**

Start Lightpanda lazily on an ephemeral loopback port, use one CDP connection per worker, isolate every page in its own browser context, cap pool concurrency, and recycle workers after a bounded number of pages.

- [x] **Step 3: Preserve trust-boundary controls**

Start workers with private-network blocking, a 20 MB response cap, bounded connect/transfer/JavaScript time, no image/font/media loading, and a bounded V8 heap. Propagate cancellation through queued work and every CDP command.

- [x] **Step 4: Race only the last-resort paths**

After direct HTTP and official APIs fail, race Lightpanda against public archive lookup. Cancel the loser and accept browser HTML only through the existing word-count, warning, challenge, and corruption gate.

- [x] **Step 5: Verify hot reuse and cleanup**

Test pool concurrency, queue cancellation, page-count recycling, Node 22.23.4 behavior, bundled-binary resolution, real rendering against the measured Lightpanda 1.x binary, and process shutdown.
