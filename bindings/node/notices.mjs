// Writes THIRD_PARTY_NOTICES.txt: the licences of the Rust crates compiled into the addon, and the model's data.
import { execFileSync } from 'node:child_process'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../', import.meta.url))
const cargo = (...args) => execFileSync('cargo', args, { cwd: root, encoding: 'utf8', maxBuffer: 2 ** 28 })

const tree = cargo(
  ...['tree', '--locked', '-p', 'pagemarrow-node', '-e', 'normal,no-proc-macro'],
  ...['--target', 'all', '--prefix', 'none', '-f', '{p}'],
)
const linked = new Set(tree.split('\n').map((line) => line.split(' ').slice(0, 2).join(' ')))
const crates = JSON.parse(cargo('metadata', '--locked', '--format-version', '1')).packages.filter(
  (crate) => crate.source && linked.has(`${crate.name} v${crate.version}`),
)

const sections = crates.map((crate) => {
  const dir = dirname(crate.manifest_path)
  let files = readdirSync(dir).filter((file) => /^(licen[sc]e|copying|notice|unlicense)/i.test(file))
  // Where there is a choice, we use the crate under MIT.
  if (files.some((file) => /mit/i.test(file))) files = files.filter((file) => !/apache|unlicense|copying/i.test(file))
  if (!files.length && crate.license !== 'MIT')
    throw new Error(`${crate.name} (${crate.license}) ships no licence file`)
  const texts = files.map((file) => readFileSync(join(dir, file), 'utf8').trim())
  if (!files.length)
    texts.push(`MIT License, the terms in LICENSE. Copyright (c) ${crate.authors.join(', ') || crate.name}`)
  return [`${crate.name} ${crate.version} (${crate.license})`, crate.repository, '', ...texts].join('\n')
})

const model = `The model compiled into pagemarrow was trained on:

- Web Content Extraction Benchmark (WCXB), development split, by Murrough Foley, CC BY 4.0
  https://github.com/Murrough-Foley/web-content-extraction-benchmark
  Rows with cut-off or empty labels were left out.
- WebMainBench, Apache License 2.0
  https://github.com/opendatalab/WebMainBench
  Annotator markers were removed.

The addon also contains the Rust standard library (MIT OR Apache-2.0, https://github.com/rust-lang/rust)
and the crates below.`
const line = `\n\n${'-'.repeat(80)}\n\n`
writeFileSync(new URL('THIRD_PARTY_NOTICES.txt', import.meta.url), [model, ...sections].join(line) + '\n')
console.log(`Notices for ${crates.length} crates`)
