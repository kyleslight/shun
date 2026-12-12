// Isolated live recovery probe: deliberately constrain only the first real request.
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import { readFile, mkdtemp } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { runAgentSession } from '../src/main/agent-runtime.ts'
import { taskContinuityExtension } from '../src/main/task-continuity.ts'
const config = JSON.parse(await readFile(join(homedir(), '.shun/providers.json'), 'utf8')).config
const provider = config.providers.find(p => p.name === 'Spark')
assert.ok(provider)
const root = await mkdtemp(join(tmpdir(), 'shun-live-recovery-'))
let calls = 0
const observed = []
const proxy = createServer(async (req, res) => {
  try {
    if (req.method === 'GET') {
      const upstream = await fetch(provider.endpoint.replace(/\/$/, '') + '/models', { headers: { authorization: `Bearer ${provider.apiKey || ''}` }, signal: AbortSignal.timeout(5000) })
      res.writeHead(upstream.status, { 'content-type': 'application/json' }); res.end(await upstream.text()); return
    }
    let raw = ''; for await (const part of req) raw += part
    const body = JSON.parse(raw)
    calls++
    if (calls === 1) body.max_tokens = 16
    observed.push({ call: calls, maxTokens: body.max_tokens, thinkingBudget: body.thinking_budget })
    const upstream = await fetch(provider.endpoint.replace(/\/$/, '') + '/chat/completions', { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${provider.apiKey || ''}` }, body: JSON.stringify(body), signal: AbortSignal.timeout(180000) })
    res.writeHead(upstream.status, { 'content-type': upstream.headers.get('content-type') || 'text/event-stream' })
    for await (const chunk of upstream.body) res.write(chunk)
    res.end()
  } catch (error) { res.destroy(error) }
})
await new Promise(r => proxy.listen(0, '127.0.0.1', r))
const model = provider.models.find(m => m.id === 'deepseek-v4.1-flash-local')
const endpoint = `http://127.0.0.1:${proxy.address().port}/v1`
const settings = { ...config, providerId: provider.id, model: model.id, endpoint, apiKey: '', workspace: '', maxTokens: 4096, contextWindow: 65536, temperature: 0, autoCompact: true, providers: [{ ...provider, endpoint, apiKey: '', models: [{ ...model, maxOutputTokens: 4096, contextWindow: 65536 }] }] }
const events = []
try {
  await runAgentSession({ id: 'probe', taskId: 'probe', text: 'Calculate 12345 times 6789. Return the numerical result.', history: [], settings }, AbortSignal.timeout(240000), e => events.push(e), { cwd: root, agentDir: join(root, 'agent'), sessionDir: join(root, 'sessions'), activeTools: [], extensions: [taskContinuityExtension(settings)] })
  const answer = events.filter(e => e.type === 'delta').map(e => e.text).join('')
  assert.equal(calls, 2)
  assert.match(answer.replaceAll(',', ''), /83810205/)
  assert.equal(events.at(-1)?.type, 'done')
  console.log(JSON.stringify({ passed: true, root, observed, answer }))
} finally { proxy.closeAllConnections(); await new Promise(r => proxy.close(r)) }
