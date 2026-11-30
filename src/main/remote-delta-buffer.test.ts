import assert from 'node:assert/strict'
import test from 'node:test'
import { RemoteDeltaBuffer } from './remote-delta-buffer.ts'

test('remote streaming paints first text immediately, preserves all text and flushes before completion', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const output: string[] = []
  const buffer = new RemoteDeltaBuffer((_task, _run, text) => output.push(text))
  buffer.push('task', 'run', 'first')
  assert.deepEqual(output, ['first'])
  buffer.push('task', 'run', ' second')
  t.mock.timers.tick(249)
  assert.equal(output.length, 1)
  buffer.push('task', 'run', ' third')
  t.mock.timers.tick(1)
  assert.deepEqual(output, ['first', ' second third'])
  buffer.push('task', 'run', ' final')
  buffer.flush('task', 'run')
  output.push('done')
  t.mock.timers.tick(1000)
  assert.deepEqual(output, ['first', ' second third', ' final', 'done'])
})

test('remote coalescing isolates concurrent tasks and bounds a burst', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const output: string[] = []
  const buffer = new RemoteDeltaBuffer((task, run, text) => output.push(`${task}/${run}:${text}`))
  buffer.push('a', 'r', '1'); buffer.push('b', 'r', '2')
  buffer.push('a', 'r', '3'); buffer.push('b', 'r', '4')
  buffer.flush('a', 'r')
  assert.deepEqual(output, ['a/r:1', 'b/r:2', 'a/r:3'])
  t.mock.timers.tick(250)
  assert.equal(output.at(-1), 'b/r:4')
  buffer.push('b', 'r', 'x'.repeat(32768))
  assert.equal(output.at(-1)?.length, 32772)
  buffer.flush('b', 'r')
})

test('one minute of 60 Hz text becomes at most 241 frames without losing text', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const output: string[] = []
  const buffer = new RemoteDeltaBuffer((_task, _run, text) => output.push(text))
  for (let i = 0; i < 3600; i++) { buffer.push('t', 'r', 'x'); t.mock.timers.tick(1000 / 60) }
  buffer.flush('t', 'r')
  assert.equal(output.join('').length, 3600)
  assert.ok(output.length <= 241, `frames: ${output.length}`)
})
