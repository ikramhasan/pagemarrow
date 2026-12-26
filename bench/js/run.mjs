import fs from 'node:fs'
import rl from 'node:readline'

const e = process.argv[2]
let fn
console.log = console.warn = console.error = console.info = console.debug = () => {}
if (e === 'defuddle') {
  const { Defuddle } = await import('defuddle/node')
  const { parseHTML } = await import('linkedom')
  fn = async (h, u) => ({
    md: (await Defuddle(parseHTML(h).document, u || undefined, { markdown: true, useAsync: false })).content,
  })
} else if (e.startsWith('readability')) {
  const { Readability } = await import('@mozilla/readability')
  const T = (await import('turndown')).default
  const td = new T({ headingStyle: 'atx', codeBlockStyle: 'fenced' })
  if (e.endsWith('jsdom')) {
    const { JSDOM, VirtualConsole } = await import('jsdom')
    fn = (h, u) => {
      const w = new JSDOM(h, { url: u || 'http://x.com/', virtualConsole: new VirtualConsole() })
      const a = new Readability(w.window.document).parse()
      const md = td.turndown(a?.content || '')
      w.window.close()
      return { md }
    }
  } else {
    const { parseHTML } = await import('linkedom')
    fn = (h, u) => {
      const a = new Readability(parseHTML(h).document).parse()
      return { md: td.turndown(a?.content || '') }
    }
  }
} else if (e === 'webforai') {
  const { htmlToMarkdown } = await import('webforai')
  fn = (h, u) => ({ md: htmlToMarkdown(h, u ? { url: u } : {}) })
} else if (e === 'turndown') {
  const T = (await import('turndown')).default
  const td = new T()
  td.remove(['script', 'style', 'noscript'])
  fn = (h) => ({ md: td.turndown(h) })
} else if (e === 'node-html-markdown') {
  const { NodeHtmlMarkdown } = await import('node-html-markdown')
  fn = (h) => ({ md: NodeHtmlMarkdown.translate(h) })
}
for await (const l of rl.createInterface({ input: process.stdin })) {
  const q = JSON.parse(l)
  const h = fs.readFileSync(q.path, 'utf8')
  let r = {},
    er,
    ms = 9e9
  for (let k = 0; k < (+process.env.REP || 1); k++) {
    const t = performance.now()
    try {
      r = await fn(h, q.url)
    } catch (x) {
      er = String(x).slice(0, 200)
    }
    ms = Math.min(ms, performance.now() - t)
  }
  process.stdout.write(JSON.stringify({ id: q.id, ms, md: r.md || '', ...(er ? { error: er } : {}) }) + '\n')
}
