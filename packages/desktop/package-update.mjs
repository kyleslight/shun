// Create the same macOS update channel consumed by installed desktop builds.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { resolve, join } from 'node:path'
import { fileURLToPath } from 'node:url'
const source = fileURLToPath(new URL('./target/Shun Native.app', import.meta.url))
const out = resolve(process.argv[2] || 'release/macos')
const version = execFileSync('plutil', ['-extract', 'CFBundleShortVersionString', 'raw', '-o', '-', join(source, 'Contents/Info.plist')], { encoding: 'utf8' }).trim()
if (!/^\d+\.\d+\.\d+$/.test(version)) throw Error('A stable version is required')
const name = 'Shun-' + version + '-' + process.arch + '-mac.zip'
const stage = mkdtempSync(join(tmpdir(), 'shun-package-'))
try {
  mkdirSync(out, { recursive: true })
  const bundle = join(stage, 'Shun.app')
  execFileSync('ditto', [source, bundle])
  execFileSync('codesign', ['--verify', '--deep', '--strict', bundle])
  const archive = join(out, name)
  execFileSync('ditto', ['-c', '-k', '--keepParent', '--norsrc', bundle, archive])
  const data = readFileSync(archive)
  const sha512 = createHash('sha512').update(data).digest('base64')
  const sha256 = createHash('sha256').update(data).digest('hex')
  writeFileSync(join(out, 'latest-mac.yml'), [
    'version: ' + version, 'files:', '  - url: ' + name, '    sha512: ' + sha512, '    size: ' + data.length,
    'path: ' + name, 'sha512: ' + sha512, "releaseDate: '" + new Date().toISOString() + "'", ''
  ].join('\n'))
  writeFileSync(join(out, 'SHA256SUMS.txt'), sha256 + '  ' + name + '\n')
} finally {
  rmSync(stage, { recursive: true, force: true })
}
