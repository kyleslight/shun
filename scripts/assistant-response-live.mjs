/** Real configured local model and production session, isolated copy of Personal history.
 * Tool definitions match the saved request, but execution is inert in this probe.
 * Measures the first visible response, not completed research or mobile transport.
 */
import { readFile, writeFile, mkdir, mkdtemp, copyFile, readdir } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { join, basename } from 'node:path'
import { randomUUID } from 'node:crypto'
import { runAgentSession } from '../src/main/agent-runtime.ts'
import { assistantResponseExtension, assistantRequestPriorityExtension } from '../src/main/assistant-response.ts'
import { assistantContextPolicy, assistantForegroundContextExtension } from '../src/main/assistant-context.ts'
import { assistantUpdateContextExtension } from '../src/main/assistant-update-context.ts'
import { assistantEvidenceExtension } from '../src/main/assistant-evidence.ts'
import { createRequestTimingExtension } from '../src/main/request-timing.ts'
const home = homedir(), root = await mkdtemp(join(tmpdir(), 'shun-response-live-'))
const shared = JSON.parse(await readFile(join(home, '.shun/providers.json'), 'utf8')).config
const state = JSON.parse(await readFile(join(home, 'Library/Application Support/Shun/state.json'), 'utf8'))
const provider = shared.providers.find(p => p.name === 'Spark')
if (!provider) throw Error('Configured local provider missing')
const model = provider.models.find(m => m.id === 'deepseek-v4.1-flash-local') || provider.models[0]
const settings = { ...state.settings, ...shared, providerId: provider.id, endpoint: provider.endpoint, apiKey: provider.apiKey, model: model.id, contextWindow: model.contextWindow, maxTokens: model.maxOutputTokens || state.settings.maxTokens, workspace: root }
const taskId = 'shun-personal-assistant'
const filename = (await readdir(join(home, '.shun/sessions'))).find(n => n.endsWith('_'+taskId+'.jsonl'))
const source = join(home, '.shun/sessions', filename)
const entries = (await readFile(source, 'utf8')).trim().split('\n').map(line => JSON.parse(line))
let system, schemas
for (const entry of entries) {
  const e = entry.data?.encoding
  if (!e) continue
  if (e.system) system = e.system
  if (e.tools) schemas = e.tools
}
if (!system || !schemas) throw Error('No production request inventory found')
// Personal uses searchable Skill metadata instead of an inline catalog.
system = { ...system, content: system.content.replace(/<available_skills>[\s\S]*?<\/available_skills>/, '') }
if (process.env.SHUN_RESPONSE_COLD === '1') system = { ...system, content: `Isolated cold-cache run ${randomUUID()}.\n${system.content}` }
const tools = schemas.map(t => { const f = t.function || t; return { name: f.name, label: f.name, description: f.description || '', parameters: f.parameters || { type: 'object', properties: {} }, execute: async () => ({ content: [{ type: 'text', text: 'Isolated latency probe: this tool was not executed. No external action occurred.' }], details: undefined }) } })
const imagePath = process.env.SHUN_RESPONSE_IMAGE
const scenarios = process.env.SHUN_RESPONSE_REPLAY === '1' ? [{ label: 'real-session-replay', text: '刚才我们查的是哪个模型？只说模型名。' }] : [
  { label: 'old-history', text: '我现在需要研究双机推理延迟，先具体说说你要区分哪些时间，再继续核查。' },
  { label: 'execution', text: '请现在调用 topic_read 查看我的话题索引，返回具体结果。先用一句话说明你要读取什么，随后立刻调用工具，不要停在计划上。' },
  { label: 'followup', text: '上一条说的响应时间，不要把思考流算作正文。你准备如何检查？' },
  ...(imagePath ? [{ label: 'image', text: '研究一下这个截图反映的问题，先说明你看到了什么和要查的重点。', image: imagePath }] : []),
]
const results = []
console.log(JSON.stringify({ root, toolCount: tools.length, systemCharacters: JSON.stringify(system).length, schemaCharacters: JSON.stringify(schemas).length }))
async function runScenario(scenario) {
  if (scenario.label === (process.env.SHUN_RESPONSE_FOREGROUND || 'old-history') && process.env.SHUN_RESPONSE_STAGGER) await new Promise(resolve => setTimeout(resolve, Number(process.env.SHUN_RESPONSE_STAGGER)))
  const dir = join(root, scenario.label), sessionDir = join(dir, 'sessions'), agentDir = join(dir, 'agent')
  await mkdir(sessionDir, { recursive: true }); await mkdir(agentDir, { recursive: true })
  await copyFile(source, join(sessionDir, filename))
  const controller = new AbortController(), deadline = setTimeout(() => controller.abort(), 180000)
  const req = { id: randomUUID(), taskId, text: scenario.text, history: [], settings }
  const policy = assistantContextPolicy(req, 'assistant'), timings = [], wirePriorities = [], started = Date.now()
  let firstVisibleMs, firstToolMs, answer = '', error
  try {
    await runAgentSession(req, controller.signal, event => {
      if (event.type === 'delta' && event.text?.trim()) { firstVisibleMs ??= Date.now()-started; answer += event.text }
      if (event.type === 'tool') firstToolMs ??= Date.now()-started
    }, { cwd: dir, agentDir, sessionDir, activeTools: tools.map(t=>t.name), customTools: tools,
      compactionSettings: policy.compactionSettings,
      initialImages: scenario.image ? [{ type: 'image', mimeType: 'image/jpeg', data: (await readFile(scenario.image)).toString('base64') }] : [],
      extensions: [assistantUpdateContextExtension(async () => state.tasks.find(t => t.id === taskId).turns.filter(t => t.id.startsWith('update-')).map(t => ({id:t.id,text:t.content,taskId:t.backgroundUpdate?.taskId}))), assistantRequestPriorityExtension('priority', process.env.SHUN_RESPONSE_CONCURRENT === '1' && scenario.label !== (process.env.SHUN_RESPONSE_FOREGROUND || 'old-history')), api => api.on('before_agent_start', () => ({ systemPrompt: system.content })), assistantForegroundContextExtension(req, true, controller.signal), assistantEvidenceExtension, assistantResponseExtension(), createRequestTimingExtension(row=>timings.push(row)), api => api.on('before_provider_request', event => { wirePriorities.push(event.payload?.priority) })],
    })
  } catch (e) { if (!controller.signal.aborted) error = String(e) }
  finally { clearTimeout(deadline) }
  const firstActivityMs = Math.min(firstVisibleMs ?? Infinity, firstToolMs ?? Infinity)
  const row = { label: scenario.label, firstVisibleMs, firstToolMs, answer, error, wirePriorities,
    firstTextWithinTwentySeconds: firstVisibleMs <= 20000,
    firstActivityWithinTwentySeconds: firstActivityMs <= 20000, timings }
  results.push(row)
  await writeFile(join(root, 'results.json'), JSON.stringify(results, null, 2), { mode: 0o600 })
  console.log(JSON.stringify(row))
}
if (process.env.SHUN_RESPONSE_CONCURRENT === '1') await Promise.all(scenarios.map(runScenario))
else for (const scenario of scenarios) await runScenario(scenario)
if (results.some(r=>r.error || !r.firstActivityWithinTwentySeconds || !r.firstVisibleMs)) process.exitCode=1
