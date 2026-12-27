// Check the live links in bench/live-urls.tsv again and write down what happened.
// node bench/js/live.mjs [--all] [text in the address or result]   without --all only links that failed
// node bench/js/live.mjs --sample   the links in live-sample.txt, which all worked before; changes no file
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs'
import { open } from '../../site/read.mjs'

const FILE = new URL('../live-urls.tsv', import.meta.url),
  args = process.argv.slice(2),
  all = args.includes('--all'),
  part = args.find((x) => !x.startsWith('--')) || ''
const [head, ...rows] = readFileSync(FILE, 'utf8').trimEnd().split('\n')
const links = rows.map((r) => {
  const [url, result, words, checked, tinyfish, tavily, query] = r.split('\t')
  return { url, result, words, checked, tinyfish, tavily, query }
})
const save = () =>
  writeFileSync(
    FILE,
    `${[head, ...links.map((l) => [l.url, l.result, l.words, l.checked, l.tinyfish, l.tavily, l.query].join('\t'))].join('\n')}\n`,
  )
async function check(l) {
  l.words = l.got = ''
  try {
    const { page, result } = await open(l.url),
      { warning, words = 0 } = result.meta
    l.words = words
    l.got = words < 40 ? `${result.meta.title || ''}: ${result.markdown}`.replace(/[\s|<>`]+/g, ' ').slice(0, 120) : ''
    if (page.status !== 200) l.result = `http ${page.status}`
    else if (warning && warning !== 'cut') l.result = warning
    else l.result = words >= 80 ? 'ok' : 'short'
  } catch (e) {
    l.result = e.message.replace(/\s+/g, ' ')
  }
  l.checked = new Date().toISOString().slice(0, 10)
}
// a site is asked by at most two at a time, with a pause in between
async function checkAll(todo) {
  const hosts = new Map()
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
}
if (args.includes('--sample')) process.exit(await sample())
await checkAll(links.filter((l) => (all || l.result !== 'ok') && `${l.url} ${l.result}`.includes(part)))
save()
const count = {}
for (const l of links) count[l.result] = (count[l.result] || 0) + 1
console.table(
  Object.entries(count)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 25),
)
process.exit(0)

/** Links that worked before and do not now, after two more tries. Returns the exit code. */
async function sample() {
  const LIMIT = { reading: 0.02, fetching: 0.1 } // share of the sample that may fail
  const list = readFileSync(new URL('../live-sample.txt', import.meta.url), 'utf8')
    .trim()
    .split('\n')
  const known = new Map(links.map((l) => [l.url, l])),
    todo = list.map((url) => ({ url, before: +known.get(url)?.words || 0 }))
  // the site answered, but we got nothing out of it or less than half of what we used to
  const answered = (l) => ['ok', 'short'].includes(l.result),
    reading = (l) => l.result === 'needs_js' || (answered(l) && l.words < l.before / 2),
    failed = (l) => !answered(l) || reading(l)
  await checkAll(todo)
  for (const minutes of [1, 3]) {
    const again = todo.filter(failed)
    if (!again.length) break
    await new Promise((ok) => setTimeout(ok, minutes * 60_000))
    await checkAll(again)
  }
  const bad = todo.filter(failed)
  // the same few words from three sites are a host's block page, which depends on the address we ask from
  const wall = (l) => l.words > 0 && l.got && bad.filter((x) => x.got === l.got).length >= 3
  for (const l of bad) if (reading(l) && wall(l)) l.result = 'same page as other sites'
  const groups = { reading: bad.filter(reading), fetching: bad.filter((l) => !reading(l)) }
  const over = Object.keys(groups).filter((k) => groups[k].length > LIMIT[k] * todo.length)
  const table = (rows) =>
    `| result | words before | words now | link | what came back |\n|---|---|---|---|---|\n${rows
      .map((l) => `| ${l.result} | ${l.before} | ${l.words} | ${l.url.replaceAll('|', '%7C')} | ${l.got} |`)
      .join('\n')}\n`
  const report = `## Live links

${todo.length - bad.length} of ${todo.length} links that worked before still do. ${over.length ? `**Too many failures in ${over.join(' and ')}.**` : ''}

### Reading: the site answered, but text is missing (${groups.reading.length}, limit ${Math.floor(LIMIT.reading * todo.length)})

${groups.reading.length ? table(groups.reading) : 'None.\n'}
### Fetching: refused, gone or unreachable (${groups.fetching.length}, limit ${Math.floor(LIMIT.fetching * todo.length)})

${groups.fetching.length ? table(groups.fetching) : 'None.\n'}`
  console.log(report)
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, report)
  return over.length ? 1 : 0
}
