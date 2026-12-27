// Optional, prewarmed Lightpanda fallback. Set LIGHTPANDA_BIN to the 1.0+ executable.
import { spawn } from 'node:child_process'
import { findBinary } from '@lightpanda/browser'
import WebSocket from 'ws'

const clamp = (value, fallback, min, max) => Math.min(max, Math.max(min, Number(value) || fallback))
const aborted = (signal) => signal?.reason || new Error('aborted')

class CdpClient {
  constructor(url) {
    this.ws = new WebSocket(url, { maxPayload: 128 * 1024 * 1024, perMessageDeflate: false })
    this.nextId = 1
    this.pending = new Map()
    this.closed = false
    this.ws.on('message', (raw) => {
      let message
      try {
        message = JSON.parse(raw.toString())
      } catch {
        return
      }
      if (!message.id) return
      const pending = this.pending.get(message.id)
      if (!pending) return
      this.pending.delete(message.id)
      clearTimeout(pending.timer)
      pending.cleanup()
      if (message.error) pending.no(new Error(`${pending.method}: ${message.error.message || 'CDP error'}`))
      else pending.ok(message.result)
    })
    const end = (error) => {
      if (this.closed) return
      this.closed = true
      for (const pending of this.pending.values()) {
        clearTimeout(pending.timer)
        pending.cleanup()
        pending.no(error instanceof Error ? error : new Error('Lightpanda connection closed'))
      }
      this.pending.clear()
    }
    this.ws.once('error', end)
    this.ws.once('close', () => end(new Error('Lightpanda connection closed')))
  }
  open(timeout = 3000) {
    if (this.ws.readyState === WebSocket.OPEN) return Promise.resolve()
    return new Promise((ok, no) => {
      const timer = setTimeout(() => no(new Error('Lightpanda CDP startup timed out')), timeout)
      this.ws.once('open', () => {
        clearTimeout(timer)
        ok()
      })
      this.ws.once('error', (e) => {
        clearTimeout(timer)
        no(e)
      })
    })
  }
  send(method, params = {}, sessionId, timeout = 7000, signal) {
    if (this.closed || this.ws.readyState !== WebSocket.OPEN)
      return Promise.reject(new Error('Lightpanda is not connected'))
    if (signal?.aborted) return Promise.reject(aborted(signal))
    const id = this.nextId++,
      message = { id, method, params }
    if (sessionId) message.sessionId = sessionId
    return new Promise((ok, no) => {
      const fail = (error) => {
          const pending = this.pending.get(id)
          if (!pending) return
          this.pending.delete(id)
          clearTimeout(pending.timer)
          pending.cleanup()
          no(error)
        },
        onAbort = () => fail(aborted(signal)),
        cleanup = () => signal?.removeEventListener('abort', onAbort),
        timer = setTimeout(() => fail(new Error(`${method} timed out`)), timeout)
      this.pending.set(id, { ok, no, timer, cleanup, method })
      signal?.addEventListener('abort', onAbort, { once: true })
      this.ws.send(JSON.stringify(message), (error) => error && fail(error))
    })
  }
  close() {
    if (!this.closed) this.ws.close()
  }
}

