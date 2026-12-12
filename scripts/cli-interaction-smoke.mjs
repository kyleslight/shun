// Exercise the shipped CLI binary through the service socket and a real session.
// Default uses a controlled streaming provider; --live uses the configured local model.
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir, homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { ShunHostService } from '../src/host/service.ts'
import { startHostServer } from '../src/host/transport.ts'
const exec = promisify(execFile), root = await mkdtemp(join(tmpdir(), 'shun-cli-interaction-'))
const live = process.argv.includes('--live')
let requestCount = 0
const providerServer = createServer(async (req, res) => {
  let data = ''; for await (const part of req) data += part
  const body = JSON.parse(data); requestCount++
  const last = body.messages.filter(m => m.role === 'user').at(-1)
  const message = typeof last.content === 'string' ? last.content : last.content.map(p=>p.text || '').join('')
  res.writeHead(200, { 'content-type': 'text/event-stream' })
  const chunk = { id: 'smoke', object: 'chat.completion.chunk', created: 0, model: body.model }
  await new Promise(r => setTimeout(r, 1800))
  if (res.destroyed) return
  res.write(`data: ${JSON.stringify({ ...chunk, choices: [{ index: 0, delta: { content: message }, finish_reason: null }] })}\n\n`)
  res.write(`data: ${JSON.stringify({ ...chunk, choices: [{ index: 0, delta: {}, finish_reason: 'stop' }] })}\n\n`)
  res.end('data: [DONE]\n\n')
})
await new Promise(r => providerServer.listen(0, '127.0.0.1', r))
const service = new ShunHostService(root, undefined, undefined, async () => '')
const server = await startHostServer(root, service)
const cli = (...args) => exec(process.execPath, [resolve('packages/shun/bin/shun.mjs'), ...args], { env: { ...process.env, SHUN_HOME: root, SHUN_USER_DATA: '' }, timeout: 180000, maxBuffer: 4e6 })
const json = async (...args) => JSON.parse((await cli(...args, '--json')).stdout)
try {
  let provider = { name: 'Smoke', kind: 'custom', endpoint: `http://127.0.0.1:${providerServer.address().port}/v1`, apiKey: '' }, model = 'test-model'
  if (live) {
    const shared = JSON.parse(await readFile(join(homedir(), '.shun/providers.json'), 'utf8')).config
    provider = shared.providers.find(p => p.name === 'Spark')
    assert.ok(provider, 'Configured local model required')
    model = provider.models.find(m => m.id === 'deepseek-v4.1-flash-local')?.id || provider.models[0].id
  }
  const config = await service.call('provider.save', { ...provider, id: undefined })
  await service.call('model.select', { providerId: config.providers.find(p=>p.name===provider.name).id, model })
  const task = await service.call('task.create', { workspace: '' })
  const start = await json('send', '--task', task.id, live ? '从1数到30，每行一个数字。不使用工具。' : 'Start')
  const correction = await json('send', '--task', task.id, live ? '更正：不要长篇解释，只回复 SHUN_STEER_OK。' : 'SHUN_STEER_OK')
  assert.equal(correction.runId, start.runId); assert.equal(correction.delivery, 'queued')
  const queued = await json('send', '--task', task.id, '--queue', live ? '最后只回复 SHUN_QUEUE_OK。' : 'SHUN_QUEUE_OK')
  assert.equal(queued.runId, start.runId)
  const watched = await cli('watch', '--task', task.id)
  assert.match(watched.stdout, /SHUN_QUEUE_OK/)
  for (const receipt of [correction, queued]) assert.equal((await json('status', '--task', task.id, '--message-id', receipt.messageId)).delivery, 'consumed')
  let status = await json('status', '--task', task.id)
  assert.equal(status.activeRun, undefined)
  assert.match(status.turns.findLast(t=>t.role==='assistant').content, /SHUN_STEER_OK/)
  {
    await json('send', '--task', task.id, live ? '从1数到100，每行一个数字，不使用工具。' : 'Another run')
    const replaced = await json('interrupt', '--task', task.id, live ? '只回复 SHUN_INTERRUPT_OK，不使用工具。' : 'SHUN_INTERRUPT_OK')
    assert.equal(replaced.delivery, 'started')
    assert.match((await cli('watch', '--task', task.id)).stdout, /SHUN_INTERRUPT_OK/)
    await json('send', '--task', task.id, live ? '从1数到100，每行一个数字，不使用工具。' : 'Stop this')
    assert.equal((await json('stop', '--task', task.id)).delivery, 'stopped')
    const continued = await cli('continue', '--task', task.id, '--wait', live ? '只回复 SHUN_CONTINUE_OK，不使用工具。' : 'SHUN_CONTINUE_OK')
    assert.match(continued.stdout, /SHUN_CONTINUE_OK/)
  }
  assert.equal((await service.call('task.list')).length, 1)
  console.log(JSON.stringify({ passed: true, live, taskId: task.id, root, requestCount, operations: ['send','steer','queue','watch','status','interrupt','stop','continue'] }))
} finally { await server.close(); providerServer.closeAllConnections(); await new Promise(r=>providerServer.close(r)) }
