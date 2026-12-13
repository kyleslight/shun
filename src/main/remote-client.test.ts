import assert from 'node:assert/strict'
import { randomBytes } from 'node:crypto'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { hostname } from 'node:os'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { WebSocket, WebSocketServer } from 'ws'
import type { RemoteDesktopConnectionEvent, RemoteDesktopEventBatch, RemoteTerminalFrame, TaskEventEnvelope } from '../shared.ts'
import { RemoteClientService, pairingDialError } from './remote-client.ts'
import { parsePairingCode } from './remote-protocol.ts'
import { RemoteRelayService } from './remote-service.ts'

// A machine-wide proxy would send these dials somewhere else; a loopback test
// must talk to the loopback relay it just started.
for (const key of ['HTTPS_PROXY', 'https_proxy', 'ALL_PROXY', 'all_proxy']) process.env[key] = ''

/**
 * The smallest relay that behaves like the deployed one where it matters: it
 * forwards frames to the opposite role, refuses a controller before its
 * execution node, and can drop one side to imitate a network that went away.
 */
function loopbackRelay() {
  let hostFrames = 0
  let mobileCloses = 0
  const presencePeers = new Set<WebSocket>()
  const channels = new Map<string, Map<string, Set<WebSocket>>>()
  const upgraded = new WebSocketServer({ noServer: true })
  const roleSockets = (channelId: string, role: string) => channels.get(channelId)?.get(role) ?? new Set<WebSocket>()
  const server: Server = createServer((_request, response) => { response.writeHead(200); response.end('shun-relay') })
  server.on('upgrade', (request, socket, head) => {
    const url = new URL(request.url || '/', 'http://127.0.0.1')
    const match = /^\/v1\/(pair|link)\/([A-Za-z0-9_-]{24,128})$/.exec(url.pathname)
    const role = url.searchParams.get('role')
    if (!match || (role !== 'desktop' && role !== 'mobile')) return socket.destroy()
    const channelId = match[2]
    if (role === 'mobile' && roleSockets(channelId, 'desktop').size === 0) {
      socket.write('HTTP/1.1 409 Conflict\r\n\r\n')
      socket.end()
      return
    }
    upgraded.handleUpgrade(request, socket, head, client => {
      const roles = channels.get(channelId) ?? new Map<string, Set<WebSocket>>()
      channels.set(channelId, roles)
      const peers = roles.get(role) ?? new Set<WebSocket>()
      roles.set(role, peers)
      peers.add(client)
      if (url.searchParams.get('presence') === '1') presencePeers.add(client)
      const presence = () => {
        const online = [...roleSockets(channelId, 'mobile')].some(peer => peer.readyState === WebSocket.OPEN)
        for (const peer of roleSockets(channelId, 'desktop')) if (presencePeers.has(peer) && peer.readyState === WebSocket.OPEN) peer.send(JSON.stringify({ type: 'relay.presence', online }))
      }
      if (match[1] === 'link') presence()
      client.on('message', (data, isBinary) => {
        if (match[1] === 'link' && role === 'desktop') hostFrames++
        for (const peer of roleSockets(channelId, role === 'desktop' ? 'mobile' : 'desktop')) {
          if (peer.readyState === WebSocket.OPEN) peer.send(data, { binary: isBinary })
        }
      })
      client.on('close', () => { peers.delete(client); presencePeers.delete(client); if (match[1] === 'link') { presence(); if (role === 'mobile') mobileCloses++ } })
    })
  })
  const listening = new Promise<string>(resolve => server.listen(0, '127.0.0.1', () => {
    const address = server.address()
    resolve(`ws://127.0.0.1:${typeof address === 'object' && address ? address.port : 0}`)
  }))
  return {
    url: listening,
    stats: () => ({ hostFrames, mobileCloses }),
    /** Everything a role holds, closed at once: the link has to notice and recover. */
    drop(role: string) {
      for (const roles of channels.values()) for (const socket of roles.get(role) ?? []) socket.close()
    },
    async stop() {
      for (const roles of channels.values()) for (const sockets of roles.values()) for (const socket of sockets) socket.terminate()
      await new Promise<void>(resolve => upgraded.close(() => resolve()))
      await new Promise<void>(resolve => server.close(() => resolve()))
    },
  }
}

