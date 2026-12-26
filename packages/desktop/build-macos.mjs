import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, rmSync, readFileSync, writeFileSync } from 'node:fs'
import { stageResources } from './resources.mjs'
import { fileURLToPath } from 'node:url'

if (process.platform !== 'darwin') throw Error('This build requires macOS.')
process.chdir(fileURLToPath(new URL('.', import.meta.url)))
const version = JSON.parse(readFileSync('../../package.json', 'utf8')).version
// Keep the installed app's identity stable across native rebuilds. Leave
// unsigned development builds in their own preferences domain.
const identities = execFileSync('security', ['find-identity', '-v', '-p', 'codesigning'], {encoding:'utf8'})
const signingKey = process.env.SHUN_MAC_SIGN_IDENTITY || identities.match(/([A-F0-9]{40}) "Developer ID Application: [^"]+\(YSXW72Z4XV\)"/)?.[1]
process.env.SHUN_DESKTOP_VERSION = version
const app = 'target/Shun Native.app'
const bin = app + '/Contents/MacOS'
const resources = app + '/Contents/Resources'
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: 'inherit' })
run('cargo', 'build', '--release', '--locked')
run('cargo','build','--release','--locked','--manifest-path','../native/Cargo.toml')
rmSync(app,{recursive:true,force:true})
mkdirSync(bin, { recursive: true })
mkdirSync(resources,{recursive:true})
run('swiftc','-O','ShunVault.swift','-o',bin+'/ShunVault')
run('swiftc','-O','PairingStore.swift','-o',bin+'/ShunPairing')
run('codesign','--force','--sign','-',bin+'/ShunPairing')
run(process.execPath, '../../scripts/build-desktop-driver.mjs', '--host-only')
run(process.execPath, '../../scripts/build-ios-simulator-driver.mjs')
stageResources(resources, 'darwin')
copyFileSync('target/release/shun-desktop', bin + '/shun-desktop')
copyFileSync('../native/target/release/shun',bin+'/shun')
run('strip','-x',bin+'/shun-desktop')
copyFileSync('../../resources/app-icon.icns', resources + '/app-icon.icns')
copyFileSync('fonts/LICENSE', resources + '/LICENSE-serif')
copyFileSync('LICENSE-GPUI', resources + '/LICENSE-GPUI')
copyFileSync('icons/LICENSE', resources + '/LICENSE-icons')
writeFileSync(app + '/Contents/Info.plist', `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>shun-desktop</string>
<key>CFBundleIconFile</key><string>app-icon</string>
<key>CFBundleIdentifier</key><string>${signingKey ? 'com.shun.harness' : 'app.shun.desktop.native'}</string>
<key>CFBundleName</key><string>Shun</string>
<key>CFBundleDisplayName</key><string>Shun</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>${version}</string>
<key>CFBundleVersion</key><string>${version}</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>`)
run('codesign', '--force', '--deep', '--sign', '-', app)
if (signingKey) {
  const options = process.env.SHUN_DISTRIBUTION === '1' ? ['--timestamp', '--options', 'runtime'] : ['--timestamp=none']
  for (const target of [resources+'/desktop-driver', resources+'/ios-simulator-driver', bin+'/ShunPairing', bin+'/ShunVault', bin+'/shun', app]) {
    run('codesign', '--force', ...options, ...(target === bin+'/ShunVault' && !options.includes('runtime') ? ['--options','runtime'] : []), '--sign', signingKey, target)
  }
}
run('codesign', '--verify', '--deep', '--strict', app)
