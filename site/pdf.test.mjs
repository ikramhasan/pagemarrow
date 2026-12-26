import assert from 'node:assert/strict'
import test from 'node:test'
import { blocks, lines, markdown, readPdf } from './pdf.mjs'

/** A PDF with one text run per [size, x, y, text], page by page. */
function pdf(pages, info = '') {
  const o = ['<</Type/Catalog/Pages 2 0 R>>', '', '<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>', `<<${info}>>`],
    kids = []
  for (const runs of pages) {
    const s = runs
      .map(([z, x, y, t]) => `BT /F ${z} Tf ${x} ${y} Td (${t.replace(/[()\\]/g, '\\$&')}) Tj ET`)
      .join('\n')
    o.push(`<</Length ${s.length}>>stream\n${s}\nendstream`)
    o.push(`<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Resources<</Font<</F 3 0 R>>>>/Contents ${o.length} 0 R>>`)
    kids.push(`${o.length} 0 R`)
  }
  o[1] = `<</Type/Pages/Count ${pages.length}/Kids[${kids.join(' ')}]>>`
  let b = '%PDF-1.4\n'
  const at = o.map((x, i) => {
    const p = b.length
    b += `${i + 1} 0 obj\n${x}\nendobj\n`
    return p
  })
  const x = b.length
  b += `xref\n0 ${o.length + 1}\n0000000000 65535 f \n${at.map((p) => `${String(p).padStart(10, '0')} 00000 n \n`).join('')}`
  return Buffer.from(`${b}trailer<</Size ${o.length + 1}/Root 1 0 R/Info 4 0 R>>\nstartxref\n${x}\n%%EOF`)
}
const PROSE = [
  [11, 50, 660, 'The river was surveyed twice a year, and the results were com-'],
  [11, 50, 646, 'pared with the older maps kept in the regional archive building.'],
]

test('headings, paragraphs and lists', async () => {
  const r = await readPdf(
    pdf(
      [
        [
          [20, 50, 700, 'Survey of rivers'],
          ...PROSE,
          [11, 50, 620, 'Equipment that was used during all of the visits to the sites:'],
          [11, 50, 606, '- boats'],
          [11, 50, 592, '- maps_and [pens]'],
        ],
      ],
      '/Title(Rivers in 2026)/Author(A. Writer)',
    ),
  )
  assert.equal(
    markdown(r.blocks),
    `# Survey of rivers

The river was surveyed twice a year, and the results were compared with the older maps kept in the regional archive building.

Equipment that was used during all of the visits to the sites:

- boats
- maps\\_and \\[pens\\]
`,
  )
  assert.deepEqual([r.title, r.author, r.pages, r.warning], ['Rivers in 2026', 'A. Writer', 1, undefined])
})

test('running heads and page numbers are dropped, sentences go on over the page', async () => {
  const page = (n, ...t) => [
    [9, 50, 780, `Annual report ${n}`],
    ...t.map((x, i) => [11, 50, 600 - 14 * i, x]),
    [9, 300, 20, `${n}`],
  ]
  const r = await readPdf(
    pdf([
      page(1, 'The first page ends in the middle of a sentence that is'),
      page(2, 'finished on the second.'),
      page(3, 'Then a third page follows with words of its own.'),
    ]),
  )
  const m = markdown(r.blocks)
  assert.ok(m.includes('a sentence that is finished on the second.') && !/Annual|^\d$/m.test(m), m)
})

test('right-to-left runs stay on one line', () => {
  const run = (str, x) => ({ str, dir: 'rtl', width: 30, height: 10, transform: [10, 0, 0, 10, x, 500] })
  assert.deepEqual(
    lines([run('אחת', 200), run('שתיים', 165), run('שלוש', 130)]).map((l) => l.text),
    ['אחת שתיים שלוש'],
  )
  assert.deepEqual(blocks([[]]), [])
})

test('scans and broken files are reported', async () => {
  assert.equal((await readPdf(pdf([[], []]))).warning, 'scanned')
  await assert.rejects(readPdf(Buffer.from('%PDF-1.4 nonsense')), /could not be read/)
})
