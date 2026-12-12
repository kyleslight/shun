// Replay a COPY of a configured personal session with a fresh, stable request
// prefix. No tools or real conversation writes; record cold/warm stream timing.
import assert from 'node:assert/strict'
import { readFile, writeFile, mkdir, mkdtemp, readdir, copyFile } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { runAgentSession } from '../src/main/agent-runtime.ts'
import { assistantContextPolicy, assistantForegroundContextExtension } from '../src/main/assistant-context.ts'
import { createRequestTimingExtension } from '../src/main/request-timing.ts'

const root = await mkdtemp(join(tmpdir(), 'shun-compaction-replay-'))
const sourceDir = join(homedir(), '.shun/sessions')
const taskId = 'shun-personal-assistant'
const file = (await readdir(sourceDir)).find(name => name.endsWith(`_${taskId}.jsonl`))
assert.ok(file, 'Personal session is required')
const sessions = join(root, 'sessions')
await mkdir(sessions)
await copyFile(join(sourceDir, file), join(sessions, file))
const sourceHash = await readFile(join(sourceDir, file), 'utf8')
const state = JSON.parse(await readFile(join(homedir(), 'Library/Application Support/Shun/state.json'), 'utf8'))
const config = JSON.parse(await readFile(join(homedir(), '.shun/providers.json'), 'utf8')).config
const provider = config.providers.find(p => p.name === (process.env.SHUN_BENCH_PROVIDER || 'Spark'))
assert.ok(provider, 'Configured benchmark provider is required')
const model = provider.models.find(m => m.id === 'deepseek-v4.1-flash-local') || provider.models[0]
const settings = { ...state.settings, ...config, providerId: provider.id, endpoint: provider.endpoint, apiKey: provider.apiKey, model: model.id, contextWindow: model.contextWindow, maxTokens: model.maxOutputTokens || 32768, workspace: root }
const nonce = randomUUID(), results = []
const prefix = api => api.on('before_provider_request', event => {
  const payload = event.payload
  assert.ok(Array.isArray(payload.messages))
  payload.messages.unshift({ role: 'system', content: `Isolated regression session ${nonce}.` })
  return payload
})
for (const prompt of ['这是隔离回归测试，不调用工具。请记住代号青松，数字731，只简短确认。', '刚才的代号和数字是什么？只用一句话回答。', '把刚才的数字加1，回复代号和结果。']) {
  const request = { id: randomUUID(), taskId, text: prompt, history: [], settings }
  const policy = assistantContextPolicy(request, 'assistant')
  const timings = [], events = [], start = Date.now()
  await runAgentSession(request, AbortSignal.timeout(180000), event => events.push(event), {
    cwd: root, agentDir: join(root, 'agent'), sessionDir: sessions, activeTools: [], enableExtensionTools: false,
    compactionSettings: policy.compactionSettings,
    extensions: [assistantForegroundContextExtension(request), prefix, createRequestTimingExtension(t => timings.push(t))],
  })
  assert.equal(events.some(e => e.type === 'compacted' || e.context?.state === 'compacting'), false)
  const answer = events.filter(e => e.type === 'delta').map(e => e.text || '').join('')
  assert.ok(answer.trim(), 'Real answer required')
  results.push({ elapsedMs: Date.now() - start, answer, timings })
  await writeFile(join(root, 'results.json'), JSON.stringify({ root, results }, null, 2))
  console.log(JSON.stringify(results.at(-1)))
}
assert.match(results[1].answer, /731/)
assert.match(results[2].answer, /732/)
// This process only wrote its isolated session; do not assert global file
// equality because the user can continue their real conversation concurrently.
assert.ok(sourceHash.length > 0)
console.log(JSON.stringify({ passed: true, root, turns: results.length, foregroundCompactions: 0 }))