const identity = (value: string) => value

async function until<T>(check: () => T | Promise<T>, what: string, timeoutMs = 10_000): Promise<NonNullable<T>> {
  const deadline = Date.now() + timeoutMs
  for (;;) {
    const value = await check()
    if (value) return value as NonNullable<T>
    if (Date.now() > deadline) throw Error(`Timed out waiting for ${what}.`)
    await new Promise(resolve => setTimeout(resolve, 20))
  }
}

function taskEvent(seq: number, text = `chunk ${seq}`): TaskEventEnvelope {
  return {
    taskId: 'task_1',
    seq,
    at: Date.now(),
    payload: { type: 'agent', runId: 'run_1', event: { id: 'run_1', type: 'delta', text } },
  }
}

function otherTaskEvent(seq: number): TaskEventEnvelope {
  return {
    taskId: 'task_2',
    seq,
    at: Date.now(),
    payload: { type: 'agent', runId: 'run_2', event: { id: 'run_2', type: 'delta', text: `other ${seq}` } },
  }
}

/** Something that happens to another task, as opposed to text arriving in it. */
function otherTaskRunEvent(seq: number): TaskEventEnvelope {
  return {
    taskId: 'task_2',
    seq,
    at: Date.now(),
    payload: { type: 'request', runId: 'run_2', messageId: 'message_2', text: 'do the other thing' },
  }
}

type Harness = {
  host: RemoteRelayService
  client: RemoteClientService
  batches: RemoteDesktopEventBatch[]
  states: RemoteDesktopConnectionEvent[]
  terminals: RemoteTerminalFrame[]
  commands: string[]
  relay: Awaited<ReturnType<typeof loopbackRelay>>
  /** The execution node's own pairing file, for asserting what it persisted. */
  hostStateFile: string
  stop(): Promise<void>
}

async function harness(request?: (frame: { id: string; kind: string; payload: Record<string, unknown> }) => Promise<unknown>): Promise<Harness> {
  const directory = await mkdtemp(join(tmpdir(), 'shun-remote-client-'))
  const relay = loopbackRelay()
  const url = await relay.url
  const commands: string[] = []
  const batches: RemoteDesktopEventBatch[] = []
  const states: RemoteDesktopConnectionEvent[] = []
  const terminals: RemoteTerminalFrame[] = []
  const host = new RemoteRelayService({
    stateFile: join(directory, 'remote-links.json'),
    protect: identity,
    unprotect: identity,
    relayUrl: url,
    request: (frame, linkId) => {
      commands.push(frame.kind)
      // The deployed dispatch answers a watch declaration in the process that
      // holds the links, so the harness does the same instead of routing it
      // through a renderer that is not there.
      if (frame.kind === 'task.watch') return Promise.resolve(host.setWatchedTasks(linkId, frame.payload.taskIds))
      return request ? request(frame) : Promise.resolve([])
    },
  })
  const client = new RemoteClientService({
    stateFile: join(directory, 'remote-client.json'),
    protect: identity,
    unprotect: identity,
    onEvent: batch => batches.push(batch),
    onState: state => states.push(state),
    onTerminal: frame => terminals.push(frame),
  })
  return {
    host,
    client,
    batches,
    states,
    terminals,
    commands,
    relay,
    hostStateFile: join(directory, 'remote-links.json'),
    async stop() {
      client.stop()
      host.stop()
      await relay.stop()
      await rm(directory, { recursive: true, force: true })
    },
  }
}

