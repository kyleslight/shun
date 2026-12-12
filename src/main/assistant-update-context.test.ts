import test from 'node:test'
import assert from 'node:assert/strict'
import { assistantUpdateContext, updateHeading } from './assistant-update-context.ts'

const updates = Array.from({ length: 308 }, (_, index) => ({ id: `report-${index}`, text: `Exact report ${index}`, taskId: `task-${index}` }))
const entry = (ids: string[], time: number) => ({ type: 'custom_message', customType: 'shun.assistant.updates', timestamp: new Date(time).toISOString(), details: { ids } })
const message = (items: typeof updates, time: number) => ({ role: 'custom', customType: 'shun.assistant.updates', timestamp: time, content: updateHeading + JSON.stringify(items), display: false }) as any

test('legacy last-ten consumption does not reinterpret hundreds of older reports as pending', () => {
  const entries = [entry(updates.slice(-10).map(item => item.id), 1000)]
  assert.deepEqual(assistantUpdateContext(updates, entries).pending, [])
  const fresh = { id: 'new', text: 'Complete new result with important middle conditions.' }
  assert.deepEqual(assistantUpdateContext([...updates, fresh], entries).pending, [fresh])
})

test('restarted context excludes the legacy replay batch without mutating transcript or losing fresh results', () => {
  const initial = updates.slice(-10)
  const fresh = { id: 'new', text: 'Critical condition in new report', taskId: 'new-task' }
  const replay = [...updates.slice(0, -10), fresh]
  const entries = [entry(initial.map(item => item.id), 1000), entry(replay.map(item => item.id), 2000)]
  const first = message(initial, 1000), bad = message(replay, 2000)
  const original = bad.content
  const ordinary = { role: 'user', content: 'Continue' } as any
  const policy = assistantUpdateContext([...updates, fresh], entries)
  const projected = policy.project([first, bad, ordinary])
  assert.equal(projected[0], first)
  assert.equal(projected[2], ordinary)
  assert.deepEqual(JSON.parse((projected[1] as any).content.slice(updateHeading.length)), [fresh])
  assert.equal(bad.content, original)
  assert.deepEqual(policy.pending, [])
})

test('all genuinely new reports survive even when there are more than ten', () => {
  const policy = assistantUpdateContext(updates, [entry(['report-280'], 1000)])
  assert.deepEqual(policy.pending, updates.slice(281))
  const historical = message(updates.slice(0, 280), 2000)
  const repaired = assistantUpdateContext(updates, [entry(['report-280'], 1000), entry(updates.slice(0,280).map(x=>x.id), 2000)])
  assert.deepEqual(repaired.project([historical]), [])
})

test('unknown delivery provenance is preserved instead of guessed away', () => {
  const unknown = message([{id:'missing',text:'Keep the evidence',taskId:'a'}], 3000)
  assert.equal(assistantUpdateContext(updates, []).project([unknown])[0], unknown)
})
