import { cpSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../', import.meta.url))
const drivers = {
  darwin: 'desktop-driver',
  win32: 'desktop-driver-win32-x64.exe',
  linux: 'desktop-driver-linux-x64',
}

export function desktopResources(platform) {
  if (!Object.hasOwn(drivers, platform)) throw Error('Unsupported desktop platform')
  return [
    ['resources/plugins', 'plugins'],
    ['resources/browser-use-extension', 'browser-use-extension'],
    ['skills/shun-plugin-development', 'skills/shun-plugin-development'],
    ['skills/shun-presentations', 'skills/shun-presentations'],
    ['build/' + drivers[platform], platform === 'win32' ? 'desktop-driver.exe' : 'desktop-driver'],
    ...(platform === 'darwin' ? [['build/ios-simulator-driver', 'ios-simulator-driver']] : []),
  ]
}

export function stageResources(destination, platform, source = root) {
  mkdirSync(destination, { recursive: true })
  for (const [from, to] of desktopResources(platform)) {
    cpSync(join(source, from), join(destination, to), { recursive: true })
  }
}