test('a Desktop pairs with another Shun and drives its tasks over the relay', async () => {
  const remote = await harness(async frame => frame.kind === 'tasks.list'
    ? [{ id: 'task_1', title: 'Remote task', workspace: '/tmp/work', status: 'idle', updatedAt: 1, createdAt: 1 }]
    : [])
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    const paired = await remote.client.pair(pairing.qr)
    assert.equal(paired.name, 'Studio Mac')
    assert.equal(paired.id, JSON.parse(pairing.qr).desktopIdentityPublicKey)

    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    const tasks = await remote.client.request(desktop.id, 'tasks.list') as Array<{ id: string }>
    assert.deepEqual(tasks.map(task => task.id), ['task_1'])
    assert.deepEqual(remote.commands, ['tasks.list'])

    await until(() => remote.host.pairedDevices()[0]?.connected, 'the execution node to hold the link')
    await remote.host.pushTaskEvent(taskEvent(1))
    const first = (await until(() => remote.batches[0], 'the first pushed event')).events[0]
    assert.equal(first.seq, 1)
    assert.equal(first.taskId, 'task_1')
    assert.equal(first.type, 'turn.delta')
  } finally {
    await remote.stop()
  }
})

test('a controller that names the task it is looking at is streamed it, and still told about the others', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    await until(() => remote.host.pairedDevices()[0]?.connected, 'the execution node to hold the link')
    const received = () => remote.batches.flatMap(batch => batch.events)

    await remote.client.request(desktop.id, 'tasks.list')
    // A controller that has said nothing is sent everything. The phone client
    // is written against this call not existing, and reading its silence as
    // "watching nothing" would cut the stream out of its own conversation.
    await remote.host.pushTaskEvent(otherTaskEvent(2))
    await until(() => received().some(event => event.taskId === 'task_2' && event.type === 'turn.delta'), 'an unprompted delta for another task')

    remote.client.watchTasks(desktop.id, ['task_1'])
    await until(() => remote.commands.includes('task.watch'), 'the declaration to reach the peer')

    // The conversation being watched streams exactly as it did before.
    await remote.host.pushTaskEvent(taskEvent(3))
    await until(() => received().some(event => event.seq === 3 && event.type === 'turn.delta'), 'the watched delta')

    // Another task's text is what a controller showing this one never reads.
    await remote.host.pushTaskEvent(otherTaskEvent(4))
    await new Promise(resolve => setTimeout(resolve, 150))
    assert.equal(received().some(event => event.seq === 4), false)

    // What moves its row still arrives, which is what the task list follows: a
    // list that stopped updating would be a worse list, not a cheaper one.
    await remote.host.pushTaskEvent(otherTaskRunEvent(5))
    await until(() => received().some(event => event.seq === 5 && event.type === 'run.started'), 'the other task starting')

    await remote.host.pushTaskEvent(otherTaskRunEvent(51), { quiet: true })
    await new Promise(resolve => setTimeout(resolve, 150))
    assert.equal(received().some(event => event.seq === 51), false)
    await remote.host.pushTaskEvent(taskEvent(52), { quiet: true })
    await until(() => received().some(event => event.seq === 52), 'an explicitly viewed background check')
    assert.equal((received().find(event => event.seq === 52)?.payload as { silent?: boolean }).silent, true)

    // Opening another task moves the stream with it rather than stopping it.
    remote.client.watchTasks(desktop.id, ['task_2'])
    await until(() => remote.commands.filter(kind => kind === 'task.watch').length === 2, 'the second declaration to reach the peer')
    await remote.host.pushTaskEvent(otherTaskEvent(6))
    await until(() => received().some(event => event.seq === 6), 'the newly watched task')
    await remote.host.pushTaskEvent(taskEvent(7))
    await new Promise(resolve => setTimeout(resolve, 150))
    assert.equal(received().some(event => event.seq === 7), false)
  } finally {
    await remote.stop()
  }
})

