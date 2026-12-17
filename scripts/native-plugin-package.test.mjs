import assert from 'node:assert/strict'
import { test } from 'node:test'
import { mkdtemp, readFile, writeFile, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { once } from 'node:events'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { createServer } from 'node:http'
import { readPluginArchive, pluginArchiveManifest } from '../src/plugin-archive-core.ts'
import { validatePluginPackage } from '../src/plugin-manifest.ts'

test('Rust tool package round trip with an isolated review registry', async t => {
  const exe = resolve(process.env.SHUN_TEST_CLI || 'packages/native/target/debug/shun')
  const cwd = await mkdtemp(join(tmpdir(), 'shun-tool-test-'))
  t.after(() => rm(cwd, { recursive: true, force: true }))
  let archive
  const registry = createServer(async (req, res) => {
    if (req.url === '/v1/publish' && req.method === 'POST' && req.headers.authorization === 'Bearer fixture') {
      const data = await new Response(req, { headers: req.headers }).formData()
      if (data.get('state') === 'review') {
        archive = new Uint8Array(await data.get('archive').arrayBuffer())
        return res.end('{}')
      }
    }
    if (req.url === '/v1/plugins/alpha-check/versions/0.1.0/download' && archive) return res.end(archive)
    res.writeHead(400).end()
  })
  registry.listen(0, '127.0.0.1')
  await once(registry, 'listening')
  t.after(() => registry.close())
  const env = { ...process.env, SHUN_HOME:cwd, SHUN_USER_DATA:cwd,
    SHUN_PLUGIN_OPERATOR_TOKEN:'fixture', SHUN_PLUGIN_REGISTRY:'http://127.0.0.1:'+registry.address().port }
  const plugin = async (...args) => (await promisify(execFile)(exe, ['plugin', ...args], {cwd, env})).stdout.trim()
  await plugin('init', 'alpha-check', 'fixture')
  const sha = await plugin('pack', 'alpha-check', 'a.shunplugin')
  assert.equal(await plugin('check', 'alpha-check'), sha)
  await plugin('publish', 'a.shunplugin')
  const manifest = pluginArchiveManifest(readPluginArchive(archive, {sha256:sha}).files)
  assert.equal(validatePluginPackage(manifest).id, 'alpha-check')
  await assert.rejects(plugin('download','alpha-check','0.1.0','a'.repeat(64),'bad.shunplugin'))
  await plugin('download','alpha-check','0.1.0',sha,'b.shunplugin')
  await plugin('install','b.shunplugin')
  assert.equal(await plugin('run','alpha-check','你好abc'), '你好ABC')
  await assert.rejects(plugin('update','a.shunplugin'))
  for (const [file,from,to] of [['manifest.json','0.1.0','0.2.0'],['lib.rs','uppercase','lowercase']]) {
    const path = join(cwd,'alpha-check',file)
    await writeFile(path,(await readFile(path,'utf8')).replace(from,to))
  }
  await plugin('pack','alpha-check','c.shunplugin')
  await plugin('update','c.shunplugin')
  assert.equal(await plugin('run','alpha-check','ABC'),'abc')
  await plugin('uninstall','alpha-check')
  await assert.rejects(plugin('run','alpha-check','ABC'))
})
