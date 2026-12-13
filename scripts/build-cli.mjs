import { execFileSync } from 'node:child_process'
import { copyFile, rename } from 'node:fs/promises'
import { chmod, readFile, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { dirname, resolve } from 'node:path'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const desktop = JSON.parse(await readFile(resolve(root, 'package.json'), 'utf8'))
const manifestPath = resolve(root, 'packages/shun/package.json')
const manifest = JSON.parse(await readFile(resolve(root, 'packages/shun/package.template.json'), 'utf8'))
// The release version has one source of truth, shared by every install channel.
manifest.version = desktop.version
manifest.os = [process.platform]
manifest.cpu = [process.arch]
const cargo = resolve(root,'packages/native/Cargo.toml')
execFileSync('cargo',['build','--release','--locked','--manifest-path',cargo],{stdio:'inherit',env:{...process.env,SHUN_DESKTOP_VERSION:manifest.version}})
const suffix = process.platform === 'win32' ? '.exe' : ''
manifest.bin.shun = 'bin/shun'+suffix
manifest.files[0] = manifest.bin.shun
const dest = resolve(root,'packages/shun',manifest.bin.shun)
const tmp = dest + '.' + process.pid + suffix
await copyFile(resolve(root,'packages/native/target/release/shun'+suffix),tmp)
await chmod(tmp,0o755)
if (execFileSync(tmp,['--version'],{encoding:'utf8'}).trim() !== 'Shun '+manifest.version) throw Error('CLI version mismatch')
await rename(tmp,dest)
await writeFile(manifestPath, JSON.stringify(manifest,null,2)+'\n')
