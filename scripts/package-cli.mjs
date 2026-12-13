import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const manifest = JSON.parse(await readFile(join(root, 'packages/shun/package.json'), 'utf8'))
const version = JSON.parse(await readFile(join(root, 'package.json'), 'utf8')).version
if (manifest.version !== version) throw Error('Build the CLI before packaging so versions match.')
const target = [process.platform,process.arch].join('-')
const output = resolve(process.env.SHUN_CLI_OUTPUT || join(root,'release-cli'))
const temporary = await mkdtemp(join(tmpdir(),'shun-package-'))
try {
  await mkdir(output,{recursive:true})
  const bundle = join(temporary,'shun')
  await mkdir(bundle)
  for(const file of [manifest.bin.shun,'LICENSE','README.md']) await cp(join(root,'packages/shun',file),join(bundle,file.split('/').at(-1)))
  await writeFile(join(bundle,'VERSION'),version+'\n')
  const windows = process.platform === 'win32'
  const filename = 'shun-cli-'+target+(windows ? '.zip' : '.tar.gz')
  const path = join(output,filename)
  execFileSync('tar',[windows ? '-acf' : '-czf',path,'shun'],{cwd:temporary})
  const checksum = createHash('sha256').update(await readFile(path)).digest('hex')
  await writeFile(`${path}.sha256`, `${checksum}  ${filename}\n`)
  console.log(`Created ${filename} (${version})`)
} finally { await rm(temporary, { recursive: true, force: true }) }
