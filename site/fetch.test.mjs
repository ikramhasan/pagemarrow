import assert from 'node:assert/strict'
import { EventEmitter } from 'node:events'
import http from 'node:http'
import http2 from 'node:http2'
import https from 'node:https'
import { Readable } from 'node:stream'
import test from 'node:test'
import zlib from 'node:zlib'
import { getData, getPage, isPrivate, jar, normalise } from './fetch.mjs'

test('private addresses are recognised', () => {
  for (const ip of [
    '127.0.0.1',
    '10.0.0.1',
    '172.16.3.4',
    '192.168.1.1',
    '169.254.169.254',
    '100.64.0.1',
    '::1',
    'fd00::1',
    'fe80::1',
    '::ffff:127.0.0.1',
  ])
    assert.ok(isPrivate(ip), ip)
  for (const ip of ['8.8.8.8', '1.1.1.1', '2606:4700::1111']) assert.ok(!isPrivate(ip), ip)
})

test('private links are refused before connecting', async () => {
  for (const u of ['http://127.0.0.1/', 'http://[::1]/', 'http://0x7f.1/', 'http://2130706433/'])
    await assert.rejects(getPage(u), /private network/, u)
})

test('links are normalised', () => {
  assert.equal(normalise('example.com/a').href, 'https://example.com/a')
  assert.equal(normalise('https:/example.com').href, 'https://example.com/')
  assert.equal(normalise('https://example.com/a%C2%A0').href, 'https://example.com/a')
  assert.equal(normalise('https://example.com/a%20b/%20?q=1%20').href, 'https://example.com/a%20b/?q=1%20')
  assert.throws(() => normalise('localhost'), /public link/)
  assert.throws(() => normalise('not a link'))
})

/** What getPage makes of one response. Only the connection is redirected, to a local server. */
async function served(t, headers, body) {
  const s = http.createServer((_, r) => r.writeHead(200, { 'content-type': 'text/html', ...headers }).end(body))
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok))
  const get = http.get
  t.mock.method(http, 'get', (_, o, ok) =>
    get({ ...o, lookup: undefined, host: '127.0.0.1', port: s.address().port }, ok),
  )
  try {
    return (await getPage('http://example.com/')).html.toString()
  } finally {
    t.mock.restoreAll()
    s.close()
  }
}
const html = `<p>${Array.from({ length: 20000 }, (_, i) => i).join(' ')}</p>`

test('large headers are accepted, up to a limit', async (t) => {
  assert.equal(await served(t, { 'content-security-policy': 'a'.repeat(40000) }, html), html)
  await assert.rejects(served(t, { 'content-security-policy': 'a'.repeat(100000) }, html), /HPE_HEADER_OVERFLOW/)
})

test('compressed pages are read in full', async (t) => {
  const gz = zlib.gzipSync(html)
  // the same with a file name in the header
  const named = Buffer.concat([
    gz.subarray(0, 3),
    Buffer.from([8]),
    gz.subarray(4, 10),
    Buffer.from('a.html\0'),
    gz.subarray(10),
  ])
  const note = Buffer.from('\n<!-- made smaller by a plugin -->')
  for (const [enc, b] of [
    ['gzip', gz],
    ['gzip', Buffer.concat([gz, note])],
    ['x-gzip', Buffer.concat([named, note])],
    ['deflate', zlib.deflateSync(html)],
    ['deflate', zlib.deflateRawSync(html)],
    ['br', zlib.brotliCompressSync(html)],
  ])
    assert.equal(await served(t, { 'content-encoding': enc }, b), html, enc)
  const two = Buffer.concat([zlib.gzipSync('<p>one'), zlib.gzipSync(' two')])
  assert.equal(await served(t, { 'content-encoding': 'gzip' }, two), '<p>one two')
  await assert.rejects(served(t, { 'content-encoding': 'gzip' }, 'not compressed at all'), /Z_DATA_ERROR/)
})

test('the size limit counts decompressed bytes', async (t) => {
  const big = zlib.gzipSync(Buffer.alloc(21e6, 97))
  for (const b of [big, Buffer.concat([big, Buffer.from('\n<!-- -->')])])
    await assert.rejects(served(t, { 'content-encoding': 'gzip' }, b), /larger than 20 MB/)
})

/** Answer requests in turn with `replies`, each [status, headers, body] or an error code. Returns what was asked. */
function replies(t, list) {
  const asked = [],
    make = (u, o, ok) => {
      asked.push([u.href, o.headers.cookie])
      const x = list[Math.min(asked.length, list.length) - 1],
        r = new EventEmitter()
      r.destroy = (e) => e && r.emit('error', e)
      setImmediate(() => {
        if (typeof x === 'string') return r.emit('error', Object.assign(new Error(x), { code: x }))
        ok(Object.assign(Readable.from([Buffer.from(x[2] || '')]), { statusCode: x[0], headers: x[1] }))
      })
      return r
    }
  // These tests describe HTTP semantics independent of protocol. Make HTTPS exercise its HTTP/1.1 fallback.
  t.mock.method(http2, 'connect', () => {
    const session = new EventEmitter()
    session.close = () => {}
    session.destroy = () => {}
    session.request = () => {
      const stream = new EventEmitter()
      stream.destroy = () => {}
      setImmediate(() => stream.emit('error', Object.assign(new Error('no h2'), { code: 'ERR_HTTP2_STREAM_CANCEL' })))
      return stream
    }
    return session
  })
  t.mock.method(http, 'get', make)
  t.mock.method(https, 'get', make)
  return asked
}
const OK = [200, { 'content-type': 'text/html' }, '<p>fine']

