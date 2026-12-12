import assert from 'node:assert/strict'
import test from 'node:test'
import { taskArguments, watchTask } from './task-interaction.ts'

test('agent commands require an explicit task and preserve message text', () => {
  assert.throws(() => taskArguments(['send', 'hi']), /--task/)
  assert.throws(() => taskArguments(['interrupt', '--task', 'a', '--queue', 'hi']), /Choose/)
  assert.equal(taskArguments(['run', 'hi']).wait, true)
  assert.equal(taskArguments(['send', '--task', 'a', '--json', 'hi']).wait, false)
  assert.equal(taskArguments(['send', '--task', 'a', '--', '--literal']).text, '--literal')
  assert.equal(taskArguments(['send', '--task', 'a', '--message-file', '/tmp/note']).file, '/tmp/note')
})

test('watch preserves run ownership and reads through paginated terminal events', async () => {
  const events: any[] = [], cursors: number[] = []
  const event = (seq: number, runId: string, type: string, text?: string) => ({ seq, taskId: 'a', at: 0, payload: { type: 'agent', runId, event: { id: runId, type, text } } })
  const result = await watchTask(async (_method, input) => {
    cursors.push(input!.after as number)
    return cursors.length === 1 ? { events: [event(1, 'other', 'done'), event(2, 'run', 'delta', 'Hello')], activeRun: undefined } : { events: [event(3, 'run', 'done')] }
  }, 'a', 'run', 0, event => events.push(event))
  assert.equal(result, 'done'); assert.deepEqual(cursors, [0, 2]); assert.equal(events[0].text, 'Hello')
})

test('receipt distinguishes accepted input from actual session consumption across event ordering', async () => {
  const { inputReceipt } = await import('./task-interaction.ts')
  for (const consumed of [true, false]) {
    let page = 0
    const result = await inputReceipt(async () => ({ events: page++ ? [] : [
      ...(consumed ? [{ seq: 1, payload: { type: 'agent', runId: 'r', event: { type: 'input-delivery', inputDelivery: { messageId: 'm', state: 'consumed' } } } }] : []),
      { seq: 2, payload: { type: 'request', runId: 'r', messageId: 'm', delivery: 'steer' } },
      { seq: 3, payload: { type: 'agent', runId: 'r', event: { type: 'error' } } },
    ] }), 't', 'm')
    assert.equal(result.delivery, consumed ? 'consumed' : 'unconfirmed')
  }
})