test('a link that reconnected says again which task it is looking at', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    const declarations = () => remote.commands.filter(kind => kind === 'task.watch').length

    remote.client.watchTasks(desktop.id, ['task_1'])
    await until(() => declarations() === 1, 'the first declaration')

    // The peer may have restarted with no memory of it, so the link that holds
    // the answer is what says it again rather than a window that may be gone.
    remote.relay.drop('mobile')
    await until(() => declarations() >= 2, 'the declaration to be written again')
    await until(() => remote.host.pairedDevices()[0]?.connected, 'the link to come back')

    await remote.host.pushTaskEvent(taskEvent(9))
    await until(() => remote.batches.flatMap(batch => batch.events).some(event => event.seq === 9), 'a delta after the reconnect')
    await remote.host.pushTaskEvent(otherTaskEvent(10))
    await new Promise(resolve => setTimeout(resolve, 150))
    assert.equal(remote.batches.flatMap(batch => batch.events).some(event => event.seq === 10), false)
  } finally {
    await remote.stop()
  }
})

test('a conversation resumes incrementally, and a skipped sequence asks for a resync', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    await until(() => remote.host.pairedDevices()[0]?.connected, 'the execution node to hold the link')

    await remote.host.pushTaskEvent(taskEvent(1))
    await remote.host.pushTaskEvent(taskEvent(2))
    await until(() => remote.batches.flatMap(batch => batch.events).length === 2, 'both deltas')
    assert.ok(remote.batches.every(batch => batch.staleTasks.length === 0))

    // Either side can lose pushes while a link is down; the gap is what says so.
    await remote.host.pushTaskEvent(taskEvent(5))
    const gap = await until(() => remote.batches.find(batch => batch.staleTasks.includes('task_1')), 'the gap to be reported')
    assert.equal(gap.events.at(-1)?.seq, 5)

    // A redelivered event is applied once: the cursor is what makes that true.
    const delivered = remote.batches.flatMap(batch => batch.events).length
    await remote.host.pushTaskEvent(taskEvent(5))
    await new Promise(resolve => setTimeout(resolve, 200))
    assert.equal(remote.batches.flatMap(batch => batch.events).length, delivered)

    const snapshot = await remote.client.request(desktop.id, 'task.snapshot', { taskId: 'task_1' })
    assert.ok(snapshot !== undefined)
  } finally {
    await remote.stop()
  }
})

test('a streaming run reaches the view in batches rather than one message per event', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    await until(() => remote.host.pairedDevices()[0]?.connected, 'the execution node to hold the link')

    for (let seq = 1; seq <= 120; seq += 1) await remote.host.pushTaskEvent(taskEvent(seq))
    const events = await until(
      () => remote.batches.flatMap(batch => batch.events).length === 120 ? remote.batches.flatMap(batch => batch.events) : undefined,
      'every delta',
    )
    assert.deepEqual(events.map(event => event.seq), Array.from({ length: 120 }, (_, index) => index + 1))
    assert.ok(remote.batches.length < 120, `expected batching, got ${remote.batches.length} messages for 120 events`)
  } finally {
    await remote.stop()
  }
})

test('a link that drops comes back, finishes the command that was in flight, and tells the view to resync', async () => {
  let calls = 0
  const remote = await harness(async () => {
    calls += 1
    await new Promise(resolve => setTimeout(resolve, 700))
    return { accepted: true }
  })
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    await until(() => remote.host.pairedDevices()[0]?.connected, 'the execution node to hold the link')

    const inFlight = remote.client.request(desktop.id, 'task.rename', { taskId: 'task_1', title: 'Renamed' })
    await new Promise(resolve => setTimeout(resolve, 100))
    remote.relay.drop('mobile')

    assert.deepEqual(await inFlight, { accepted: true })
    // The retransmit carries the same request id, so the peer answers from its
    // cache instead of running the command twice.
    assert.equal(calls, 1)
    const resumed = await until(() => remote.states.find(state => state.connected && state.resumed), 'the resumed link')
    assert.equal(resumed.id, desktop.id)
  } finally {
    await remote.stop()
  }
})

