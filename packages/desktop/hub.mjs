import { readFile } from 'node:fs/promises'
import { pluginStates } from '../../src/main/plugins.ts'
import { registry, packages, watchPackages } from './packages.mjs'

async function packageIcon(id, url) {
  if (!url?.startsWith('shun-plugin://'+id+'/')) return
  try {
    const path = registry.assetPath(id,new URL(url).pathname)
    const data = await readFile(path)
    if (/\.svg$/i.test(path)) return {svg:data.toString('utf8')}
    return {format:path.split('.').pop().toLowerCase(), bytes:[...data]}
  } catch { return undefined }
}

let unwatch, revision=0
export async function readHub(known) {
  if (!unwatch) unwatch=watchPackages(()=>{ revision++ })
  if (known===revision) return {revision}
  const start=revision
  const settings=await packages()
  const entries=await Promise.all(pluginStates(settings,registry.states(settings))
    .map(async ({id,name,description,version,installed,enabled,permissions,icon,iconUrl})=>({
      icon,asset:await packageIcon(id,iconUrl),
      id,name,description,version,installed,enabled,
      permissions:permissions?.map(({reason})=>reason)
    })))
  return {revision:start,entries}
}
export function closeHub() {
  unwatch?.()
  unwatch=undefined
  revision++
}
