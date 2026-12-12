// Replay a locally captured request against its configured model. Returned tools
// are inspected, never executed; no production session is opened or modified.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'
const file = process.argv[2]
if (!file) throw Error('Pass a local captured request JSON file.')
const body = JSON.parse(await readFile(file, 'utf8'))
const config = JSON.parse(await readFile(join(homedir(), '.shun/providers.json'), 'utf8')).config
const matches = config.providers.filter(p => !p.authMode && p.models?.some(m => m.id === body.model))
assert.equal(matches.length, 1, 'The captured model must have one configured connection')
const provider = matches[0]
const budget = 512
body.thinking_budget = budget
body.max_completion_tokens = 2048
if ('max_tokens' in body) body.max_tokens = 2048
body.stream = true
body.stream_options = { ...body.stream_options, include_usage: true }
const start = Date.now()
const response = await fetch(provider.endpoint.replace(/\/$/, '') + '/chat/completions', {
  method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${provider.apiKey || ''}` },
  body: JSON.stringify(body), signal: AbortSignal.timeout(240000),
})
assert.equal(response.status, 200)
const raw = await response.text()
let text = '', usage, finish
const tools = new Map()
for (const line of raw.split('\n')) {
  if (!line.startsWith('data: {')) continue
  const event = JSON.parse(line.slice(6)), choice = event.choices?.[0]
  text += choice?.delta?.content || ''
  for (const delta of choice?.delta?.tool_calls || []) {
    const tool = tools.get(delta.index) || { name: '', arguments: '' }
    tool.name += delta.function?.name || ''
    tool.arguments += delta.function?.arguments || ''
    tools.set(delta.index, tool)
  }
  usage = event.usage || usage
  finish = choice?.finish_reason || finish
}
const reasoning = usage?.completion_tokens_details?.reasoning_tokens
assert.ok(Number.isFinite(reasoning), 'Response must report actual reasoning usage')
assert.ok(reasoning >= budget && reasoning <= budget + 8, 'Probe must reach and obey the reasoning boundary')
assert.ok(text.trim() || tools.size, 'Budget exhaustion must leave a visible answer or tool call')
assert.ok(!text.includes('<｜DSML｜'), 'Raw tool protocol text is not a usable answer')
for (const tool of tools.values()) {
  assert.ok(tool.name)
  assert.equal(typeof JSON.parse(tool.arguments), 'object', 'Tool arguments must be complete JSON')
}
assert.ok(['stop', 'tool_calls'].includes(finish), 'Response must complete without total-output exhaustion')
console.log(JSON.stringify({ passed: true, elapsedMs: Date.now() - start, budget, usage, finish, tools: [...tools.values()].map(t => t.name), answer: text }))