test('a terminal frame reaches the controller live, without entering the task stream', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'the link to come up')
    const device = await until(() => remote.host.pairedDevices()[0], 'the paired link')

    await remote.host.pushToLink(device.id, { type: 'terminal.data', taskId: 'task_1', terminalId: 'terminal_1', data: 'hello' })
    const frame = await until(() => remote.terminals[0], 'the terminal frame')
    assert.deepEqual(frame, { type: 'terminal.data', desktopId: desktop.id, taskId: 'task_1', terminalId: 'terminal_1', data: 'hello' })

    await remote.host.pushToLink(device.id, { type: 'terminal.exit', taskId: 'task_1', terminalId: 'terminal_1', exitCode: 3 })
    const exit = await until(() => remote.terminals[1], 'the exit frame')
    assert.deepEqual(exit, { type: 'terminal.exit', desktopId: desktop.id, taskId: 'task_1', terminalId: 'terminal_1', exitCode: 3 })
    // Terminal output is a live stream: it never becomes a task event, so it
    // never marks a conversation as gapped.
    assert.deepEqual(remote.batches, [])
  } finally {
    await remote.stop()
  }
})

test('a pairing code must be answered by the identity it names', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    const code = JSON.parse(pairing.qr) as Record<string, unknown>
    const forged = JSON.stringify({ ...code, desktopIdentityPublicKey: randomBytes(44).toString('base64url') })
    await assert.rejects(remote.client.pair(forged), /did not prove the identity/)
  } finally {
    await remote.stop()
  }
})

test('pairing refuses a code it cannot trust before anything is dialled', () => {
  const channelId = randomBytes(24).toString('base64url')
  const key = randomBytes(44).toString('base64url')
  const code = (overrides: Record<string, unknown>) => JSON.stringify({
    version: 1,
    relay: 'wss://relay.shunagent.com',
    channelId,
    desktopEphemeralPublicKey: key,
    desktopIdentityPublicKey: key,
    expiresAt: Date.now() + 60_000,
    ...overrides,
  })

  assert.equal(parsePairingCode(code({})).channelId, channelId)
  assert.throws(() => parsePairingCode('not json'), /not valid/)
  assert.throws(() => parsePairingCode(code({ version: 2 })), /different version/)
  assert.throws(() => parsePairingCode(code({ expiresAt: Date.now() - 1 })), /has expired/)
  assert.throws(() => parsePairingCode(code({ relay: 'ws://relay.example.com' })), /unencrypted relay/)
  assert.throws(() => parsePairingCode(code({ channelId: 'short' })), /not valid/)
  assert.throws(() => parsePairingCode(code({ desktopIdentityPublicKey: 'x' })), /not valid/)
  assert.equal(parsePairingCode(code({ relay: 'ws://127.0.0.1:8787' })).relay, 'ws://127.0.0.1:8787')
})

test('a code nobody is waiting on is answered in words that say what to do next', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'shun-remote-client-'))
  const relay = loopbackRelay()
  const url = await relay.url
  const client = new RemoteClientService({
    stateFile: join(directory, 'remote-client.json'),
    protect: identity,
    unprotect: identity,
  })
  await client.start()
  try {
    const code = JSON.stringify({
      version: 1,
      relay: url,
      channelId: randomBytes(24).toString('base64url'),
      desktopEphemeralPublicKey: randomBytes(44).toString('base64url'),
      desktopIdentityPublicKey: randomBytes(44).toString('base64url'),
      expiresAt: Date.now() + 60_000,
    })
    // The relay says 409 when the other Shun has stopped waiting on that code.
    // That is not a network fault, and the person does not need to learn which
    // relay was dialled: they need to know to go and show a new code.
    const failure = await client.pair(code).then(() => undefined, (error: Error) => error)
    assert.ok(failure, 'pairing should not succeed without a Shun on the other end')
    assert.match(failure.message, /no longer waiting/)
    assert.equal(failure.message.includes('relay.shunagent.com'), false)
    assert.equal(failure.message.includes(url), false)
  } finally {
    client.stop()
    await relay.stop()
    await rm(directory, { recursive: true, force: true })
  }
})