class LightpandaWorker {
  static async start({ binary, timeout, heapMb }) {
    const args = [
      'serve',
      '--host',
      '127.0.0.1',
      '--port',
      '0',
      '--cdp-max-connections',
      '1',
      '--disable-metrics',
      '--block-private-networks',
      '--load-resources',
      'none',
      '--http-max-response-size',
      String(20e6),
      '--http-connect-timeout',
      String(Math.min(timeout, 5000)),
      '--http-timeout',
      String(timeout),
      '--watchdog-ms',
      String(timeout),
      '--v8-max-heap-mb',
      String(heapMb),
      '--log-level',
      'error',
    ]
    const child = spawn(binary, args, { stdio: ['ignore', 'ignore', 'pipe'] })
    let log = ''
    const address = await new Promise((ok, no) => {
      const timer = setTimeout(() => {
        child.kill('SIGKILL')
        no(new Error(`Lightpanda did not start${log ? `: ${log.slice(-300)}` : ''}`))
      }, 5000)
      child.once('error', (e) => {
        clearTimeout(timer)
        no(e)
      })
      child.once('exit', (code) => {
        clearTimeout(timer)
        no(new Error(`Lightpanda exited during startup (${code})${log ? `: ${log.slice(-300)}` : ''}`))
      })
      child.stderr.on('data', (chunk) => {
        log = (log + chunk).slice(-2000)
        const match = /address=(127\.0\.0\.1:\d+)/.exec(log)
        if (!match) return
        clearTimeout(timer)
        ok(match[1])
      })
    })
    const cdp = new CdpClient(`ws://${address}/`)
    try {
      await cdp.open()
      const version = await cdp.send('LP.version', {}, undefined, 2000)
      if (!/^1\./.test(version.version || ''))
        throw new Error(`Lightpanda 1.x is required, found ${version.version || 'unknown'}`)
    } catch (e) {
      child.kill('SIGKILL')
      throw e
    }
    child.unref()
    child.stderr.unref?.()
    return new LightpandaWorker(child, cdp, timeout)
  }
  constructor(child, cdp, timeout) {
    this.child = child
    this.cdp = cdp
    this.timeout = timeout
    this.dead = false
    child.once('exit', () => {
      this.dead = true
      cdp.close()
    })
  }
  async render(url, signal) {
    if (this.dead) throw new Error('Lightpanda worker stopped')
    const started = performance.now()
    let browserContextId, targetId, sessionId
    try {
      ;({ browserContextId } = await this.cdp.send('Target.createBrowserContext', {}, undefined, 2000, signal))
      ;({ targetId } = await this.cdp.send(
        'Target.createTarget',
        { url: 'about:blank', browserContextId },
        undefined,
        2000,
        signal,
      ))
      ;({ sessionId } = await this.cdp.send(
        'Target.attachToTarget',
        { targetId, flatten: true },
        undefined,
        2000,
        signal,
      ))
      await this.cdp.send('Page.enable', {}, sessionId, 2000, signal)
      await this.cdp.send('Page.navigate', { url }, sessionId, this.timeout, signal)
      await this.cdp.send(
        'LP.waitUntil',
        { until: 'settled', timeout: this.timeout },
        sessionId,
        this.timeout + 1000,
        signal,
      )
      const status = await this.cdp.send('LP.getPageStatus', {}, sessionId, 2000, signal)
      const dump = await this.cdp.send('LP.dump', { format: 'html', maxBytes: 20e6 }, sessionId, 3000, signal)
      return {
        url: status.url || url,
        status: status.httpStatus || 0,
        kind: 'html',
        html: Buffer.from(dump.content || ''),
        via: 'lightpanda',
        challenge: status.botChallenge || status.resourceChallenge,
        ms: performance.now() - started,
      }
    } finally {
      if (this.cdp.closed) this.dead = true
      if (targetId) await this.cdp.send('Target.closeTarget', { targetId }, undefined, 1000).catch(() => {})
      if (browserContextId)
        await this.cdp.send('Target.disposeBrowserContext', { browserContextId }, undefined, 1000).catch(() => {})
    }
  }
  async close() {
    this.dead = true
    this.cdp.close()
    if (this.child.exitCode === null) {
      const exited = new Promise((ok) => this.child.once('exit', ok))
      this.child.kill('SIGTERM')
      await Promise.race([exited, new Promise((ok) => setTimeout(ok, 1000))])
      if (this.child.exitCode === null) {
        this.child.kill('SIGKILL')
        await Promise.race([exited, new Promise((ok) => setTimeout(ok, 200))])
      }
    }
  }
  closeSync() {
    this.dead = true
    if (this.child.exitCode === null) this.child.kill('SIGKILL')
  }
}

