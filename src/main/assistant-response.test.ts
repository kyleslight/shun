import assert from 'node:assert/strict'
import test from 'node:test'
import { assistantResponseExtension } from './assistant-response.ts'

test('personal response policy preserves configured reasoning and provider payload on every request', () => {
  const hooks: Record<string, Function> = {}
  assistantResponseExtension()({ on: (name: string, handler: Function) => { hooks[name] = handler } } as any)
  assert.equal(hooks.before_provider_request, undefined)
  assert.equal(hooks.context, undefined)
  assert.ok(hooks.before_agent_start)
})

test('request priority is explicit deployment configuration and leaves other protocols unchanged', async () => {
  const { assistantRequestPriorityExtension } = await import('./assistant-response.ts')
  for (const [parameter, background, api, expected] of [
    ['priority', true, 'openai-completions', 'background'],
    ['priority', false, 'openai-completions', 'foreground'],
    [undefined, true, 'openai-completions', undefined],
    ['priority', true, 'openai-responses', undefined],
  ] as const) {
    const hooks: Record<string, Function> = {}
    assistantRequestPriorityExtension(parameter, background)({ on: (name: string, handler: Function) => { hooks[name] = handler } } as any)
    const payload = { model: 'same-model', messages: [] }
    const result = hooks.before_provider_request({ payload }, { model: { api } })
    assert.equal(result?.priority, expected)
    if (result) assert.equal(result.model, payload.model)
    assert.deepEqual(payload, { model: 'same-model', messages: [] })
  }
})

test('response policy never replaces the session context with a short first-request history', () => {
  const hooks: Record<string, Function> = {}
  assistantResponseExtension()({ on: (name: string, handler: Function) => { hooks[name] = handler } } as any)
  assert.equal(hooks.context, undefined)
  assert.ok(hooks.before_agent_start)
})