test('a corrupt client state file is never replaced with an empty pairing list', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'shun-remote-client-'))
  const stateFile = join(directory, 'remote-client.json')
  await writeFile(stateFile, 'corrupt-state')
  const client = new RemoteClientService({ stateFile, protect: identity, unprotect: identity })
  try {
    await assert.rejects(client.start(), /Remote client state could not be loaded/)
    assert.equal(await readFile(stateFile, 'utf8'), 'corrupt-state')
  } finally {
    client.stop()
    await rm(directory, { recursive: true, force: true })
  }
})

test('a pairing failure is told in words that say what to do next', () => {
  assert.match(pairingDialError(new Error('Could not reach wss://relay.shunagent.com through a direct connection: Unexpected server response: 409')).message,
    /no longer waiting/)
  assert.equal(pairingDialError(new Error('Could not reach wss://relay.shunagent.com through a direct connection: Unexpected server response: 409')).message.includes('relay.shunagent.com'), false)
  assert.match(pairingDialError(new Error('Unexpected server response: 410')).message, /already been used/)
  assert.match(pairingDialError(new Error('Relay connection timed out.')).message, /did not answer/)
  assert.match(pairingDialError(new Error('connect ECONNREFUSED 127.0.0.1:1')).message, /Could not reach the pairing service: connect ECONNREFUSED/)
})

test('a pairing this machine cannot read leaves the controller able to pair again', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'shun-remote-client-'))
  const stateFile = join(directory, 'remote-client.json')
  await writeFile(stateFile, 'unreadable-secret')
  const client = new RemoteClientService({ stateFile, protect: identity, unprotect: identity })
  try {
    await assert.rejects(client.start(), /Remote client state could not be loaded/)
    // A service left stopped by its own failed load would refuse the pairing the
    // person now has to do, which is the second half of the bug.
    client.resetStoredState()
    assert.deepEqual(client.desktops(), [])
    const code = JSON.stringify({
      version: 1,
      relay: 'ws://127.0.0.1:9',
      channelId: randomBytes(24).toString('base64url'),
      desktopEphemeralPublicKey: randomBytes(44).toString('base64url'),
      desktopIdentityPublicKey: randomBytes(44).toString('base64url'),
      expiresAt: Date.now() + 60_000,
    })
    // It tries to dial, which is what "usable again" means; the port is closed.
    await assert.rejects(client.pair(code), /Could not reach|pairing service/)
  } finally {
    client.stop()
    await rm(directory, { recursive: true, force: true })
  }
})

test('a device paired to this machine is listed by name and can be let go', async () => {
  const remote = await harness()
  await remote.host.start()
  await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const device = await until(() => remote.host.pairedDevices()[0], 'the paired device')

    // The execution node lists the controllers paired to it, and a list of
    // public keys is not a list of machines a person recognises: the controller
    // sends its own name while pairing.
    assert.equal(device.name, hostname().replace(/\.local$/i, ''))

    assert.equal(await remote.host.forgetDevice(device.id), true)
    assert.deepEqual(remote.host.pairedDevices(), [])
    // Forgetting is durable, and doing it twice is not an error.
    assert.equal(await remote.host.forgetDevice(device.id), false)
    const stored = JSON.parse(await readFile(remote.hostStateFile, 'utf8')) as { links: unknown[] }
    assert.deepEqual(stored.links, [])
  } finally {
    await remote.stop()
  }
})


