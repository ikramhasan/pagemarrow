// Builds the native addon and puts it next to index.js.
import { execFileSync } from 'node:child_process'
import { copyFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../', import.meta.url))
const file =
  { win32: 'pagemarrow_node.dll', darwin: 'libpagemarrow_node.dylib' }[process.platform] ?? 'libpagemarrow_node.so'
execFileSync('cargo', ['build', '--release', '--locked', '-p', 'pagemarrow-node'], { cwd: root, stdio: 'inherit' })
copyFileSync(`${root}target/release/${file}`, fileURLToPath(new URL('pagemarrow.node', import.meta.url)))
