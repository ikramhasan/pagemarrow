// Builds the native addon and puts it next to index.js.
//   node build.mjs            for this machine
//   node build.mjs <target>   for a Rust target below; all but Windows need cargo-zigbuild
//   node build.mjs --check    fails unless every file of the npm package is here (runs before packing)
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const targets = {
  'x86_64-unknown-linux-gnu': 'linux-x64',
  'aarch64-unknown-linux-gnu': 'linux-arm64',
  'x86_64-unknown-linux-musl': 'linux-x64-musl',
  'aarch64-unknown-linux-musl': 'linux-arm64-musl',
  'x86_64-apple-darwin': 'darwin-x64',
  'aarch64-apple-darwin': 'darwin-arm64',
  'x86_64-pc-windows-msvc': 'win32-x64',
  'aarch64-pc-windows-msvc': 'win32-arm64',
}
const here = (file) => fileURLToPath(new URL(file, import.meta.url))
const addon = (name) => here(`pagemarrow.${name}.node`)

function check() {
  const files = [...Object.values(targets).map(addon), here('THIRD_PARTY_NOTICES.txt')]
  const missing = files.filter((file) => !existsSync(file))
  if (missing.length) {
    console.error(`Not ready to pack, missing:\n${missing.join('\n')}`)
    process.exit(1)
  }
}

function build(target) {
  if (target && !targets[target]) throw new Error(`Unknown target ${target}`)
  const name = target ? targets[target] : `${process.platform}-${process.arch}`
  const zig = target && !target.includes('windows')
  const env = { ...process.env }
  // musl targets link statically by default, which cannot make a shared library.
  if (target?.endsWith('musl')) env.RUSTFLAGS = `${env.RUSTFLAGS ?? ''} -C target-feature=-crt-static`.trim()
  // The oldest macOS to support. Without it, Zig asks for a recent one.
  if (target?.endsWith('darwin')) env.MACOSX_DEPLOYMENT_TARGET = '11.0'
  // The suffix is the oldest glibc to support.
  const triple = target?.endsWith('linux-gnu') ? `${target}.2.17` : target
  const args = [zig ? 'zigbuild' : 'build', '--release', '--locked', '-p', 'pagemarrow-node']
  if (target) args.push('--target', triple)
  const root = here('../../')
  execFileSync('cargo', args, { cwd: root, stdio: 'inherit', env })

  const library = name.startsWith('win32')
    ? 'pagemarrow_node.dll'
    : `libpagemarrow_node.${name.startsWith('darwin') ? 'dylib' : 'so'}`
  copyFileSync(`${root}target/${target ? `${target}/` : ''}release/${library}`, addon(name))
}

const arg = process.argv[2]
if (arg === '--check') check()
else build(arg)