test('offline controllers suppress text frames and reconnect restores streaming', async () => {
  const remote = await harness()
  await remote.host.start(); await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    await until(() => remote.client.desktops().some(item => item.connected), 'connection')
    await remote.host.pushTaskEvent(taskEvent(1))
    await until(() => remote.batches.length, 'first frame')
    remote.client.stop()
    await until(() => remote.relay.stats().mobileCloses > 0, 'offline notification')
    // Allow the notification to reach the host before measuring the background run.
    await new Promise(resolve => setTimeout(resolve, 30))
    const baseline = remote.relay.stats().hostFrames
    for (let i = 2; i < 1002; i++) await remote.host.pushTaskEvent(taskEvent(i))
    await new Promise(resolve => setTimeout(resolve, 30))
    for (let i = 0; i < 1000; i++) {
      await remote.host.pushTaskEvent({ taskId: 'task_1', seq: 2000 + i, at: Date.now(), payload: {
        type: 'agent', runId: 'run_1', event: { id: 'run_1', type: 'reasoning', text: 'thinking' },
      } })
    }
    assert.equal(remote.relay.stats().hostFrames, baseline)
    await remote.host.pushTaskEvent(otherTaskRunEvent(1001))
    await until(() => remote.relay.stats().hostFrames === baseline + 1, 'non-stream event remains eligible while offline')
    await remote.client.start()
    const reconnected = await until(() => remote.client.desktops().find(item => item.connected), 'reconnection')
    await remote.client.request(reconnected.id, 'tasks.list')
    await remote.host.pushTaskEvent(taskEvent(1002))
    await until(() => remote.batches.some(batch => batch.events.some(event => event.seq === 1002)), 'resumed stream')
  } finally { await remote.stop() }
})


test('background watch list keeps completion and approval notifications while suppressing text', async () => {
  const remote = await harness()
  await remote.host.start(); await remote.client.start()
  try {
    const pairing = await remote.host.beginPairing('Studio Mac')
    await remote.client.pair(pairing.qr)
    const desktop = await until(() => remote.client.desktops().find(item => item.connected), 'connection')
    await remote.client.watchTasks(desktop.id, [])
    await until(() => remote.commands.includes('task.watch'), 'background watch declaration')
    await remote.client.request(desktop.id, 'tasks.list')
    await remote.host.pushTaskEvent(taskEvent(1))
    for (let seq = 100; seq < 1100; seq++) await remote.host.pushTaskEvent({ taskId: 'task_1', seq, at: Date.now(), payload: {
      type: 'agent', runId: 'run_1', event: { id: 'run_1', type: 'reasoning', text: 'thinking' },
    } })
    await remote.host.pushTaskEvent({ taskId: 'task_1', seq: 2, at: Date.now(), payload: {
      type: 'agent', runId: 'run_1', event: { id: 'run_1', type: 'done' },
    } })
    await remote.host.pushTaskEvent({ taskId: 'task_1', seq: 3, at: Date.now(), payload: {
      type: 'remote', event: { kind: 'confirmation.request', id: 'approval_1', title: 'Confirm action' },
    } })
    await until(() => remote.batches.flatMap(batch => batch.events).some(event => event.type === 'approval.request'), 'approval notification')
    const events = remote.batches.flatMap(batch => batch.events)
    assert.ok(events.some(event => event.type === 'run.finished'))
    assert.ok(events.every(event => event.type !== 'turn.patch' && event.type !== 'invalidate'))
    assert.ok(!events.some(event => event.type === 'turn.delta'))
    assert.deepEqual(await remote.client.request(desktop.id, 'tasks.list'), [])
  } finally { await remote.stop() }
})

test('paired controller can open the assistant and read a native task with history',async()=>{
  const dir=await mkdtemp('/tmp/shun-mobile-')
  const previous=process.env.SHUN_HOME
  const profile=process.env.SHUN_USER_DATA
  process.env.SHUN_HOME=dir
  process.env.SHUN_USER_DATA=dir
  const {nativeClient}=await import('../../packages/desktop/native-client.mjs')
  const {mobileRequests}=await import('../../packages/desktop/mobile.mjs')
  const call=nativeClient()
  const request=mobileRequests(call)
  const remote=await harness(frame=>request(frame,'test'))
  try {
    await writeFile(join(dir,'state.json'),JSON.stringify({tasks:[{id:'phone-test',workspace:'',title:'Read history',createdAt:1,updatedAt:2,turns:[{id:'m',role:'user',content:'手机测试'}]}]}))
    await remote.host.start()
    await remote.client.start()
    const paired=await remote.client.pair((await remote.host.beginPairing('Desktop')).qr)
    await until(()=>remote.client.desktops().find(t=>t.connected),'connect')
    const read=(kind:string,payload={})=>remote.client.request(paired.id,kind,payload) as Promise<any>
    assert.equal((await read('tasks.list'))[0].id,'phone-test')
    assert.equal((await read('task.snapshot',{taskId:'phone-test'})).turns[0].content,'手机测试')
    const assistant=await read('assistant.open')
    assert.equal((await read('task.snapshot',{taskId:assistant.id})).title,'Shun')
    assert.deepEqual((await read('assistant.overview')).runs,[])
    assert.deepEqual((await read('models.list')).providers,[])
    await assert.rejects(read('service.stop'),/unavailable/)
  } finally {
    await remote.stop()
    await call('service.stop').catch(()=>{})
    if(previous===undefined)delete process.env.SHUN_HOME
    else process.env.SHUN_HOME=previous
    if(profile===undefined)delete process.env.SHUN_USER_DATA
    else process.env.SHUN_USER_DATA=profile
    await rm(dir,{recursive:true,force:true})
  }
})

