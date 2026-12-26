// End-to-end check with the production idle interval and an isolated profile.
// Run with node --test scripts/native-personal-maintenance.mjs after build:cli.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, mkdir, rm, writeFile, readFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { once } from 'node:events'
import { setTimeout as delay } from 'node:timers/promises'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { resolve, join } from 'node:path'
import { tmpdir } from 'node:os'

async function fixture(t, { window = 524288, hold = false } = {}) {
  const root = await mkdtemp(join(tmpdir(), 'shun-notes-'))
  const bin = resolve(process.env.SHUN_TEST_BIN || 'packages/native/target/release/shun' + (process.platform === 'win32' ? '.exe' : ''))
  const cli = (...args) => promisify(execFile)(bin, args, {
    cwd: root, env: { ...process.env, SHUN_HOME: root, SHUN_USER_DATA: root }, timeout: 15000,
  })
  const id = 'shun-personal-assistant'
  const attempts = []
  let last, aborted = false
  const server = createServer(async (req, res) => {
    let data = ''
    for await (const part of req) data += part
    const body = JSON.parse(data)
    let answer = 'normal'
    if (!body.tools) {
      attempts.push({ body, at: Date.now() })
      if (hold && attempts.length === 2) {
        res.on('close', () => { aborted = true })
        return
      }
      answer = 'summary-test-success'
    } else last = data
    res.writeHead(200, { 'content-type': 'application/json' })
    res.end(JSON.stringify({ choices: [{ message: { role: 'assistant', content: answer }, finish_reason: 'stop' }], usage: { total_tokens: Math.min(window, 77000) } }))
  })
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  t.after(async () => {
    server.closeAllConnections()
    server.close()
    await cli('service', 'stop').catch(() => {})
    await rm(root, { force: true, recursive: true, maxRetries: 3 })
  })
  await mkdir(join(root, 'native'))
  const model = { id: 'model', reasoning: true, contextWindow: window, maxOutputTokens: 32768 }
  const provider = { id: 'local', api: 'openai-completions', endpoint: 'http://127.0.0.1:' + server.address().port + '/v1', models: [model] }
  await writeFile(join(root, 'native/settings.json'), JSON.stringify({ providers: [provider], providerId: provider.id, model: model.id }))
  await writeFile(join(root, 'state.json'), JSON.stringify({ tasks: [{ id, title: 'Shun', purpose: 'assistant', turns: [] }] }))
  const run = text => cli('run', '--task', id, text)
  const wait = async fn => {
    for (let i = 0; i < 730; i++) {
      if (await fn()) return
      await delay(100)
    }
    assert.fail('Expected maintenance state was not reached')
  }
  return { run, cli, root, id, wait, attempts, get last() { return last }, get aborted() { return aborted } }
}

test('personal notes yield to foreground, resume, and survive service restart', { timeout: 180000 }, async t => {
  const session = await fixture(t, { hold: true })
  const { run, cli, root, id, wait, attempts } = session
  for (let i = 0; i < 10; i++) await run('original-' + i + '一'.repeat(7000))
  const finished = Date.now()
  await wait(() => attempts.length === 2)
  assert.ok(attempts[0].at - finished >= 58000)
  await run('priority')
  await wait(() => session.aborted)
  const file = join(root, 'native/summaries', id + '.json')
  await wait(() => readFile(file).then(() => true, () => false))
  assert.ok(attempts.length > 2)
  assert.match(JSON.stringify(attempts[0].body), /original-0/)
  assert.deepEqual(attempts[1].body, attempts[2].body)
  assert.doesNotMatch(JSON.stringify(attempts.slice(1)), /original-0/)
  for (const { body } of attempts) {
    assert.equal(body.max_completion_tokens, 8192)
    assert.equal(body.reasoning_effort, 'low')
    assert.ok(JSON.stringify(body).length < 25000)
    assert.doesNotMatch(JSON.stringify(body), /original-9/)
  }
  await cli('service', 'stop')
  await delay(350)
  await run('after-restart')
  const { last } = session
  assert.match(last, /summary-test-success/)
  assert.match(last, /original-9/)
  assert.match(last, /priority/)
  assert.doesNotMatch(last, /original-0/)
  const journal = await readFile(join(root, 'native/events', id + '.jsonl'), 'utf8')
  assert.match(journal, /original-0/)
  assert.doesNotMatch(journal, /summary-test-success/)
})

test('foreground bounds history without waiting for a summary when idle time is unavailable', { timeout: 30000 }, async t => {
  const session = await fixture(t, { window: 65536 })
  for (let i = 0; i < 8; i++) await session.run('history-' + i + '二'.repeat(7000))
  assert.equal(session.attempts.length, 0)
  assert.doesNotMatch(session.last, /history-0/)
  assert.match(session.last, /history-6/)
  assert.match(session.last, /history-7/)
  assert.match(await readFile(join(session.root, 'native/events', session.id + '.jsonl'), 'utf8'), /history-0/)
})
