import assert from 'node:assert/strict'
import test from 'node:test'
import { SessionInputHandle } from './session-input.ts'
import { applyRequestedTaskTurn } from '../renderer/src/task-runtime.ts'
import { recoverTaskEvents } from '../task-event-recovery.ts'
import type { Task, TaskEventEnvelope } from '../shared.ts'

test('input waits for startup, remains run-scoped and fails if startup ends', async () => {
  const a = new SessionInputHandle(), b = new SessionInputHandle(), seen: string[] = []
  const sending = a.send({ text: 'Correction', mode: 'steer' })
  b.bind({ send: async () => { throw Error('Wrong task') } })
  a.bind({ send: async input => { seen.push(input.text) } })
  await sending; assert.deepEqual(seen, ['Correction'])
  a.close(); await assert.rejects(a.send({ text: 'Late', mode: 'steer' }), /ended/)
  const failed = new SessionInputHandle(), pending = failed.send({ text: 'Early', mode: 'steer' })
  failed.close(); await assert.rejects(pending, /ended/)
})

test('steering adds the user message without erasing output or creating a second assistant', () => {
  const task = { id: 'task', updatedAt: 1, turns: [{ id: 'run', role: 'assistant', content: 'Before' }] } as Task
  const input: TaskEventEnvelope = { taskId: 'task', seq: 3, at: 3, payload: { type: 'request', delivery: 'steer', messageId: 'correction', runId: 'run', text: 'Change it' } }
  const result = applyRequestedTaskTurn([task], input)[0]
  assert.equal(result.turns.length, 2); assert.equal(result.turns[0].content, 'Before')
  assert.equal(applyRequestedTaskTurn([result], input)[0].turns.length, 2)
  const events: TaskEventEnvelope[] = [
    { taskId: 'task', seq: 1, at: 1, payload: { type: 'request', runId: 'run', text: 'Start' } },
    { taskId: 'task', seq: 2, at: 2, payload: { type: 'agent', runId: 'run', event: { id: 'run', type: 'delta', text: 'Before' } } }, input,
    { taskId: 'task', seq: 4, at: 4, payload: { type: 'agent', runId: 'run', event: { id: 'run', type: 'delta', text: 'After' } } },
    { taskId: 'task', seq: 5, at: 5, payload: { type: 'agent', runId: 'run', event: { id: 'run', type: 'done' } } },
  ]
  assert.equal(recoverTaskEvents(result, events).turns[0].content, 'BeforeAfter')
})
