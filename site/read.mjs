// What getPage found, as Markdown and HTML
import { createRequire } from 'node:module'
import { fromApi } from './api.mjs'
import { getPage, normalise } from './fetch.mjs'
import { markdown, readPdf } from './pdf.mjs'

const pagemarrow = createRequire(import.meta.url)('../bindings/node')
pagemarrow.extract('<p>warm up</p>')
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')

/** Fetch and read a link. A site that refuses its page is asked through its open API, where it has one. */
export async function open(url, title = true) {
  let page, err
  try {
    page = await getPage(url)
  } catch (e) {
    err = e
  }
  const result = page && (await read(page, title))
  if (err || page.status === 403 || page.status === 429 || result.meta.warning === 'challenge') {
    const t = performance.now(),
      r = await fromApi(page?.url || normalise(url).href).catch(() => {})
    if (r) {
      const p = {
        url: page?.url || normalise(url).href,
        status: 200,
        kind: 'html',
        html: Buffer.from(r.html),
        via: r.via,
      }
      p.ms = (page?.ms || 0) + performance.now() - t
      // all of it is content
      return { page: p, result: await read(p, title, 9) }
    }
  }
  if (err) throw err
  return { page, result }
}
export async function read(p, title = true, recallBias = 0) {
  const t = performance.now()
  if (p.kind === 'pdf') {
    const { blocks, ...meta } = await readPdf(p.body)
    const html = blocks.map((b) => (b.level ? `<h${b.level}>${esc(b.text)}</h${b.level}>` : `<p>${esc(b.text)}</p>`))
    return {
      ms: performance.now() - t,
      markdown: markdown(blocks),
      html: html.join('\n'),
      meta: { ...meta, url: p.url },
    }
  }
  if (p.kind === 'text') {
    const s = p.body.toString('utf8').replace(/^\uFEFF/, '')
    const meta = { url: p.url, words: s.split(/\s+/).filter(Boolean).length }
    return { ms: performance.now() - t, markdown: s, html: `<pre>${esc(s)}</pre>`, meta }
  }
  const o = { url: p.url, title, recallBias },
    { content, ...meta } = pagemarrow.extract(p.html, o),
    ms = performance.now() - t
  return { ms, markdown: content, html: pagemarrow.extract(p.html, { ...o, format: 'html' }).content, meta }
}
