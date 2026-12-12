import test from 'node:test'
import assert from 'node:assert/strict'
import { projectAssistantEvidence, assistantEvidenceExtension } from './assistant-evidence.ts'

test('personal evidence projection preserves calls, errors and originals while bounding large results', () => {
  const user = { role: 'user', content: 'Exact current requirements' }
  const call = { role: 'assistant', content: [{ type: 'toolCall', id: 'a', name: 'read', arguments: {} }] }
  const text = 'START ' + 'details '.repeat(10000) + ' END'
  const result = { role: 'toolResult', toolCallId: 'a', toolName: 'read', isError: true, content: [{ type: 'text', text }] }
  const projected = projectAssistantEvidence([user, call, result, { role: 'user', content: 'Next question' }] as any) as any[]
  assert.equal(projected[0], user)
  assert.equal(projected[1], call)
  assert.equal(result.content[0].text, text)
  assert.equal(projected[2].isError, true)
  assert.ok(projected[2].content[0].text.length < 12400)
  assert.match(projected[2].content[0].text, /history_read_result/)
  assert.match(projected[2].content[0].text, /START/)
  assert.match(projected[2].content[0].text, /END/)
})

test('exact result pages recover all original text across restart-shaped session entries', async () => {
  let tool: any
  assistantEvidenceExtension({ registerTool: (definition: any) => { tool = definition }, on() {} } as any)
  const text = 'a'.repeat(12000) + 'Important exception: do not publish.' + 'b'.repeat(15000)
  const ctx = { sessionManager: { getBranch: () => [{ type: 'message', message: { role: 'toolResult', toolCallId: 'a', content: [{ type: 'text', text }] } }] } }
  let recovered = '', offset = 0
  do {
    const result = await tool.execute('read', { toolCallId: 'a', offset }, undefined, undefined, ctx)
    const page = JSON.parse(result.content[0].text)
    recovered += page.text
    offset = page.nextOffset
  } while (offset !== undefined)
  assert.equal(recovered, text)
  await assert.rejects(tool.execute('read', { toolCallId: 'other' }, undefined, undefined, ctx), /not found/)
})

test('a nearly exhausted block budget cannot replay a whole trailing block', () => {
  const messages = [{ role: 'toolResult', toolName: 'read', toolCallId: 'blocks', content: [
    { type: 'text', text: 'a'.repeat(11999) }, { type: 'text', text: 'b'.repeat(50000) },
  ] }]
  const projected = projectAssistantEvidence(messages as any) as any[]
  assert.ok(JSON.stringify(projected).length < 12700)
  assert.equal(messages[0].content[1].text.length, 50000)
})


test('current-turn evidence survives subsequent tool batches', () => {
  const user = { role: 'user', content: 'Check the source' }
  const call = { role: 'assistant', content: [{ type: 'toolCall', id: 'a', name: 'web_read', arguments: {} }] }
  const result = { role: 'toolResult', toolCallId: 'a', toolName: 'web_read', content: [{ type: 'text', text: 'a'.repeat(6000) + 'Important qualification' + 'b'.repeat(6000) }] }
  const messages = [user, call, result]
  assert.equal(projectAssistantEvidence(messages as any)[2], result)
  const later = projectAssistantEvidence([...messages, { ...call, content: [{ type: 'toolCall', id: 'b', name: 'read', arguments: {} }] }] as any)
  assert.equal(later[2], result)
  assert.match(JSON.stringify(later[2]), /Important qualification/)
  assert.match(result.content[0].text, /Important qualification/)
})

test('parallel current evidence is not silently clipped to meet a latency budget', () => {
  const call = { role: 'assistant', content: [{ type: 'toolCall', id: 'a', name: 'read', arguments: {} }] }
  const image = { type: 'image', data: 'untouched', mimeType: 'image/png' }
  const results = ['a', 'b'].map(toolCallId => ({ role: 'toolResult', toolCallId, toolName: 'read', content: [{ type: 'text', text: 'x'.repeat(80000) }, image] }))
  const projected = projectAssistantEvidence([{ role: 'user', content: 'Read both' }, call, ...results] as any) as any[]
  assert.equal(projected[2], results[0])
  assert.equal(projected[3], results[1])
  assert.equal(projected[2].content[1], image)
  assert.equal(('text' in results[0].content[0] ? results[0].content[0].text.length : 0), 80000)
})
