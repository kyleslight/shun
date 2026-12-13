import { readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { desktopStatePath } from '../../src/host/provider-settings.ts'
import { hostPaths } from '../../src/host/paths.ts'
import { PluginPackageRegistry } from '../../src/main/plugin-packages.ts'
import { PluginPackageWatch } from '../../src/main/plugin-package-watch.ts'
import { applyDefaultPluginInstallations } from '../../src/shared.ts'

const here = dirname(fileURLToPath(import.meta.url))
const packaged = here.endsWith('/Contents/Resources')
const statePath = desktopStatePath()
const roots = [
  packaged ? join(here,'plugins') : join(here,'../../resources/plugins'),
  join(statePath ? dirname(statePath) : hostPaths().root, 'plugins'),
]
export const registry = new PluginPackageRegistry(...roots,undefined,
  typeof SHUN_BUILD_VERSION === 'string' ? SHUN_BUILD_VERSION : '')
export function watchPackages(settle) {
  const watcher = new PluginPackageWatch({roots,settle})
  watcher.start()
  return () => watcher.stop()
}
export async function packages() {
  let settings = {}
  try {
    const record = JSON.parse(await readFile(statePath || hostPaths().state,'utf8'))
    const {plugins,pluginDefaultsVersion,mcpServers} = record.settings || {}
    settings = {plugins,pluginDefaultsVersion,mcpServers}
  } catch (error) {
    if (error.code !== 'ENOENT') throw error
  }
  await registry.refresh()
  return applyDefaultPluginInstallations(settings)
}
