<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/logo-dark.svg">
    <img src="assets/logo/logo-light.svg" alt="pagemarrow" height="72">
  </picture>
</h1>

![pagemarrow: Just the content.](assets/banner.png)

[![CI](https://github.com/ikramhasan/pagemarrow/actions/workflows/ci.yml/badge.svg)](https://github.com/ikramhasan/pagemarrow/actions/workflows/ci.yml)

Get the main content of a web page as Markdown, clean HTML or text, without menus, ads and other clutter.
Written in Rust, with Python and Node.js bindings. It needs no browser and takes about 1 ms per page.

> Not published to PyPI, npm or crates.io yet. Build it from source as shown below.

## Use

**Python**

```sh
pip install maturin && maturin build --release -m bindings/python/Cargo.toml --out dist && pip install dist/*.whl
```

```python
import pagemarrow

r = pagemarrow.extract(html, url="https://example.com/post")  # str or bytes
r.content, r.title, r.author, r.published, r.confidence, r.warning
pagemarrow.extract_many(pages, urls)  # all cores, without the GIL
```

**Node.js**

```sh
cd bindings/node && npm run build
```

```js
const { extract, extractAsync } = require('./bindings/node')
extract(html, { url: 'https://example.com/post' }).content
```

**Command line**

```sh
cargo install --path crates/pagemarrow
curl -sL https://example.com | pagemarrow --url https://example.com
```

### Options

| Option | Default | |
|---|---|---|
| `url` | | Final address of the page. Without it, relative links stay relative |
| `format` | `markdown` | `markdown`, `html` or `text` |
| `title` | `true` | Include the page title as the first heading. It is in the metadata either way |
| `links`, `images` | `true` | Keep links and images |
| `recall_bias` (`recallBias`) | `0` | Above 0 keeps more, below 0 keeps less |

`warning` is `"challenge"` when the page is a bot check and `"needs_js"` when it is an empty shell that a browser would fill in. Fetch those another way.

## Accuracy and speed

Word-level F1 on pages from sites the model never saw:

| | WCXB (511) | WebMainBench (1,457) | WCEB (3,985) | ScrapingHub (181) | ms per page |
|---|---|---|---|---|---|
| **pagemarrow** | **0.905** | **0.887** | **0.926** | 0.945 | **1.1** |
| rs-trafilatura | 0.891 | 0.767 | 0.822 | 0.951 | 32 |
| webforai | 0.879 | 0.871 | 0.900 | 0.928 | 53 |
| trafilatura | 0.864 | 0.832 | 0.903 | 0.948 | 28 |
| defuddle | 0.863 | 0.781 | 0.819 | 0.930 | 167 |
| Readability (linkedom) | 0.838 | 0.821 | 0.853 | **0.954** | 30 |

The WCXB lead over rs-trafilatura is not statistically significant, and ScrapingHub is a tie. [docs/benchmarks.md](docs/benchmarks.md) has the method, more results and what they do not show.

### Limits

- It does not run JavaScript.
- Shops, listings and category pages are the hardest (F1 around 0.8).
- No special handling of single sites such as X or Reddit.

## Try it on a link

```sh
(cd bindings/node && npm run build) && npm ci --prefix site && node site/server.mjs   # http://localhost:4177
```

Tick Defuddle, TinyFish or Tavily to see its result beside ours. TinyFish and Tavily read the link themselves, so it is sent to them; they are offered only when the server has `TINYFISH_API_KEY` or `TAVILY_API_KEY`, from the environment or from `site/.env` (copy `site/.env.example`). Each new link uses quota on that account, and answers are kept for ten minutes.

The site's browser-free fetcher uses HTTP/2 where available, follows static documentation redirects, reads PDFs and Redis JSON docs, and falls back to the open APIs of PubMed, PMC, Stack Exchange, Terraform Registry, Crossref and OpenAlex. When a live page is still unavailable, it tries public saved copies from the Internet Archive and Arquivo.pt. Set `USER_AGENT` to say who runs it.

Lightpanda is installed with the site dependencies on supported Linux and macOS x64/arm64 systems, so no separate browser setup is needed:

```sh
npm ci --prefix site
node site/server.mjs
```

The site requires Node.js 22.23.4 or newer. The server finds the platform binary through the official `@lightpanda/browser` package, starts it lazily, keeps it warm over direct CDP, blocks private networks, caps responses and JavaScript time, and recycles a worker after 20 pages. `LIGHTPANDA_BIN` overrides the bundled binary; `LIGHTPANDA_POOL` (default `1`), `LIGHTPANDA_TIMEOUT_MS` (default `7000`), `LIGHTPANDA_RECYCLE_PAGES` and `LIGHTPANDA_IDLE_MS` tune the pool. If optional npm dependencies were omitted or the platform is unsupported, the browser fallback disables itself and the browser-free paths still work.

## More

[How it works](docs/how-it-works.md) · [Benchmarks](docs/benchmarks.md) · [Development notes](docs/development-notes.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

[MIT](LICENSE). Data the model was trained on: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
