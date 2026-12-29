const test = require('node:test')
const assert = require('node:assert/strict')
const { extract, extractAsync } = require('./index.js')

const html = `<html><head><title>Hello | Site</title><meta name=author content="Jo Doe"></head><body><nav><a href=/>Home</a><a href=/b>Blog</a></nav>
<article><h1>Hello world</h1><p>This is the <b>first</b> paragraph of a real article, with <a href="/x">a link</a> in it, and enough words to matter.</p>
<pre><code class="language-js">let a = 1;\nlet b = 2;</code></pre><p>Second paragraph, also reasonably long so that it is clearly content.</p></article>
<footer>© 2026 Privacy policy</footer></body></html>`
const url = 'https://example.com/p/'

test('extracts Markdown and metadata', () => {
  const r = extract(html, { url })
  assert.match(r.content, /\[a link\]\(https:\/\/example\.com\/x\)/)
  assert.match(r.content, /```js\nlet a = 1;/)
  assert.doesNotMatch(r.content, /Privacy|Blog/)
  assert.equal(r.author, 'Jo Doe')
})

test('async, Buffer and Uint8Array input give the same result', async () => {
  assert.deepEqual(extract(new TextEncoder().encode(html), { url }), extract(html, { url }))
  assert.deepEqual(await extractAsync(Buffer.from(html), { url }), extract(html, { url }))
})

test('options', () => {
  assert.match(extract(html, { format: 'html' }).content, /<strong>first<\/strong>/)
  assert.doesNotMatch(extract(html, { title: false }).content, /Hello world/)
  assert.throws(() => extract(html, { format: 'x' }), /format must be/)
})
