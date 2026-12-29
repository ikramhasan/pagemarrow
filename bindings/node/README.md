# pagemarrow

Get the main content of a web page as Markdown, clean HTML or text, without menus, ads and other clutter.
Written in Rust. It needs no browser and takes about 1 ms per page.

```sh
npm install pagemarrow
```

```js
import { extract, extractAsync } from 'pagemarrow'

const url = 'https://example.com/post'
const html = await (await fetch(url)).text()

const page = extract(html, { url })
page.content // Markdown
page.title // also author, published, description, site, image, language…
page.warning // 'challenge' for a bot check, 'needs_js' for an empty shell

await extractAsync(html, { url }) // the same, off the main thread
```

`require('pagemarrow')` works too. Types are included.

## Options

| Option            | Default      |                                                                               |
| ----------------- | ------------ | ----------------------------------------------------------------------------- |
| `url`             |              | Final address of the page. Without it, relative links stay relative           |
| `format`          | `'markdown'` | `'markdown'`, `'html'` or `'text'`                                            |
| `title`           | `true`       | Include the page title as the first heading. It is in the metadata either way |
| `links`, `images` | `true`       | Keep links and images                                                         |
| `recallBias`      | `0`          | Above 0 keeps more, below 0 keeps less                                        |

## Platforms

Node.js 20 or newer on Linux (glibc 2.17+ and musl), macOS and Windows, x64 and arm64. The builds for all of them are in the package, so nothing is compiled or downloaded on install.

It is a native addon, so it does not run in browsers or edge runtimes, and bundlers must leave it external (in Next.js, `serverExternalPackages: ['pagemarrow']`).

[Accuracy, benchmarks and source](https://github.com/ikramhasan/pagemarrow) · MIT, with [third-party notices](THIRD_PARTY_NOTICES.txt)
