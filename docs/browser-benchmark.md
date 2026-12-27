# Lightweight browser benchmark

Measured on 2026-12-27 on the same i5-8400 / 15 GiB Linux host used for the live-link work.

## Question

Can a JavaScript-capable engine recover pages that pagemarrow cannot fetch directly without imposing Chromium/Playwright-level process cost?

## Method

The cohort contains the 134 URLs where TinyFish had recorded `ok` and the original pagemarrow result was not `ok`. A deterministic 40-link first pass contains all 19 `needs_js` links, 15 refused links from distinct domains, two short pages, two timeouts, one HTTP 202, and one JSON response.

- Browser processes were kept warm.
- The harness used CDP directly through Node's built-in WebSocket, without Playwright or Puppeteer.
- Each URL received a fresh target in the same server process.
- Lightpanda used `LP.waitUntil(settled)` and `LP.dump(html)`.
- Moli and Obscura waited for `Page.loadEventFired`, allowed 300 ms for post-load work, then read `document.documentElement.outerHTML`.
- The per-page command deadline was 7 seconds.
- Browser output was passed through the normal pagemarrow extractor.
- Success required at least 80 words, no extractor warning, no challenge lead, and no control-character, replacement-character, or common mojibake signal.
- PSS/RSS samples cover the browser server PID. CPU seconds are user plus system ticks for that PID. Rakers ran as a fresh CLI process because version 0.1.7 has no server mode.

The tests used [Lightpanda 1.0.11](https://github.com/lightpanda-io/browser/releases/tag/1.0.11), [Moli 1.1.36](https://github.com/lexmount/moli/releases), [Obscura 0.2.9](https://github.com/h4ckf0r0day/obscura/releases/tag/v0.2.9), and [rakers 0.1.7](https://github.com/tbro/rakers/releases/tag/v0.1.7).

## First pass: 40 stratified failures

| Engine | Successful | Errors | Median | p95 | Peak PSS | Browser CPU |
|---|---:|---:|---:|---:|---:|---:|
| Lightpanda | 21 / 40 | 3 | 2.18 s | 5.14 s | 326 MiB | 39.5 s |
| Moli | **23 / 40** | 4 | 5.45 s | 7.87 s | 330 MiB | 120.0 s |
| Obscura | 16 / 40 | 5 | 2.94 s | 9.16 s | 510 MiB | 127.7 s |
| rakers | 1 / 40 | 25 | **0.09 s** | 4.31 s | **70 MiB** | not captured |

Rakers was fast because it frequently failed before producing useful content. Its own documentation notes that JavaScript `fetch()` has no network implementation and that it has no CSS/layout engine. It is unsuitable as the general fallback for this corpus.

## Full 134-link pass: leading engines

| Engine | Successful | Errors | All-page median | Successful-page median | Successful-page p95 | Peak PSS | Browser CPU |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Lightpanda** | 67 / 134 | 18 | **2.35 s** | **3.12 s** | **7.33 s** | **480 MiB** | **175.9 s** |
| Moli | **76 / 134** | **14** | 2.67 s | 4.68 s | 8.14 s | 1,044 MiB | 299.3 s |

One result from each engine had the title `Blocked` and should be treated as a false positive. Using the conservative counts:

- Lightpanda recovered 13 links not already covered by the browser-free pipeline. The exact TinyFish comparison subset would rise from 836 to **849 / 954 (89.0%)**.
- Moli recovered 18 additional clean links. The same subset would rise to **854 / 954 (89.5%)**.
- The union of both engines added 20 clean links, but running both is not resource-efficient.

Moli recovered five more clean incremental links than Lightpanda, but consumed about 1.7 times the CPU, had a 50% slower median on successful pages, and reached more than twice Lightpanda's peak PSS.

## Local-engine floor

Small local fixtures show engine overhead without real network latency:

| Engine/mode | Median | PSS or RSS |
|---|---:|---:|
| rakers, reused Rust process | 2.62 ms | 3.7 MiB PSS |
| Obscura, warm CDP | 12.2 ms | 38.4 MiB PSS after one page |
| Lightpanda, warm CDP, simple page | 22.2 ms | about 27 MiB loaded PSS |
| Lightpanda, warm CDP, XHR page | 70.6 ms | about 27 MiB loaded PSS |
| Moli, new CLI process, simple page | 48 ms | about 59 MiB PSS |

The multi-second live results are therefore dominated by remote navigation, JavaScript, challenge handling, and the settle deadline rather than serialization or pagemarrow extraction.

## Implemented flow

The optional integration now follows the recommended shape:

- The official `@lightpanda/browser` dependency installs the matching browser binary for supported Linux and macOS x64/arm64 systems; `LIGHTPANDA_BIN` remains an override.
- A lazily started direct-CDP pool races public archive lookup only after direct HTTP and official APIs fail.
- Each page gets an isolated browser context and target. Images, fonts and media remain disabled.
- Private networks are blocked after DNS resolution; navigation and subresources are capped at 20 MB and seven seconds by default.
- Losing browser/archive work is cancelled. Workers recycle after 20 pages and stop after 30 idle seconds by default.
- The resulting HTML still has to pass pagemarrow's 80-word, warning, challenge and corruption gates.

## Recommendation

Use **Lightpanda as the first browser experiment**.

It gives the best efficiency/coverage tradeoff on this corpus. It is materially faster and cheaper than Moli and Obscura while recovering nearly as many pages. Integrate it as a prewarmed, directly driven CDP pool only after direct HTTP, embedded data, official APIs, and archive copies fail. Block images, fonts, media, ads, and analytics; recycle a worker after a bounded number of pages because peak memory increased on heavy sites.

Moli is the compatibility-oriented second choice if the extra five links justify roughly 1.7x the CPU and 2.2x peak memory. Obscura and rakers should not proceed to integration based on these results.

This does not make browser fallback free. It keeps the existing path unchanged and confines a roughly 3.1-second median browser cost to the remaining failures. Lightpanda's engine skips pixel painting by design; its published controlled benchmark reports much lower local overhead than Chrome, consistent with the local measurements here. See the [Lightpanda benchmark methodology](https://lightpanda.io/docs/core-concepts/benchmarks).

Lightpanda is distributed as a separate AGPL-3.0 executable and pagemarrow remains MIT. The exact source and license notice for the bundled component are recorded in `THIRD_PARTY_NOTICES.md`. Moli is MIT or Apache-2.0; Obscura is Apache-2.0; rakers is MIT.

## Raw results

The exact cohorts and per-URL measurements are in [`bench/browser-results/2026-12-27/`](../bench/browser-results/2026-12-27/).

Content from external project documentation was rephrased for licensing compliance.
