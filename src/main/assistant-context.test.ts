import assert from 'node:assert/strict'
import test from 'node:test'
import { assistantContextPolicy, assistantForegroundContextExtension } from './assistant-context.ts'
import type { AgentRequest } from '../shared.ts'

test('personal working-set configuration neither changes other tasks nor increases smaller model windows', () => {
  const request = { settings: { contextWindow: 524_288 }, text: 'unchanged', history: [] } as unknown as AgentRequest
  assert.equal(assistantContextPolicy(request).request, request)
  assert.equal(assistantContextPolicy(request, 'background').request, request)
  const personal = assistantContextPolicy(request, 'assistant')
  assert.equal(personal.request.settings.contextWindow, 524_288)
  assert.equal(personal.workingSetTokens, 65_536)
  assert.equal(personal.request.settings.contextWindow - personal.compactionSettings!.reserveTokens, 512_000)
  assert.equal(request.settings.contextWindow, 524_288)
  assert.equal(personal.request.history, request.history)
  const small = assistantContextPolicy({ ...request, settings: { ...request.settings, contextWindow: 8_192 } }, 'assistant')
  assert.equal(small.request.settings.contextWindow, 8_192)
  assert.ok(small.compactionSettings!.reserveTokens + small.compactionSettings!.keepRecentTokens <= 8_192 * 3 / 4)
})


test('foreground defers optional compaction but preserves manual and capacity recovery', async () => {
  const hooks: Record<string, (event: any) => any> = {}
  assistantForegroundContextExtension({ text: 'Next question', settings: { contextWindow: 524288, maxTokens: 32768 } } as AgentRequest)({ on: (name: string, handler: any) => { hooks[name] = handler } } as any)
  const event = { reason: 'threshold', willRetry: false, preparation: { tokensBefore: 15000 } }
  assert.deepEqual(hooks.session_before_compact(event), { cancel: true })
  assert.equal(hooks.session_before_compact({ ...event, preparation: { tokensBefore: 510000 } }), undefined)
  assert.equal(hooks.session_before_compact({ ...event, reason: 'overflow', willRetry: true }), undefined)
  assert.equal(hooks.session_before_compact({ ...event, reason: 'manual' }), undefined)
  hooks.agent_end({ messages: [{ role: 'assistant', stopReason: 'stop' }] })
  assert.deepEqual(hooks.session_before_compact({ ...event, preparation: { tokensBefore: 510000 } }), { cancel: true })
  assert.equal(hooks.session_before_compact({ ...event, reason: 'overflow', willRetry: true }), undefined)
})




test('cancelled child execution never starts post-run compaction, even when transport reports error', () => {
  const controller = new AbortController()
  const hooks: Record<string, (event: any) => any> = {}
  assistantForegroundContextExtension({ text: 'Correction', settings: { contextWindow: 524288 } } as AgentRequest, false, controller.signal)({ on: (name: string, handler: any) => { hooks[name] = handler } } as any)
  controller.abort()
  hooks.agent_end({ messages: [{ role: 'assistant', stopReason: 'error', errorMessage: 'This operation was aborted' }] })
  for (const reason of ['threshold', 'overflow', 'manual']) {
    assert.deepEqual(hooks.session_before_compact({ reason, willRetry: true, preparation: { tokensBefore: 92070 } }), { cancel: true })
  }
})


test('compaction output budget is independent of the physical-window reservation', () => {
  const hooks: Record<string, (event: any) => any> = {}
  assistantForegroundContextExtension({ text: '', settings: { contextWindow: 524288 } } as AgentRequest, false)({ on: (name: string, handler: any) => { hooks[name] = handler } } as any)
  hooks.agent_start({})
  const preparation = { tokensBefore: 90000, settings: { reserveTokens: 466944, keepRecentTokens: 12288 }, firstKeptEntryId: 'retained' }
  assert.equal(hooks.session_before_compact({ reason: 'threshold', preparation }), undefined)
  assert.equal(preparation.settings.reserveTokens, 8192)
  assert.equal(preparation.settings.keepRecentTokens, 12288)
  assert.equal(preparation.firstKeptEntryId, 'retained')
})


test('foreground cannot defer a growing history indefinitely when idle maintenance is starved', () => {
  const hooks: Record<string, (event: any) => any> = {}
  assistantForegroundContextExtension({ text: 'Next question', settings: { contextWindow: 524288, maxTokens: 32768 } } as AgentRequest)({ on: (name: string, handler: any) => { hooks[name] = handler } } as any)
  for (const tokensBefore of [490000, 510000]) {
    assert.equal(hooks.session_before_compact({ reason: 'threshold', preparation: { tokensBefore } }), undefined)
  }
  assert.deepEqual(hooks.session_before_compact({ reason: 'threshold', preparation: { tokensBefore: 15000 } }), { cancel: true })
})


test('fixed overhead above the idle target does not force foreground compaction', () => {
  const hooks: Record<string, (event: any, context?: any) => any> = {}
  assistantForegroundContextExtension({ text: '', settings: { contextWindow: 524288 } } as AgentRequest)({
    on: (name: string, handler: any) => { hooks[name] = handler },
    getActiveTools: () => ['search'],
    getAllTools: () => [{ name: 'search', description: 'x'.repeat(16000), parameters: {} }],
  } as any)
  const context = { getSystemPrompt: () => 'x'.repeat(16000) }
  assert.deepEqual(hooks.session_before_compact({ reason: 'threshold', preparation: { tokensBefore: 39000 } }, context), { cancel: true })
  assert.deepEqual(hooks.session_before_compact({ reason: 'threshold', preparation: { tokensBefore: 46544 } }, context), { cancel: true })
})

test('personal compaction retention and summary leave room below the next maintenance threshold', () => {
  const request = { text: '', settings: { contextWindow: 524288 } } as AgentRequest
  const policy = assistantContextPolicy(request, 'assistant')
  assert.equal(policy.workingSetTokens, 65536)
  assert.equal(policy.compactionSettings!.keepRecentTokens, 24576)
  const hooks: Record<string, (event: any) => any> = {}
  assistantForegroundContextExtension(request)({ on: (name: string, fn: any) => { hooks[name] = fn } } as any)
  const preparation = { tokensBefore: 90000, settings: policy.compactionSettings }
  hooks.session_before_compact({ reason: 'manual', preparation })
  assert.equal(preparation.settings!.reserveTokens, 8192)
  assert.equal(preparation.settings!.keepRecentTokens, 24576)
})


test('delegated tasks use their model window without the personal working-set or child cap', () => {
  const request = { text: '', settings: { contextWindow: 272000, maxTokens: 128000 } } as AgentRequest
  const child = assistantContextPolicy(request, undefined, true)
  assert.equal(child.request, request)
  assert.equal(child.workingSetTokens, undefined)
  assert.equal(child.compactionSettings, undefined)
})


test('foreground capacity reserves the selected model response budget', () => {
  const policy = assistantContextPolicy({ settings: { contextWindow: 272000, maxTokens: 128000 } } as AgentRequest, 'assistant')
  assert.equal(policy.compactionSettings!.reserveTokens, 132096)
})