test('immediate HTML redirect shells are followed', async (t) => {
  for (const [shell, target] of [
    ['<meta http-equiv="refresh" content="0; url=/new?a=1&amp;b=2">', 'https://example.com/new?a=1&b=2'],
    [
      '<meta name="robots" content="noindex"><noscript><meta http-equiv="refresh" content="0; url=../guide/start.html"></noscript><script>var target = "../guide/start.html"; window.location.replace(target)</script>',
      'https://example.com/guide/start.html',
    ],
    [
      '<meta name="robots" content="noindex"><script>var target = "../script-only/start.html"; window.location.replace(target)</script>',
      'https://example.com/script-only/start.html',
    ],
  ]) {
    const asked = replies(t, [[200, { 'content-type': 'text/html' }, shell], OK])
    assert.equal((await getPage('https://example.com/old/page.html')).html.toString(), '<p>fine')
    assert.equal(asked[1][0], target)
    t.mock.restoreAll()
  }
})

test('normal pages and delayed refreshes are not followed', async (t) => {
  const body =
    '<article><h1>Read this page</h1><p>Useful text.</p></article><meta http-equiv="refresh" content="5; url=/later">'
  const asked = replies(t, [[200, { 'content-type': 'text/html' }, body], OK])
  assert.equal((await getPage('https://example.com/article')).html.toString(), body)
  assert.equal(asked.length, 1)
})

test('script examples in real content are not treated as redirects', async (t) => {
  const body =
    '<article><h1>Client redirects</h1><pre>var target = "/example"; window.location.replace(target)</pre></article>'
  const asked = replies(t, [[200, { 'content-type': 'text/html' }, body], OK])
  assert.equal((await getPage('https://example.com/article')).html.toString(), body)
  assert.equal(asked.length, 1)
})

test('malformed immediate redirects leave the page readable', async (t) => {
  const body = '<meta http-equiv="refresh" content="0; url=http://[bad"><p>Still useful.</p>'
  replies(t, [[200, { 'content-type': 'text/html' }, body]])
  assert.equal((await getPage('https://example.com/article')).html.toString(), body)
})

test('HTTPS uses HTTP/2 and falls back when the origin only speaks HTTP/1.1', async (t) => {
  const asked = []
  t.mock.method(http2, 'connect', (origin, options) => {
    const session = new EventEmitter()
    session.close = () => {}
    session.destroy = () => {}
    session.request = (headers) => {
      asked.push({ origin, options, headers })
      const stream = Readable.from([Buffer.from('<p>over h2')])
      setImmediate(() => stream.emit('response', { ':status': 200, 'content-type': 'text/html' }))
      return stream
    }
    return session
  })
  t.mock.method(https, 'get', () => assert.fail('HTTP/1.1 should not be used after an HTTP/2 response'))
  assert.equal((await getPage('https://example.com/a?b=1')).html.toString(), '<p>over h2')
  assert.equal(asked[0].origin, 'https://example.com')
  assert.equal(asked[0].headers[':path'], '/a?b=1')
  assert.equal(asked[0].headers[':method'], 'GET')
  assert.equal(typeof asked[0].options.lookup, 'function')

  t.mock.restoreAll()
  const fallback = replies(t, [OK])
  assert.equal((await getPage('https://example.com/fallback')).html.toString(), '<p>fine')
  assert.equal(fallback.length, 1)
})

test('a server that hangs up on HTTP/2 is asked over HTTP/1.1', async (t) => {
  const asked = replies(t, [OK])
  let sessions = 0
  http2.connect.mock.mockImplementation(() => {
    sessions++
    const stream = Object.assign(new EventEmitter(), { destroy() {} })
    setImmediate(() => stream.emit('error', Object.assign(new Error('read ECONNRESET'), { code: 'ECONNRESET' })))
    return Object.assign(new EventEmitter(), { close() {}, destroy() {}, request: () => stream })
  })
  assert.equal((await getPage('https://example.com/')).html.toString(), '<p>fine')
  assert.deepEqual([sessions, asked.length], [1, 1])
})

test('a server that closes HTTP/2 without a word is asked over HTTP/1.1', { timeout: 2000 }, async (t) => {
  const asked = replies(t, [OK])
  http2.connect.mock.mockImplementation(() => {
    const stream = Object.assign(new EventEmitter(), { destroy() {} })
    setImmediate(() => stream.emit('close'))
    return Object.assign(new EventEmitter(), { close() {}, destroy() {}, request: () => stream })
  })
  assert.equal((await getPage('https://example.com/')).html.toString(), '<p>fine')
  assert.equal(asked.length, 1)
})

