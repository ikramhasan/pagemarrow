import assert from 'node:assert/strict'
import test from 'node:test'
import { needsApi, openWith } from './read.mjs'

test('APIs are tried only for failed, refused, challenged, or client-rendered pages', () => {
  assert.equal(needsApi(undefined, undefined, new Error('network')), true)
  assert.equal(needsApi({ status: 403 }, { meta: {} }), true)
  assert.equal(needsApi({ status: 503 }, { meta: {} }), true)
  assert.equal(needsApi({ status: 200 }, { meta: { warning: 'challenge' } }), true)
  assert.equal(needsApi({ status: 200 }, { meta: { warning: 'needs_js', words: 0 } }), true)
  assert.equal(needsApi({ status: 200 }, { meta: { words: 79 } }), true)
  assert.equal(needsApi({ status: 200 }, { meta: { warning: 'cut', words: 500 } }), false)
  assert.equal(needsApi({ status: 200 }, { meta: { words: 80 } }), false)
})

test('open replaces an unusable page through a known API', async () => {
  const direct = { url: 'https://example.com/article', status: 403, kind: 'html', html: Buffer.from('blocked'), ms: 12 }
  const calls = []
  const r = await openWith('https://example.com/article', true, {
    fetchPage: async () => direct,
    fetchApi: async (url) => {
      calls.push(url)
      return { html: '<article>recovered</article>', via: 'public.example API' }
    },
    readPage: async (page, _title, bias) =>
      page === direct
        ? { meta: { warning: 'challenge', words: 1 }, markdown: 'blocked' }
        : { meta: { words: 120 }, markdown: 'recovered', bias },
  })
  assert.equal(calls[0], direct.url)
  assert.equal(r.page.via, 'public.example API')
  assert.equal(r.result.markdown, 'recovered')
})

test('open accepts the first substantive public copy and rejects challenge copies', async () => {
  const direct = { url: 'https://example.com/blocked', status: 403, kind: 'html', html: Buffer.from('blocked') }
  const challenge = { url: direct.url, status: 200, kind: 'html', html: Buffer.from('challenge'), via: 'first copy' }
  const garbled = { url: direct.url, status: 200, kind: 'html', html: Buffer.from('garbled'), via: 'second copy' }
  const article = { url: direct.url, status: 200, kind: 'html', html: Buffer.from('article'), via: 'third copy' }
  const r = await openWith(direct.url, true, {
    fetchPage: async () => direct,
    fetchApi: async () => undefined,
    renderBrowser: async () => undefined,
    fetchCopies: async function* () {
      yield challenge
      yield garbled
      yield article
    },
    readPage: async (page) => {
      if (page === direct) return { meta: { warning: 'challenge', words: 1 }, markdown: 'blocked' }
      if (page === challenge)
        return {
          meta: { words: 124 },
          markdown: `# Example site\n\nVerify you are human\n\n${'diagnostic filler '.repeat(123)}`,
        }
      if (page === garbled)
        return { meta: { words: 120 }, markdown: `${'useful text '.repeat(60)}${'â€™ '.repeat(8)}${'ï¿½ '.repeat(8)}` }
      return { meta: { words: 120 }, markdown: 'article' }
    },
  })
  assert.equal(r.page.via, 'third copy')
  assert.equal(r.result.markdown, 'article')
})

test('open races archive copies with Lightpanda and cancels the loser', async () => {
  const direct = { url: 'https://example.com/client', status: 200, kind: 'html', html: Buffer.from('shell') }
  const browser = { url: direct.url, status: 200, kind: 'html', html: Buffer.from('rendered'), via: 'lightpanda' }
  let archiveAborted = false
  const r = await openWith(direct.url, true, {
    fetchPage: async () => direct,
    fetchApi: async () => undefined,
    fetchCopies: async function* (_url, _request, signal) {
      await new Promise((ok, no) => {
        const timer = setTimeout(ok, 200)
        signal.addEventListener(
          'abort',
          () => {
            clearTimeout(timer)
            archiveAborted = true
            no(signal.reason)
          },
          { once: true },
        )
      })
    },
    renderBrowser: async () => browser,
    readPage: async (page) =>
      page === direct
        ? { meta: { warning: 'needs_js', words: 0 }, markdown: '' }
        : { meta: { words: 120 }, markdown: 'rendered article' },
  })
  assert.equal(r.page.via, 'lightpanda')
  assert.equal(r.result.markdown, 'rendered article')
  assert.equal(archiveAborted, true)
})

test('open preserves a direct short result when no adapter applies', async () => {
  const page = { url: 'https://example.com/note', status: 200, kind: 'html', html: Buffer.from('short') }
  const result = { meta: { words: 10 }, markdown: 'short' }
  const r = await openWith(page.url, true, {
    fetchPage: async () => page,
    fetchApi: async () => undefined,
    fetchCopies: async function* () {},
    renderBrowser: async () => undefined,
    readPage: async () => result,
  })
  assert.deepEqual(r, { page, result })
})

test('open rethrows the original network error when no adapter applies', async () => {
  const original = new Error('network failed')
  await assert.rejects(
    openWith('https://example.com/missing', true, {
      fetchPage: async () => {
        throw original
      },
      fetchApi: async () => undefined,
      fetchCopies: async function* () {},
      renderBrowser: async () => undefined,
      readPage: async () => assert.fail('no page to read'),
    }),
    (error) => error === original,
  )
})

test('a saved copy of an error page is not a usable copy', async () => {
  const words = 'menu '.repeat(100)
  const direct = { status: 404, url: 'https://example.com/gone', kind: 'html', html: Buffer.from('') }
  const copy = (markdown) => ({ status: 200, url: direct.url, via: 'archive', markdown })
  const { page } = await openWith(direct.url, true, {
    fetchPage: async () => direct,
    fetchApi: async () => {},
    renderBrowser: async () => {},
    fetchCopies: async function* () {
      yield copy(
        `${'[A guide in the menu](https://example.com/guide)\n\n'.repeat(60)}\n\n### Page not found\n\n${words}`,
      )
      yield copy(`# The page\n\n${words}`)
    },
    readPage: async (p) => ({ markdown: p.markdown || '', meta: { words: p.markdown ? 100 : 0 } }),
  })
  assert.equal(page.markdown.startsWith('# The page'), true)
})
