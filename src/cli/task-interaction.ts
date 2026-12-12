import { readFile } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import { hostToolLabel, type HostCall, type HostSnapshot } from '../host/protocol.ts'
import type { TaskEventEnvelope } from '../shared.ts'

export const taskCommands = ['run', 'send', 'continue', 'interrupt', 'stop', 'watch', 'status']
export function taskArguments(args: string[]) {
  const words: string[] = []
  let taskId: string | undefined, file: string | undefined, messageId: string | undefined, json = false, queue = false, wait = args[0] === 'run' || args[0] === 'watch'
  for (let i = 1; i < args.length; i++) {
    const arg = args[i]
    if (arg === '--') { words.push(...args.slice(i + 1)); break }
    if (['--task', '--session', '--workspace', '--message-file', '--message-id'].includes(arg)) {
      const value = args[++i]
      if (!value || value.startsWith('--')) throw Error(`Provide a value for ${arg}.`)
      if (arg === '--task' || arg === '--session') taskId = value
      if (arg === '--message-file') file = value
      if (arg === '--message-id') messageId = value
      continue
    }
    if (arg === '--json') { json = true; continue }
    if (arg === '--queue') { queue = true; continue }
    if (arg === '--wait') { wait = true; continue }
    if (['--write', '--no-workspace'].includes(arg)) continue
    if (arg.startsWith('--')) throw Error(`Unknown option: ${arg}`)
    words.push(arg)
  }
  if (file && words.length) throw Error('Use message text or --message-file, not both.')
  if (queue && args[0] === 'interrupt') throw Error('Choose interruption or queued delivery, not both.')
  if (args[0] !== 'run' && !taskId) throw Error(`Use shun ${args[0]} --task <id>.`)
  return { command: args[0], taskId, file, messageId, text: words.join(' '), json, queue, wait }
}

export async function watchTask(call: HostCall, taskId: string, runId: string, after: number, output: (event: any) => void, signal?: AbortSignal) {
  let sequence = after, terminal: string | undefined
  while (true) {
    signal?.throwIfAborted()
    const batch = await call('task.events', { taskId, after: sequence })
    for (const envelope of batch.events as TaskEventEnvelope[]) {
      if (envelope.seq <= sequence) continue
      sequence = envelope.seq
      const payload = envelope.payload
      if (payload.type !== 'agent' || payload.runId !== runId) continue
      output(payload.event)
      if (['done', 'cancelled', 'error'].includes(payload.event.type)) terminal = payload.event.type
    }
    // A snapshot-only older host can still be observed, including terminal errors.
    if (batch.snapshot) throw Error('Update Shun Desktop to stream this conversation through the CLI.')
    if (terminal) return terminal
    if (!batch.activeRun && !batch.events.length) throw Error('No completion event was available. Inspect shun status --task ' + taskId)
    await new Promise(resolve => setTimeout(resolve, 150))
  }
}

export async function taskCommand(call: HostCall, args: string[], workspace: string) {
  const opts = taskArguments(args)
  const print = (value: unknown) => console.log(opts.json ? JSON.stringify(value) : value)
  if (opts.command === 'stop') {
    await call('task.stop', { taskId: opts.taskId })
    print(opts.json ? { taskId: opts.taskId, delivery: 'stopped' } : 'Stopped. History is preserved; use shun continue --task ' + opts.taskId)
    return
  }
  if (opts.command === 'status') {
    if (opts.messageId) { print(await inputReceipt(call, opts.taskId!, opts.messageId)); return }
    const snapshot = await call('task.snapshot', { taskId: opts.taskId }) as HostSnapshot
    print(opts.json ? snapshot : `${snapshot.task.id}\t${snapshot.activeRun ? 'running' : 'idle'}\t${snapshot.task.title}\n${snapshot.turns.findLast(turn => turn.role === 'assistant')?.content || ''}`)
    return
  }
  const message = opts.file ? await readFile(opts.file, 'utf8') : opts.text || (opts.command === 'continue' ? 'Continue the current task.' : '')
  if (opts.command !== 'watch' && !message.trim()) throw Error('Provide message text or --message-file <path>.')
  const taskId = opts.taskId || (await call('task.create', { workspace })).id
  const snapshot = await call('task.snapshot', { taskId }) as HostSnapshot
  let runId = snapshot.activeRun
  if (opts.command !== 'watch') {
    const result = await call('task.input', { taskId, text: message, messageId: randomUUID(), mode: opts.command === 'interrupt' ? 'interrupt' : opts.queue ? 'followUp' : 'steer' })
    runId = result.runId
    const receipt = { taskId, ...result }
    if (opts.json) print(receipt)
    else console.error(`Task: ${taskId}\n${result.delivery === 'queued' ? (opts.queue ? 'Queued after current work.' : 'Queued for the next model turn.') : 'Started.'}`)
    if (!opts.wait) return
  } else if (!runId) {
    print(opts.json ? { taskId, status: 'idle', turns: snapshot.turns.slice(-2) } : snapshot.turns.findLast(turn => turn.role === 'assistant')?.content || 'Task is idle.')
    return
  }
  // Detaching this observer must not cancel somebody else's work. Stop is explicit.
  const detached = new AbortController()
  const detach = () => detached.abort()
  process.once('SIGINT', detach)
  let thinking = false
  const toolStates = new Map<string, string>()
  try {
    const terminal = await watchTask(call, taskId, runId!, snapshot.sequence, event => {
      if (opts.json) print({ taskId, runId, ...event })
      else if (event.type === 'delta') process.stdout.write((event.text || '').replace(/[\x00-\x08\x0b-\x1f\x7f-\x9f]/g, ''))
      else if (event.type === 'reasoning' && !thinking) { thinking = true; console.error('Thinking…') }
      else if (event.type === 'tool' && event.tool && toolStates.get(event.tool.id) !== event.tool.state) { thinking = false; toolStates.set(event.tool.id, event.tool.state); console.error(`${hostToolLabel(event.tool)} · ${event.tool.state}`) }
      else if (event.type === 'input-delivery') console.error(`Message ${event.inputDelivery.messageId}: ${event.inputDelivery.state}`)
      else if (event.type === 'error') console.error(event.text)
    }, detached.signal)
    if (terminal === 'error') process.exitCode = 1
    if (terminal === 'cancelled') process.exitCode = 130
    if (!opts.json) process.stdout.write('\n')
  } catch (error) {
    if (!detached.signal.aborted) throw error
    console.error(`Detached. Task continues; shun watch --task ${taskId}`)
  } finally { process.off('SIGINT', detach) }
}

/** Read acceptance and consumption separately; a terminal run never implies delivery. */
export async function inputReceipt(call: HostCall, taskId: string, messageId: string) {
  let after = 0, runId: string | undefined, state = 'unknown'
  const terminal = new Set<string>()
  let consumed: string | undefined
  while (true) {
    const batch = await call('task.events', { taskId, after })
    for (const envelope of batch.events as TaskEventEnvelope[]) {
      after = Math.max(after, envelope.seq)
      const p = envelope.payload
      if (p.type === 'request' && p.messageId === messageId) { runId = p.runId; state = p.delivery ? 'queued' : 'started' }
      if (p.type === 'agent') {
        if (p.event.inputDelivery?.messageId === messageId) consumed = p.event.inputDelivery.state
        if (['done', 'cancelled', 'error'].includes(p.event.type)) terminal.add(p.runId)
      }
    }
    if (!batch.events.length) break
  }
  return { taskId, messageId, runId, delivery: consumed || (state === 'queued' && runId && terminal.has(runId) ? 'unconfirmed' : state) }
}
