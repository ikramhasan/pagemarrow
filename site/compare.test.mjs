import assert from 'node:assert/strict'
import test from 'node:test'
import { available, comparer } from './compare.mjs'
import { assertPublic } from './fetch.mjs'

const env = { TINYFISH_API_KEY: 'tf-key', TAVILY_API_KEY: 'tv-key' }
const LINK = 'https://example.com/a'
const setup = (answer, more = {}) => {
  const calls = []
  const compare = comparer({
    env,
    check: async () => {},
    request: async (api, o) => {
      calls.push({ api, headers: o.headers, body: JSON.parse(o.body) })
      return answer(calls.length)
    },
    ...more,
  })
  return { calls, compare }
}

test('TinyFish and Tavily are asked in their own way and read into the same shape', async () => {
  const tf = setup(() => Response.json({ results: [{ url: LINK, text: '# Hi\n\nthere' }], errors: [] }))
  const a = await tf.compare('tinyfish', 'https://me:secret@example.com/a#part')
  assert.equal(a.markdown, '# Hi\n\nthere')
  assert.match(a.html, /<h1>Hi<\/h1>\s*<p>there<\/p>/)
  assert.equal(tf.calls[0].api, 'https://api.fetch.tinyfish.ai')
  assert.equal(tf.calls[0].headers['x-api-key'], 'tf-key')
  assert.deepEqual(tf.calls[0].body.urls, [LINK])

  const tv = setup(() => Response.json({ results: [{ url: LINK, raw_content: 'text' }], failed_results: [] }))
  assert.equal((await tv.compare('tavily', LINK)).markdown, 'text')
  assert.equal(tv.calls[0].api, 'https://api.tavily.com/extract')
  assert.equal(tv.calls[0].headers.authorization, 'Bearer tv-key')
  assert.deepEqual(tv.calls[0].body.urls, [LINK])
})

test('an answer is paid for once, a failure is asked again', async () => {
  let time = 0
  const ok = setup(() => Response.json({ results: [{ raw_content: 'text' }] }), { now: () => time })
  await Promise.all([ok.compare('tavily', LINK), ok.compare('tavily', LINK)])
  await ok.compare('tavily', LINK)
  assert.equal(ok.calls.length, 1)
  time = 11 * 60_000
  await ok.compare('tavily', LINK)
  assert.equal(ok.calls.length, 2)

  const flaky = setup((n) =>
    n === 1 ? new Response('', { status: 429 }) : Response.json({ results: [{ raw_content: 'text' }] }),
  )
  await assert.rejects(flaky.compare('tavily', LINK), { user: true, message: /limiting requests/ })
  assert.equal((await flaky.compare('tavily', LINK)).markdown, 'text')
})

test('failures say what happened and never show the key', async () => {
  const cases = [
    [() => new Response('tv-key', { status: 401 }), /did not accept the API key/],
    [() => new Response('', { status: 432 }), /used up its quota/],
    [() => new Response('', { status: 500 }), /answered with error 500/],
    [() => Response.json({ results: [], failed_results: [{ error: 'Blocked' }] }), /could not read this page: Blocked/],
    [() => Response.json({}), /could not read this page\./],
    [() => new Response('not json'), /Could not reach Tavily/],
    [() => Promise.reject(new TypeError('tv-key')), /Could not reach Tavily/],
  ]
  for (const [answer, message] of cases)
    await assert.rejects(setup(answer).compare('tavily', LINK), (e) => {
      assert.match(e.message, message)
      assert.ok(e.user && !e.message.includes('tv-key'))
      return true
    })
})

test('only services with a key are offered', () => {
  assert.deepEqual(available(env), ['tinyfish', 'tavily'])
  assert.deepEqual(available({ TINYFISH_API_KEY: ' ', TAVILY_API_KEY: 'k' }), ['tavily'])
  assert.deepEqual(available({}), [])
})

test('nothing is sent without a key, for an unknown service, or for a private address', async () => {
  const none = setup(() => assert.fail(), { env: {} })
  await assert.rejects(none.compare('tavily', LINK), /TAVILY_API_KEY/)
  const s = setup(() => assert.fail(), { check: assertPublic })
  await assert.rejects(s.compare('constructor', LINK), /No such service/)
  for (const u of ['http://192.168.1.1/', 'http://[::1]/', 'http://100.76.1.1:4177/'])
    await assert.rejects(s.compare('tavily', u), /private network/)
  assert.equal(s.calls.length, 0)
})