test('paired phone receives a complete reply after importing a long conversation', async () => {
  const { mobileTimeline } = await import('../../packages/desktop/mobile.mjs')
  const profile = await mkdtemp(join(tmpdir(), 'shun-phone-history-'))
  const taskId = 'phone-history-test'
  const runId = 'remote-run'
  const base = 62055
  const rows = [
    { type: 'request', runId, messageId: 'pending', text: 'hi' },
    { type: 'agent', runId, event: { type: 'delta', text: '你好' } },
    { type: 'checkpoint' },
    { type: 'agent', runId, event: { type: 'done' } },
  ].map((payload, i) => ({ taskId, seq: i + 1, at: Date.now(), payload }))
  let sequence = 0
  const timeline = mobileTimeline(async (method: string, input: { after: number }) => {
    if (method === 'task.list') return [{ id: taskId, sequence }]
    if (method === 'task.events') return { sequence, events: rows.slice(input.after, sequence) }
    assert.equal(method, 'task.snapshot')
    return { task: { id: taskId, title: 'Chat', workspace: '' }, sequence,
      turns: sequence ? [{ id: runId, role: 'assistant', content: '你好', completedAt: Date.now() }] : [] }
  }, profile)
  const remote = await harness(frame => timeline.request(frame, 'test'))
  try {
    await mkdir(join(profile, 'task-events'))
    await writeFile(join(profile, 'task-events', taskId + '.jsonl'), JSON.stringify({ taskId, seq: base }) + '\n')
    const sync = await timeline.sync(remote.host)
    await remote.host.start()
    await remote.client.start()
    const paired = await remote.client.pair((await remote.host.beginPairing('Desktop')).qr)
    await until(() => remote.client.desktops().find(t => t.connected), 'connect')
    await remote.client.watchTasks(paired.id, [taskId])
    const snapshot = () => remote.client.request(paired.id, 'task.snapshot', { taskId }) as Promise<any>
    assert.equal((await snapshot()).latestSeq, base)
    sequence = 2
    await sync()
    sequence = 4
    await sync()
    await sync()
    const received = () => remote.batches.flatMap(batch => batch.events)
    await until(() => received().some(event => event.type === 'run.finished'), 'phone completion')
    assert.deepEqual(received().map(e => e.seq), rows.map(row => base + row.seq))
    assert.deepEqual(received().map(e => e.type), ['run.started', 'turn.delta', 'task.patch', 'run.finished'])
    const recovered = await snapshot()
    assert.equal(recovered.latestSeq, base + 4)
    assert.equal(recovered.status, 'completed')
    assert.equal(recovered.turns.at(-1).content, '你好')
    const replay = await timeline.request({ kind: 'task.events', payload: { taskId, afterSeq: base + 2 } }, 'test')
    assert.deepEqual(replay.events.map((e: {seq:number}) => e.seq), [base + 3, base + 4])
  } finally {
    await remote.stop()
    await rm(profile, { recursive: true, force: true })
  }
})
