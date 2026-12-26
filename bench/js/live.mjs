// Check the live links in bench/live-urls.tsv again and write down what happened.
// node bench/js/live.mjs [--all] [text in the address or result]   without --all only links that failed
import { readFileSync, writeFileSync } from 'node:fs'
import { open } from '../../site/read.mjs'

const FILE = new URL('../live-urls.tsv', import.meta.url),
  args = process.argv.slice(2),
  all = args.includes('--all'),
  part = args.find((x) => x !== '--all') || ''
const [head, ...rows] = readFileSync(FILE, 'utf8').trimEnd().split('\n')
const links = rows.map((r) => {
  const [url, result, words, checked, tinyfish, query] = r.split('\t')
  return { url, result, words, checked, tinyfish, query }
})
const save = () =>
  writeFileSync(
    FILE,
    `${[head, ...links.map((l) => [l.url, l.result, l.words, l.checked, l.tinyfish, l.query].join('\t'))].join('\n')}\n`,
  )
async function check(l) {
  l.words = ''
  try {
    const { page, result } = await open(l.url),
      { warning, words = 0 } = result.meta
    l.words = words
    if (page.status !== 200) l.result = `http ${page.status}`
    else if (warning && warning !== 'cut') l.result = warning
    else l.result = words >= 80 ? 'ok' : 'short'
  } catch (e) {
    l.result = e.message.replace(/\s+/g, ' ')
  }
  l.checked = new Date().toISOString().slice(0, 10)
}
// a site is asked by at most two at a time, with a pause in between
const hosts = new Map()
const todo = links.filter((l) => (all || l.result !== 'ok') && `${l.url} ${l.result}`.includes(part))
for (const l of todo) {
  const h = new URL(l.url).hostname.replace(/^(www|m)\./, '')
  hosts.set(h, [...(hosts.get(h) || []), l])
}
const queue = [...hosts.values()]
  .flatMap((q) => (q.length > 8 ? [0, 1].map((k) => q.filter((_, i) => i % 2 === k)) : [q]))
  .sort((a, b) => b.length - a.length)
await Promise.all(
  Array.from({ length: 32 }, async () => {
    for (let q = queue.shift(); q; q = queue.shift())
      for (const l of q) {
        await check(l)
        await new Promise((ok) => setTimeout(ok, 700))
      }
  }),
)
save()
const count = {}
for (const l of links) count[l.result] = (count[l.result] || 0) + 1
console.table(
  Object.entries(count)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 25),
)
process.exit(0)
