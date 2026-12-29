import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createRequire } from 'node:module'
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { stageResources } from '../packages/desktop/resources.mjs'
import { cliTargets } from './cli-release.mjs'

const read = path => readFileSync(path, 'utf8').trim()
const run = (cmd,...args) => execFileSync(cmd, args, {stdio:'inherit'})
const capture = (cmd,...args) => execFileSync(cmd, args, {encoding:'utf8'}).trim()
const digest = (file,algo='sha256',format='hex') => createHash(algo).update(readFileSync(file)).digest(format)

export function prepareDesktop(target,version,release) {
  const win = target === 'win32'
  const suffix = win ? '.exe' : ''
  const source = join(process.env.SHUN_DESKTOP_ARTIFACTS_DIR, win?'desktop-Windows':'desktop-Linux')
  const revision = read(join(source,'REVISION'))
  if (!/^[a-f0-9]{40}$/.test(revision) || read(join(source,'VERSION')) !== version) throw Error('Wrong native desktop build')
  run('git','merge-base','--is-ancestor',revision,'HEAD')
  run('git','diff','--exit-code','--quiet',revision,'HEAD','--','packages/desktop/src','packages/desktop/services','packages/desktop/Cargo.*','packages/desktop/build.rs','packages/desktop/shun.rc','resources/app-icon.ico','packages/ipc','packages/native','src/renderer/src/assets')
  const destination = join(release,win?'windows/win-unpacked':'linux/linux-unpacked')
  mkdirSync(join(destination,'bin'), {recursive:true})
  for(const [file,output] of [['shun-desktop',win?'Shun.exe':'shun'],['shun','bin/shun'+suffix]]){
    const path = join(source,file+suffix)
    const hash = digest(path)
    const lines = read(join(source,'SHA256SUMS')).split(/\r?\n/)
    // sha256sum marks binary mode with '*' on Windows and text mode with a space.
    if (!lines.includes(hash+' *'+file+suffix) && !lines.includes(hash+'  '+file+suffix)) {
      throw Error('Invalid binary digest for '+path)
    }
    const info = capture('file',path)
    if (!(win?/PE32\+.*x86-64/:/ELF 64-bit.*x86-64/).test(info)) throw Error(info)
    copyFileSync(path,join(destination,output))
    chmodSync(join(destination,output),0o755)
  }
  stageResources(join(destination,'Resources'),target)
  return destination
}

export async function macInstaller(version,release,notarize) {
  const req=createRequire(import.meta.url)
  const {buildBlockMap}=createRequire(req.resolve('electron-builder'))('app-builder-lib/out/targets/blockmap/blockmap')
  const dir = join(release,'macos')
  const folder = join(dir,'mac-arm64')
  const app = join(folder,'Shun.app')
  mkdirSync(folder,{recursive:true})
  const original = resolve('packages/desktop/target/Shun Native.app')
  if (notarize) {
    const tmp = mkdtempSync(join(tmpdir(),'shun-notary-'))
    try {
      const archive=join(tmp,'Shun.zip')
      run('ditto','-c','-k','--keepParent','--norsrc',original,archive)
      const env=process.env
      const auth=env.APPLE_ID ? ['--apple-id',env.APPLE_ID,'--password',env.APPLE_APP_SPECIFIC_PASSWORD,'--team-id',env.APPLE_TEAM_ID] : ['--key',env.APPLE_API_KEY,'--key-id',env.APPLE_API_KEY_ID,'--issuer',env.APPLE_API_ISSUER]
      try {
        execFileSync('xcrun',['notarytool','submit',archive,...auth,'--wait'],{stdio:'inherit'})
      } catch { throw Error('Notarization failed') }
      run('xcrun','stapler','staple',original)
      run('xcrun','stapler','validate',original)
      run('spctl','-a','-t','exec','-vv',original)
    } finally { rmSync(tmp,{recursive:true,force:true}) }
  }
  run('ditto',original,app)
  run('codesign','--verify','--deep','--strict',app)
  run(process.execPath,'packages/desktop/package-update.mjs',dir)
  rmSync(join(dir,'SHA256SUMS.txt'))
  const zip=join(dir,'Shun-'+version+'-arm64-mac.zip')
  const dmg=join(dir,'Shun-'+version+'-arm64.dmg')
  const temp=mkdtempSync(join(tmpdir(),'shun-image-'))
  try{
    run('ditto','-x','-k',zip,temp)
    run('codesign','--verify','--strict','--deep',join(temp,'Shun.app'))
    if(notarize) run('xcrun','stapler','validate',join(temp,'Shun.app'))
    symlinkSync('/Applications',join(temp,'Applications'))
    run('hdiutil','create','-srcfolder',temp,'-volname','Shun '+version,'-format','UDZO',dmg)
    run('hdiutil','verify',dmg)
  } finally {rmSync(temp,{recursive:true,force:true})}
  for(const file of [zip,dmg]) await buildBlockMap(file,'gzip',file+'.blockmap')
  if(notarize){
    execFileSync('cargo',['test','--locked','--manifest-path','packages/desktop/Cargo.toml','signed_package_roundtrip','--','--ignored'],{env:{...process.env,SHUN_UPDATE_FIXTURE:dir},stdio:'inherit'})
  }
}

