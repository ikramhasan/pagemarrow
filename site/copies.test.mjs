import assert from 'node:assert/strict'
import test from 'node:test'
import { copyCandidates } from './copies.mjs'

const response = (value, status = 200, after) => ({
  status,
  after,
  body: Buffer.from(typeof value === 'string' ? value : JSON.stringify(value)),
})

async function collect(url, replies) {
  const asked = []
  const request = async (target) => {
    asked.push(target)
    const found = replies.find(([part]) => target.includes(part))
    if (!found) throw new Error(`unexpected request: ${target}`)
    const value = typeof found[1] === 'function' ? await found[1](target) : found[1]
    if (value instanceof Error) throw value
    return response(value, found[2])
  }
  const pages = []
  for await (const candidate of copyCandidates(url, request)) pages.push(candidate)
  return { asked, pages }
}

test('latest archive copies retain the original extraction URL', async () => {
  const url = 'https://blocked.example/article?a=1'
  const { asked, pages } = await collect(url, [
    [
      'archive.org/wayback/available',
      {
        archived_snapshots: {
          closest: {
            available: true,
            status: '200',
            url: 'http://web.archive.org/web/20260102030405/https://blocked.example/article?a=1',
          },
        },
      },
    ],
    ['20260102030405id_', '<article><h1>Archived copy</h1><p>Useful archived text.</p></article>'],
    ['arquivo.pt/wayback/cdx', ''],
    ['web.archive.org/cdx', [['timestamp', 'original']]],
  ])
  assert.ok(asked.some((x) => x.includes(encodeURIComponent(url))))
  assert.deepEqual(pages[0] && [pages[0].url, pages[0].status, pages[0].via], [url, 200, 'web.archive.org'])
})

test('archive metadata cannot substitute unrelated public content', async () => {
  const url = 'https://victim.example/article'
  const { asked, pages } = await collect(url, [
    [
      'archive.org/wayback/available',
      {
        archived_snapshots: {
          closest: {
            available: true,
            status: '200',
            url: 'https://unrelated.example/not-an-archive',
          },
        },
      },
    ],
    ['unrelated.example/not-an-archive', '<article>wrong latest copy with many useful-looking words</article>'],
    ['20200102030405id_/https://unrelated.example', '<article>wrong history copy with many words</article>'],
    ['20190102030405id_/https://unrelated.example', '<article>wrong alternate copy with many words</article>'],
    [
      'web.archive.org/cdx',
      [
        ['timestamp', 'original'],
        ['20200102030405', 'https://unrelated.example/article'],
      ],
    ],
    [
      'arquivo.pt/wayback/cdx',
      `${JSON.stringify({ timestamp: '20190102030405', url: 'https://unrelated.example/article' })}\n`,
    ],
  ])
  assert.deepEqual(pages, [])
  assert.ok(!asked.some((x) => x.includes('unrelated.example/not-an-archive')))
})

test('archive records must match the requested query', async () => {
  const url = 'https://victim.example/article?id=1'
  const { pages } = await collect(url, [
    [
      'archive.org/wayback/available',
      {
        archived_snapshots: {
          closest: {
            available: true,
            status: '200',
            url: 'https://web.archive.org/web/20200102030405/https://victim.example/article?id=2',
          },
        },
      },
    ],
    ['20200102030405id_/https://victim.example/article?id=2', '<article>wrong query</article>'],
    ['20190102030405id_/https://victim.example/article?id=2', '<article>wrong alternate query</article>'],
    [
      'web.archive.org/cdx',
      [
        ['timestamp', 'original'],
        ['20200102030405', 'https://victim.example/article?id=2'],
      ],
    ],
    [
      'arquivo.pt/wayback/cdx',
      `${JSON.stringify({ timestamp: '20190102030405', url: 'https://victim.example/article?id=2' })}\n`,
    ],
  ])
  assert.deepEqual(pages, [])
})

test('the provider layer does not multiply 429 retries', async () => {
  const url = 'https://blocked.example/rate-limit'
  let available = 0
  const request = async (target) => {
    if (target.includes('archive.org/wayback/available')) {
      available++
      return response({ archived_snapshots: {} }, 429, '0')
    }
    if (target.includes('arquivo.pt/wayback/cdx')) return response('')
    if (target.includes('web.archive.org/cdx')) return response([['timestamp', 'original']])
    throw new Error(`unexpected request: ${target}`)
  }
  for await (const _ of copyCandidates(url, request)) {
    assert.fail('no copy expected')
  }
  assert.equal(available, 1)
})

test('transient provider failures are retried once', async () => {
  const url = 'https://blocked.example/transient'
  let available = 0
  const request = async (target) => {
    if (target.includes('archive.org/wayback/available')) {
      if (++available === 1) throw new Error('Could not load the page (ECONNREFUSED).')
      return response({ archived_snapshots: {} })
    }
    if (target.includes('arquivo.pt/wayback/cdx')) return response('')
    if (target.includes('web.archive.org/cdx')) return response([['timestamp', 'original']])
    throw new Error(`unexpected request: ${target}`)
  }
  for await (const _ of copyCandidates(url, request)) {
    assert.fail('no copy expected')
  }
  assert.equal(available, 2)
})

test('external cancellation interrupts provider retry backoff', async () => {
  const url = 'https://blocked.example/cancel'
  let available = 0
  const request = async (target) => {
    if (target.includes('archive.org/wayback/available')) {
      available++
      return response({}, 503)
    }
    if (target.includes('arquivo.pt/wayback/cdx')) return response('')
    if (target.includes('web.archive.org/cdx')) return response([['timestamp', 'original']])
    throw new Error(`unexpected request: ${target}`)
  }
  const controller = new AbortController(),
    started = performance.now()
  setTimeout(() => controller.abort(), 20)
  for await (const _ of copyCandidates(url, request, controller.signal)) {
    assert.fail('no copy expected')
  }
  assert.ok(performance.now() - started < 200)
  assert.equal(available, 1)
})

test('older and alternate archive records are exposed as candidates', async () => {
  const url = 'https://example.com/old'
  const { pages } = await collect(url, [
    ['archive.org/wayback/available', { archived_snapshots: {} }],
    [
      'web.archive.org/cdx',
      [
        ['timestamp', 'original'],
        ['20200102030405', url],
        ['20210102030405', url],
      ],
    ],
    ['20200102030405id_', '<article>oldest</article>'],
    ['20210102030405id_', '<article>newer</article>'],
    [
      'arquivo.pt/wayback/cdx',
      `${JSON.stringify({ timestamp: '20190102030405', url, status: '200', mime: 'text/html' })}\n`,
    ],
    ['arquivo.pt/wayback/20190102030405id_', '<article>alternate</article>'],
  ])
  assert.deepEqual(pages.map((p) => p.via).sort(), ['arquivo.pt', 'web.archive.org', 'web.archive.org'].sort())
})