test('a page that redirects to itself over HTTP/2 is asked over HTTP/1.1', async (t) => {
  const asked = replies(t, [OK])
  let sessions = 0
  http2.connect.mock.mockImplementation(() => {
    sessions++
    const stream = Readable.from([])
    setImmediate(() => stream.emit('response', { ':status': 301, location: 'https://example.com/a/' }))
    return Object.assign(new EventEmitter(), { close() {}, destroy() {}, request: () => stream })
  })
  assert.equal((await getPage('https://example.com/a')).html.toString(), '<p>fine')
  assert.deepEqual([sessions, asked.length], [2, 1])
})

test('passing failures are tried once more, refusals are not', async (t) => {
  for (const [first, n] of [
    ['ECONNRESET', 2],
    [[503, {}], 2],
    [[429, { 'retry-after': '0' }], 2],
    [[429, {}], 1],
    [[429, { 'retry-after': '60' }], 1],
    [[403, {}], 1],
  ]) {
    const asked = replies(t, [first, OK])
    const p = await getPage('https://example.com/')
    assert.equal(asked.length, n, JSON.stringify(first))
    assert.equal(p.status, n === 2 ? 200 : first[0])
    t.mock.restoreAll()
  }
  const asked = replies(t, ['ECONNRESET'])
  await assert.rejects(getPage('https://example.com/'), /ECONNRESET/)
  assert.equal(asked.length, 2)
})

test('aborting during retry backoff stops before another request', async (t) => {
  const asked = replies(t, [[503, { 'retry-after': '1', 'content-type': 'application/json' }, '{}'], OK])
  const controller = new AbortController(),
    started = performance.now()
  setTimeout(() => controller.abort(), 20)
  await assert.rejects(getData('https://example.com/data', controller.signal))
  assert.ok(performance.now() - started < 300)
  assert.equal(asked.length, 1)
})

test('www is tried when the bare name does not work', async (t) => {
  const asked = replies(t, ['ERR_TLS_CERT_ALTNAME_INVALID', OK])
  assert.equal((await getPage('https://example.com/a?b')).url, 'https://www.example.com/a?b')
  assert.equal(asked.length, 2)
  t.mock.restoreAll()
  const again = replies(t, ['ERR_TLS_CERT_ALTNAME_INVALID'])
  await assert.rejects(getPage('https://www.example.com/'), /ALTNAME/)
  assert.equal(again.length, 1)
})

test('cookies last for one chain of redirects', async (t) => {
  const asked = replies(t, [[302, { location: '/b', 'set-cookie': ['a=1; Path=/', 'x=2; Domain=other.com'] }], OK])
  await getPage('https://example.com/a')
  assert.deepEqual(asked[1], ['https://example.com/b', 'a=1'])
  const j = jar()
  j.store(new URL('https://a.example.com/'), ['s=1; Secure; Domain=example.com', 'h=2', 'c=3; Domain=com'])
  assert.equal(j.header(new URL('https://b.example.com/')), 's=1')
  assert.equal(j.header(new URL('http://a.example.com/')), 'h=2')
  assert.equal(j.header(new URL('https://notexample.com/')), '')
})

test('API data uses the same size, redirect, and private-network protections', async (t) => {
  let asked = replies(t, [[200, { 'content-type': 'application/json' }, '{"ok":true}']])
  const data = await getData('https://api.example.com/value')
  assert.equal(data.body.toString(), '{"ok":true}')
  assert.equal(data.status, 200)
  assert.equal(asked.length, 1)

  t.mock.restoreAll()
  asked = replies(t, [[200, { 'content-type': 'text/x-ndjson' }, '{"one":1}\n{"two":2}\n']])
  assert.match((await getData('https://api.example.com/records')).body.toString(), /"two":2/)
  assert.equal(asked.length, 1)

  t.mock.restoreAll()
  asked = replies(t, [[302, { location: 'http://127.0.0.1/secret' }]])
  await assert.rejects(getData('https://api.example.com/redirect'), /private network/)
  assert.equal(asked.length, 1)
})

test('PDF and text files are told apart from pages', async (t) => {
  const kind = async (type, body) => {
    replies(t, [[200, { 'content-type': type }, body]])
    const p = await getPage('https://example.com/f')
    t.mock.restoreAll()
    return p.kind
  }
  assert.equal(await kind('application/pdf', '%PDF-1.4 x'), 'pdf')
  assert.equal(await kind('application/octet-stream', '%PDF-1.4 x'), 'pdf')
  assert.equal(await kind('text/markdown', '# Title'), 'text')
  assert.equal(await kind('text/plain', '<!doctype html><p>x'), 'html')
  await assert.rejects(kind('application/octet-stream', 'MZ'), /not a web page/)
  await assert.rejects(kind('application/json', '{}'), /not a web page/)
})