export function verifyFeeds(release,version){
  for (const [platform,file,names] of [
    ['macos','latest-mac.yml',['Shun-'+version+'-arm64-mac.zip']],
    ['linux','latest-linux.yml',['Shun-'+version+'-x86_64.AppImage','Shun-'+version+'-amd64.deb']],
    ['windows','latest.yml',['Shun-Setup-'+version+'-x64.exe']]
  ]){
    const dir=join(release,platform)
    const feed=read(join(dir,file))
    if (!feed.startsWith('version: '+version+'\n')) throw Error('Wrong version in '+file)
    for(const name of names) {
      const path=join(dir,name)
      const body=readFileSync(path)
      const expected='  - url: '+name+'\n    sha512: '+digest(path,'sha512','base64')+'\n    size: '+body.length+'\n'
      if(!feed.includes(expected)) throw Error('Update mismatch for '+name)
      if(platform!=='linux'&&!existsSync(path+'.blockmap'))throw Error('Missing blockmap for '+name)
    }
  }
}

export function packCli(dir,version) {
  const tmp=mkdtempSync(join(tmpdir(),'shun-npm-'))
  try{
    const pkg=JSON.parse(read('packages/shun/package.template.json'))
    pkg.version=version
    // npm creates its Windows command shim before postinstall. Its target
    // must already be an executable with a Windows extension.
    pkg.bin.shun='bin/shun.exe'
    pkg.scripts={postinstall:'node bin/install.mjs'}
    pkg.os=['darwin','linux','win32']
    pkg.cpu=['arm64','x64']
    pkg.files=['bin','LICENSE','README.md']
    mkdirSync(join(tmp,'bin'))
    for(const file of ['LICENSE','README.md','bin/install.mjs'])copyFileSync('packages/shun/'+file,join(tmp,file))
    writeFileSync(join(tmp,'package.json'),JSON.stringify(pkg,null,2))
    for(const target of cliTargets){
      const win=target.startsWith('win32')
      const archive=join(dir,'shun-cli-'+target+(win?'.zip':'.tar.gz'))
      const output=join(tmp,'bin',win?'shun.exe':target)
      const bytes=execFileSync('tar',['-xOf',archive,win?'shun/shun.exe':'shun/shun'],{maxBuffer:128*1024*1024})
      writeFileSync(output,bytes,{mode:0o755})
      const arch=capture('file',output)
      if(!(win?/PE32\+.*x86-64/:target==='linux-x64'?/ELF 64-bit.*x86-64/:target==='darwin-arm64'?/Mach-O.*arm64/:/Mach-O.*x86_64/).test(arch))throw Error(arch)
    }
    run('npm','pack',tmp,'--pack-destination',dir)
    const prefix=join(tmp,'installed')
    run('npm','install','--prefix',prefix,'--no-audit','--no-fund','--registry=https://registry.npmjs.org',join(dir,'shunagent-shun-'+version+'.tgz'))
    const exe=join(prefix,'node_modules/.bin/shun')
    if(capture(exe,'--version')!=='Shun '+version)throw Error('npm version mismatch')
    const versionOutput=execFileSync(exe,['--version'],{env:{...process.env,PATH:''},encoding:'utf8'})
    if(versionOutput.trim()!=='Shun '+version)throw Error('The installed CLI requires an external launcher')
    run(exe,'--help')
    run(process.execPath,'scripts/cli-standalone-smoke.mjs','--installed',exe)
  } finally {rmSync(tmp,{recursive:true,force:true})}
}
