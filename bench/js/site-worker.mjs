import { workerData as d, parentPort } from 'node:worker_threads'

console.log = console.warn = console.error = () => {}

import { Defuddle } from 'defuddle/node'
import { parseHTML } from 'linkedom'

const run = (markdown) => Defuddle(parseHTML(d.html).document, d.url, { markdown, useAsync: false }) // useAsync would call third-party services
await run(true) // warm-up, so the timing is not about module loading
const t = performance.now()
const m = await run(true)
const ms = performance.now() - t
const h = await run(false)
parentPort.postMessage({ ms, markdown: m.content || '', html: h.content || '', title: m.title, words: m.wordCount })