export class LightpandaPool {
  constructor({ size = 1, recyclePages = 20, idleMs = 30_000, createWorker }) {
    this.size = size
    this.recyclePages = recyclePages
    this.idleMs = idleMs
    this.createWorker = createWorker
    this.slots = []
    this.waiters = []
    this.closed = false
    this.idleTimer = undefined
  }
  async acquire(signal) {
    if (signal?.aborted) throw aborted(signal)
    for (;;) {
      if (this.closed) throw new Error('Lightpanda pool is closed')
      const idle = this.slots.find((slot) => !slot.busy && slot.worker)
      if (idle) {
        idle.busy = true
        return idle
      }
      if (this.slots.length < this.size) {
        const slot = { busy: true, pages: 0, worker: undefined, starting: undefined, closing: false }
        this.slots.push(slot)
        try {
          slot.starting = Promise.resolve().then(() => this.createWorker())
          const worker = await slot.starting
          if (this.closed || signal?.aborted) {
            if (!slot.closing) await worker.close()
            const i = this.slots.indexOf(slot)
            if (i >= 0) this.slots.splice(i, 1)
            this.wake()
            throw this.closed ? new Error('Lightpanda pool is closed') : aborted(signal)
          }
          slot.worker = worker
          slot.starting = undefined
          return slot
        } catch (e) {
          const i = this.slots.indexOf(slot)
          if (i >= 0) this.slots.splice(i, 1)
          this.wake()
          throw e
        }
      }
      await new Promise((ok, no) => {
        const wake = () => {
            signal?.removeEventListener('abort', cancel)
            ok()
          },
          cancel = () => {
            const i = this.waiters.indexOf(wake)
            if (i >= 0) this.waiters.splice(i, 1)
            no(aborted(signal))
          }
        this.waiters.push(wake)
        signal?.addEventListener('abort', cancel, { once: true })
      })
      if (signal?.aborted) throw aborted(signal)
    }
  }
  wake() {
    this.waiters.shift()?.()
  }
  armIdle() {
    clearTimeout(this.idleTimer)
    if (!this.idleMs || this.slots.some((slot) => slot.busy)) return
    this.idleTimer = setTimeout(() => this.close(), this.idleMs)
    this.idleTimer.unref()
  }
  async render(url, signal) {
    clearTimeout(this.idleTimer)
    const slot = await this.acquire(signal)
    try {
      return await slot.worker.render(url, signal)
    } finally {
      slot.pages++
      const recycle = slot.pages >= this.recyclePages || slot.worker.dead
      if (recycle) {
        this.slots.splice(this.slots.indexOf(slot), 1)
        await slot.worker.close()
      } else slot.busy = false
      this.wake()
      this.armIdle()
    }
  }
  async close() {
    if (this.closed) return
    this.closed = true
    clearTimeout(this.idleTimer)
    const error = new Error('Lightpanda pool is closed')
    while (this.waiters.length) this.waiters.shift()(error)
    const slots = this.slots.splice(0)
    for (const slot of slots) slot.closing = true
    await Promise.allSettled(
      slots.map(async (slot) => {
        const worker = slot.worker || (await slot.starting?.catch(() => undefined))
        if (worker) await worker.close()
      }),
    )
  }
  closeSync() {
    this.closed = true
    clearTimeout(this.idleTimer)
    for (const slot of this.slots) slot.worker?.closeSync?.()
    this.slots.length = 0
  }
}

let pool
let unavailable = false
let binaryChecked = false
let resolvedBinary
export function resolveLightpandaBinary(env = process.env, locate = findBinary) {
  try {
    return locate(env.LIGHTPANDA_BIN)
  } catch {
    return
  }
}
function configuredPool() {
  if (unavailable) return
  if (!binaryChecked) {
    binaryChecked = true
    resolvedBinary = resolveLightpandaBinary()
  }
  const binary = resolvedBinary
  if (!binary) return
  if (pool && !pool.closed) return pool
  const timeout = clamp(process.env.LIGHTPANDA_TIMEOUT_MS, 7000, 1000, 30_000),
    heapMb = clamp(process.env.LIGHTPANDA_HEAP_MB, 256, 32, 2048)
  pool = new LightpandaPool({
    size: clamp(process.env.LIGHTPANDA_POOL, 1, 1, 4),
    recyclePages: clamp(process.env.LIGHTPANDA_RECYCLE_PAGES, 20, 1, 1000),
    idleMs: clamp(process.env.LIGHTPANDA_IDLE_MS, 30_000, 1000, 600_000),
    createWorker: () => LightpandaWorker.start({ binary, timeout, heapMb }),
  })
  return pool
}

/** Render a public URL with the optional Lightpanda pool, or return undefined when it is not configured. */
export async function renderWithLightpanda(url, signal) {
  const current = configuredPool()
  if (!current) return
  try {
    return await current.render(url, signal)
  } catch (e) {
    if (/ENOENT|EACCES|did not start|exited during startup/.test(e.message)) unavailable = true
    throw e
  }
}

export async function closeLightpanda() {
  const current = pool
  pool = undefined
  if (current) await current.close()
}

process.once('exit', () => pool?.closeSync())
