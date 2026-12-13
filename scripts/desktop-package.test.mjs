import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { stageResources } from '../packages/desktop/resources.mjs'

const drivers = { darwin: 'desktop-driver', win32: 'desktop-driver-win32-x64.exe', linux: 'desktop-driver-linux-x64' }
for (const [platform, driver] of Object.entries(drivers)) {
  test(platform + ' stages native drivers, browser extension and complete bundled Skills', t => {
    const root = mkdtempSync(join(tmpdir(), 'shun-resources-'))
    t.after(() => rmSync(root, { recursive: true, force: true }))
    const dest = join(root, 'out', 'Resources')
    mkdirSync(join(root, 'build'))
    for (const name of [driver, 'ios-simulator-driver']) writeFileSync(join(root, 'build', name), name)
    const dirs = ['resources/plugins', 'resources/browser-use-extension', 'skills/shun-plugin-development', 'skills/shun-presentations']
    for (const dir of dirs) cpSync(dir, join(root, dir), { recursive: true })
    stageResources(dest, platform, root)
    assert.equal(readFileSync(join(dest, platform === 'win32' ? 'desktop-driver.exe' : 'desktop-driver'), 'utf8'), driver)
    assert.equal(readdirSync(dest).includes('ios-simulator-driver'), platform === 'darwin')
    for (const dir of dirs) {
      const output = join(dest, dir.replace(/^resources\//, ''))
      assert.deepEqual(readdirSync(output, { recursive: true }).sort(), readdirSync(dir, { recursive: true }).sort())
    }
    for (const skill of ['shun-plugin-development', 'shun-presentations']) {
      const path = join('skills', skill, 'SKILL.md')
      assert.deepEqual(readFileSync(join(dest, path)), readFileSync(path))
    }
    assert.equal(JSON.parse(readFileSync(join(dest, 'browser-use-extension/manifest.json'))).manifest_version, 3)
  })
}

if (process.platform === 'darwin') {
  test('native updater checks version, architecture, source ranking, hashes and rollback', () => {
    execFileSync('cargo', ['test', '--locked', '--manifest-path', 'packages/desktop/Cargo.toml', 'update::tests::'], { stdio: 'inherit' })
  })
}
