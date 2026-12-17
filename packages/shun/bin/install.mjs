// Installation only. npm links the command directly to the native executable.
import { chmodSync, copyFileSync, renameSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const platform = process.platform + '-' + process.arch
const path = (name) => fileURLToPath(new URL(name, import.meta.url))
if (platform !== 'win32-x64') {
  if (!['darwin-arm64', 'darwin-x64', 'linux-x64'].includes(platform)) {
    throw new Error('Shun is unavailable on this platform.')
  }
  const staged = path('shun-' + process.pid)
  copyFileSync(path(platform), staged)
  chmodSync(staged, 0o755)
  renameSync(staged, path('shun.exe'))
}
