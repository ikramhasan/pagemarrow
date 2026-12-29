const { platform, arch } = process

// Linux has a build for glibc and one for musl (Alpine). Each fails to load on the other, so try both.
const names = platform === 'linux' ? [`linux-${arch}`, `linux-${arch}-musl`] : [`${platform}-${arch}`]

function load() {
  const errors = []
  for (const name of names) {
    try {
      return require(`./pagemarrow.${name}.node`)
    } catch (error) {
      errors.push(error)
    }
  }
  const reasons = errors.map((error) => error.message.split('\n')[0]).join('; ')
  throw new Error(`pagemarrow could not load its native addon for ${platform}-${arch}: ${reasons}`, {
    cause: errors[0],
  })
}

const addon = load()
// Named one by one, so that `import { extract } from 'pagemarrow'` works.
exports.extract = addon.extract
exports.extractAsync = addon.extractAsync
