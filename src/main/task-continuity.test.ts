import assert from 'node:assert/strict'
import test from 'node:test'
import { taskCompactionSettings, taskContinuityExtension } from './task-continuity.ts'
import { applyHostEvent } from '../host/protocol.ts'
import { SessionInputReceipts } from './session-input.ts'

test('normal outputs, cancellation and truncated tool calls never trigger thinking recovery', () => {
  const hooks: Record<string, Function> = {}, messages: unknown[] = []
  taskContinuityExtension({ providers: [] } as any)({ on: (n: string, h: Function) => hooks[n] = h, sendUserMessage: (m: unknown) => messages.push(m) } as any)
  for (const message of [
    { role: 'assistant', stopReason: 'stop', content: [{ type: 'text', text: 'done' }] },
    { role: 'assistant', stopReason: 'aborted', content: [{ type: 'thinking', thinking: 'x' }] },
    { role: 'assistant', stopReason: 'length', content: [{ type: 'toolCall', name: 'write', arguments: {} }] },
  ]) hooks.turn_end({ message })
  assert.deepEqual(messages, [])
})

test('large task compaction leaves output headroom and retains detailed recent context', () => {
  assert.deepEqual(taskCompactionSettings({ contextWindow: 524288, maxTokens: 32768 }), { reserveTokens: 131072, keepRecentTokens: 65536 })
  const small = taskCompactionSettings({ contextWindow: 8192, maxTokens: 4096 })
  assert.ok(small.reserveTokens + small.keepRecentTokens < 8192)
})

test('host projection preserves ordered text/tool timeline and thinking heartbeat', () => {
  const turns: any[] = []
  const emit = (payload: any, at = 1) => applyHostEvent(turns, { seq: at, taskId: 't', at, payload })
  emit({ type: 'request', runId: 'r', text: 'work' })
  emit({ type: 'agent', runId: 'r', event: { id: 'r', type: 'delta', text: 'First' } })
  emit({ type: 'agent', runId: 'r', event: { id: 'r', type: 'tool', tool: { id: 'tool', name: 'bash', input: '{}', state: 'done' } } })
  emit({ type: 'agent', runId: 'r', event: { id: 'r', type: 'reasoning', text: 'thinking' } }, 9)
  assert.deepEqual(turns[1].timeline.map((x: any) => x.type), ['text', 'tool'])
  assert.equal(turns[1].phase, 'Thinking'); assert.equal(turns[1].lastActivityAt, 9)
})

test('receipts distinguish consumption, repeated messages and unconsumed cancellation', () => {
  const reported: unknown[] = [], receipts = new SessionInputReceipts((id, state) => reported.push([id, state]))
  receipts.add({ messageId: 'one', text: 'same', mode: 'steer' })
  receipts.add({ messageId: 'two', text: 'same', mode: 'followUp' })
  receipts.observe({ role: 'assistant', content: 'same' })
  receipts.observe({ role: 'user', content: [{ type: 'text', text: 'same' }] })
  receipts.close()
  assert.deepEqual(reported, [['one', 'consumed'], ['two', 'not-consumed']])
})

test('ordinary requests reserve answer space; only recovery tightens reasoning and the next step restores it', async () => {
  const hooks: Record<string, Function> = {}, entries: any[] = []
  let lookups = 0
  const settings = { providerId: 'p', model: 'm', maxTokens: 32768, providers: [{ id: 'p', api: 'openai-completions', endpoint: 'http://localhost/v1', models: [{ id: 'm', reasoning: true }] }] } as any
  taskContinuityExtension(settings, async () => { lookups++; return [{ id: 'm', reasoningBudgetParameter: 'thinking_budget' }] })(
    { on: (n: string, h: Function) => hooks[n] = h, appendEntry: (_n: string, entry: any) => entries.push(entry), sendUserMessage: () => {} } as any,
  )
  const payload = { max_completion_tokens: 32768, reasoning_effort: 'high', thinking: { type: 'enabled' }, messages: [{ role: 'user', content: 'private' }] }
  assert.deepEqual(await hooks.before_provider_request({ payload }), { ...payload, thinking_budget: 30720 })
  hooks.turn_end({ message: { role: 'assistant', stopReason: 'length', content: [{ type: 'thinking', thinking: 'unfinished' }] } })
  assert.equal((await hooks.before_provider_request({ payload })).thinking_budget, 16384)
  hooks.message_end({ message: { role: 'assistant', stopReason: 'toolUse', usage: { output: 17000, reasoning: 16385 } } })
  assert.equal(entries.at(-1).budgetHonored, true)
  hooks.turn_end({ message: { role: 'assistant', stopReason: 'toolUse', content: [{ type: 'toolCall' }] } })
  assert.equal((await hooks.before_provider_request({ payload })).thinking_budget, 30720)
  assert.equal((await hooks.before_provider_request({ payload: { ...payload, thinking_budget: 4096 } })).thinking_budget, 4096)
  hooks.message_end({ message: { role: 'assistant', stopReason: 'length', usage: { output: 32768, reasoning: 32768 } } })
  assert.equal(entries.at(-1).budgetHonored, false)
  assert.equal(lookups, 1)
  assert.ok(!JSON.stringify(entries).includes('private'))
})

test('failed capability discovery is observable and retried, unsupported deployments retain their payload', async () => {
  const hooks: Record<string, Function> = {}, entries: any[] = []
  let calls = 0
  const settings = { providerId: 'p', model: 'm', maxTokens: 32768, providers: [{ id: 'p', endpoint: 'http://localhost/v1', models: [{ id: 'm', reasoning: true }] }] } as any
  taskContinuityExtension(settings, async () => { if (++calls === 1) throw Error('discovery failed'); return [] })(
    { on: (n: string, h: Function) => hooks[n] = h, appendEntry: (_n: string, entry: any) => entries.push(entry) } as any,
  )
  const payload = { max_tokens: 32768 }
  assert.equal(await hooks.before_provider_request({ payload }), payload)
  assert.equal(entries.at(-1).discovery, 'failed')
  assert.equal(await hooks.before_provider_request({ payload }), payload)
  assert.equal(entries.at(-1).discovery, 'unsupported')
  await hooks.before_provider_request({ payload })
  assert.equal(calls, 2)
})
