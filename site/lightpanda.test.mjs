import assert from 'node:assert/strict'
import test from 'node:test'
import { LightpandaPool, resolveLightpandaBinary } from './lightpanda.mjs'

const wait = (ms) => new Promise((ok) => setTimeout(ok, ms))

test('the official package supplies the browser unless explicitly overridden', () => {
  const asked = []
  const find = (explicit) => {
    asked.push(explicit)
    return explicit || '/bundled/lightpanda'
  }
  assert.equal(resolveLightpandaBinary({}, find), '/bundled/lightpanda')
  assert.equal(resolveLightpandaBinary({ LIGHTPANDA_BIN: '/custom/lightpanda' }, find), '/custom/lightpanda')
  assert.deepEqual(asked, [undefined, '/custom/lightpanda'])
})

test('missing optional platform packages disable the fallback cleanly', () => {
  assert.equal(
    resolveLightpandaBinary({}, () => {
      throw new Error('No Lightpanda binary found')
    }),
    undefined,
  )
})

test('the pool caps concurrent browser work', async () => {
  let active = 0,
    peak = 0,
    created = 0
  const pool = new LightpandaPool({
    size: 1,
    recyclePages: 20,
    createWorker: async () => {
      created++
      return {
        async render(url) {
          active++
          peak = Math.max(peak, active)
          await wait(20)
          active--
          return { url, html: Buffer.from(url) }
        },
        close() {},
      }
    },
  })
  const [a, b] = await Promise.all([pool.render('https://a.example'), pool.render('https://b.example')])
  assert.equal(a.url, 'https://a.example')
  assert.equal(b.url, 'https://b.example')
  assert.equal(peak, 1)
  assert.equal(created, 1)
  await pool.close()
})

test('workers are recycled after the configured page count', async () => {
  let created = 0,
    closed = 0
  const pool = new LightpandaPool({
    size: 1,
    recyclePages: 2,
    createWorker: async () => {
      const id = ++created
      return { render: async (url) => ({ url, id }), close: () => closed++ }
    },
  })
  assert.equal((await pool.render('https://one.example')).id, 1)
  assert.equal((await pool.render('https://two.example')).id, 1)
  assert.equal((await pool.render('https://three.example')).id, 2)
  assert.equal(created, 2)
  assert.equal(closed, 1)
  await pool.close()
})

test('closing during startup closes the newly created worker', async () => {
  let finishStart,
    closed = 0
  const starting = new Promise((ok) => (finishStart = ok))
  const worker = { render: async () => ({ ok: true }), close: () => closed++ }
  const pool = new LightpandaPool({
    size: 1,
    recyclePages: 20,
    createWorker: async () => {
      await starting
      return worker
    },
  })
  const rendering = pool.render('https://example.com')
  await wait(5)
  let closeSettled = false
  const closing = pool.close().then(() => (closeSettled = true))
  await wait(5)
  assert.equal(closeSettled, false)
  finishStart()
  await assert.rejects(rendering, /closed/)
  await closing
  assert.equal(closed, 1)
})

test('an aborted queued render never enters a worker', async () => {
  let release,
    calls = 0
  const held = new Promise((ok) => (release = ok))
  const pool = new LightpandaPool({
    size: 1,
    recyclePages: 20,
    createWorker: async () => ({
      async render(url) {
        calls++
        if (url.includes('first')) await held
        return { url }
      },
      close() {},
    }),
  })
  const first = pool.render('https://first.example')
  await wait(5)
  const controller = new AbortController()
  const second = pool.render('https://second.example', controller.signal)
  controller.abort(new Error('cancelled'))
  await assert.rejects(second, /cancelled/)
  release()
  await first
  assert.equal(calls, 1)
  await pool.close()
})
