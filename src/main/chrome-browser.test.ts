import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import { mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import WebSocket from 'ws'
import type { BrowserSession } from '../shared.ts'
import { browserNodeRef, browserUseUrl, BrowserFileInputError, fastRefusalSentence, BrowserControlBlockedError, BrowserControlGoneError, BrowserControlUnavailableError, BrowserFastUnsupportedError, BrowserDebuggerInterruptedError, BrowserTabHiddenError, CHROME_WEB_STORE_MESSAGE, chromeExtensionIdFromOrigin, chromeExtensionsPageUrl, ChromeBrowserService, formatChromeSnapshot, sameBrowserUrl, SHUN_CHROME_EXTENSION_ID, SHUN_CHROME_EXTENSION_ORIGINS, SHUN_CHROME_EXTENSION_STORE_LIVE, SHUN_CHROME_EXTENSION_STORE_URL, SHUN_CHROME_STORE_EXTENSION_ID , selectSnapshotNodes } from './chrome-browser.ts'

test('a missing session names direct recovery tools and their actual session argument', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-missing-browser-session-'))
  const service = new ChromeBrowserService(join(root, 'browser.json'), { ports: [0] })
  try {
    await assert.rejects(service.snapshot('task', 'missing'), /Call browser_tabs, then browser_claim.*returned session_id to browser_snapshot/)
    await assert.rejects(service.snapshot('task', 'missing'), /If those exact tools are absent.*exact name with plugin_tool_search/)
  } finally { await service.stop(); await rm(root, { recursive: true, force: true }) }
})

test('an occupied debugger produces native recovery guidance without retrying or detaching another owner', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-busy-browser-channel-'))
  const service = new ChromeBrowserService(join(root, 'browser.json'), { ports: [0] })
  let client: WebSocket | undefined
  const methods: string[] = []
  let refusal = 'Another debugger is already attached to the tab with id: 42.'
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(String(raw))
      if (!request.id) return
      methods.push(request.method)
      const tab = { id: 42, url: 'https://example.test/', title: 'Example', active: true, windowId: 7 }
      client!.send(JSON.stringify(request.method === 'tab.snapshot'
        ? { id: request.id, error: refusal }
        : { id: request.id, result: request.method === 'tabs.list' ? [tab] : tab }))
    })
    await once(client, 'open')
    const session = await service.claim('task', 'run', 42)
    await assert.rejects(service.snapshot('task', session.id), /owner has not been identified.*verify its outcome.*Repeating snapshots.*Use authorized Computer Use/)
    assert.equal(methods.filter(method => method === 'tab.snapshot').length, 1)
    await service.show('task', session.id)
    assert.equal(methods.filter(method => method === 'tab.activate').length, 1, 'authorized native recovery can still show the claimed tab')
    assert.equal(methods.filter(method => method === 'tab.attach').length, 1, 'the failed observation never reattaches')
    refusal = 'Frame with ID 0 is showing error page'
    await assert.rejects(service.snapshot('task', session.id), /own error document.*no current webpage controls.*Repeating snapshots.*authorized Computer Use.*Do not repeat a form submission/)
    assert.equal(methods.filter(method => method === 'tab.snapshot').length, 2, 'each explicit observation is sent once')
  } finally { client?.close(); await service.stop(); await rm(root, { recursive: true, force: true }) }
})

test('a compact reading keeps navigation and required fields ahead of offscreen feed controls', () => {
  const nodes = [
    ...Array.from({ length: 100 }, (_, order) => ({ role: 'button', order, offscreen: true })),
    { role: 'link', order: 100, offscreen: false },
    ...Array.from({ length: 100 }, (_, i) => ({ role: 'button', order: 101 + i, offscreen: false })),
    { role: 'textbox', order: 201, offscreen: true },
  ]
  const selected = selectSnapshotNodes(nodes, 12)
  assert.equal(selected.truncated, true)
  assert.equal(selected.nodes.length, 12)
  assert.ok(selected.nodes.includes(nodes[100]), 'visible navigation remains reachable')
  assert.ok(selected.nodes.includes(nodes.at(-1)!), 'a required field below the fold remains discoverable')
  assert.equal(selected.nodes.some(node => node.role === 'button' && node.offscreen), false)
})

test('Browser Use accepts bounded HTTP URLs and fresh observation refs', () => {
  assert.equal(browserUseUrl('https://example.com/path?q=1'), 'https://example.com/path?q=1')
  assert.equal(browserUseUrl('http://localhost:5174/'), 'http://localhost:5174/')
  assert.equal(sameBrowserUrl('https://example.com/path', 'https://example.com/path'), true)
  assert.equal(sameBrowserUrl('https://example.com/path', 'https://example.com/path#details'), false)
  for (const value of ['chrome://settings', 'file:///tmp/a', 'https://user:pass@example.com', 'relative']) assert.throws(() => browserUseUrl(value), /HTTP\(S\)/i)
  assert.equal(browserNodeRef('421'), '421')
  assert.equal(browserNodeRef('p:4'), 'p:4')
  assert.equal(browserNodeRef('[421]'), '421')
  assert.equal(browserNodeRef('[p:4]'), 'p:4')
  for (const value of ['', '0', '-1', 'r4', '1.5', 'p:0', 'p:-1', '[p:4', 'p:4]', '[[4]]', '[p:0]', '[4] button']) assert.throws(() => browserNodeRef(value), /fresh ref/i)
})

test('the Chrome Web Store is refused in Shun\'s words before any tab or session exists', () => {
  // Chrome answers chrome.debugger.attach with “The extensions gallery cannot be
  // scripted.”, which reads as a transient failure and invites a retry that can
  // never succeed. The boundary is stated where the URL is validated instead.
  for (const url of [
    'https://chromewebstore.google.com/detail/nlgfkakiggbllngkkfbjicnelmnnacbnb',
    'https://chrome.google.com/webstore/devconsole',
    'https://chrome.google.com/webstore',
  ]) assert.throws(() => browserUseUrl(url), new RegExp(CHROME_WEB_STORE_MESSAGE.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')))
  // A lookalike host, and the extension's own allowlisted origin, are untouched.
  assert.equal(browserUseUrl('https://chrome.google.com/webstore-friends'), 'https://chrome.google.com/webstore-friends')
  assert.equal(browserUseUrl('https://chromewebstore.google.com.cn/detail/x'), 'https://chromewebstore.google.com.cn/detail/x')
})

test('the bundled extension key has the allowlisted stable Chrome extension ID', async () => {
  const manifest = JSON.parse(await readFile(new URL('../../resources/browser-use-extension/manifest.json', import.meta.url), 'utf8'))
  const digest = createHash('sha256').update(Buffer.from(manifest.key, 'base64')).digest().subarray(0, 16)
  const extensionId = [...digest].map(value => String.fromCharCode(97 + (value >> 4), 97 + (value & 15))).join('')
  assert.equal(extensionId, SHUN_CHROME_EXTENSION_ID)
  assert.equal(SHUN_CHROME_EXTENSION_ORIGINS.has(`chrome-extension://${extensionId}`), true)
})

test('the store listing URL carries the allowlisted store extension ID', () => {
  assert.equal(SHUN_CHROME_EXTENSION_STORE_URL, `https://chromewebstore.google.com/detail/${SHUN_CHROME_STORE_EXTENSION_ID}`)
  assert.equal(SHUN_CHROME_EXTENSION_ORIGINS.has(`chrome-extension://${SHUN_CHROME_STORE_EXTENSION_ID}`), true)
  // Chrome extension IDs are exactly 32 characters from a to p. A placeholder
  // that is one character off would look fine here and silently reject the real
  // extension, so the shape itself is checked.
  assert.match(SHUN_CHROME_STORE_EXTENSION_ID, /^[a-p]{32}$/)
  assert.match(SHUN_CHROME_EXTENSION_ID, /^[a-p]{32}$/)
  assert.equal(SHUN_CHROME_EXTENSION_STORE_LIVE, true)
})

test('the bridge accepts the store build and the unpacked copy, and nothing else', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-origins-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  const connect = async (origin: string) => {
    const port = await service.start()
    // Plain listeners, not once(): a rejected handshake must not leave an
    // unhandled rejection behind while the racing promise settles.
    return await new Promise<'open' | 'rejected'>(resolve => {
      const socket = new WebSocket(`ws://127.0.0.1:${port}`, { origin })
      socket.on('open', () => { socket.close(); resolve('open') })
      socket.on('error', () => resolve('rejected'))
    })
  }
  try {
    assert.equal(await connect(`chrome-extension://${SHUN_CHROME_EXTENSION_ID}`), 'open')
    assert.equal(await connect(`chrome-extension://${SHUN_CHROME_STORE_EXTENSION_ID}`), 'open')
    // Any other extension, and any page origin, stays out.
    assert.equal(await connect('chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'), 'rejected')
    assert.equal(await connect('https://shunagent.com'), 'rejected')
  } finally {
    await rm(root, { recursive: true, force: true })
    await service.stop()
  }
})

test('an update targets the extension copy that actually holds the bridge', async () => {
  assert.equal(chromeExtensionIdFromOrigin(`chrome-extension://${SHUN_CHROME_EXTENSION_ID}`), SHUN_CHROME_EXTENSION_ID)
  assert.equal(chromeExtensionIdFromOrigin(`chrome-extension://${SHUN_CHROME_STORE_EXTENSION_ID}`), SHUN_CHROME_STORE_EXTENSION_ID)
  assert.equal(chromeExtensionIdFromOrigin('https://shunagent.com'), '')
  assert.equal(chromeExtensionIdFromOrigin(undefined), '')
  // Chrome's own page is the one that reloads a folder-loaded copy; the store
  // listing is a different extension to Chrome and cannot update this one.
  assert.equal(chromeExtensionsPageUrl(SHUN_CHROME_EXTENSION_ID), `chrome://extensions/?id=${SHUN_CHROME_EXTENSION_ID}`)
  assert.throws(() => chromeExtensionsPageUrl('not-an-extension'), /Chrome extension ID/)

  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-update-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  try {
    const port = await service.start()
    assert.equal(service.connectedExtensionId(), '')
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_STORE_EXTENSION_ID}` })
    await once(client, 'open')
    await new Promise(resolve => setTimeout(resolve, 10))
    assert.equal(service.connectedExtensionId(), SHUN_CHROME_STORE_EXTENSION_ID)
    client.close()
    await once(client, 'close')
    await new Promise(resolve => setTimeout(resolve, 10))
    assert.equal(service.connectedExtensionId(), '')
  } finally {
    await rm(root, { recursive: true, force: true })
    await service.stop()
  }
})

test('a popup permission probe does not replace the active extension connection', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-probe-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  let probe: WebSocket | undefined
  try {
    const port = await service.start()
    const options = { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` }
    client = new WebSocket(`ws://127.0.0.1:${port}`, options)
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.2' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    assert.equal(service.state().connected, true)

    probe = new WebSocket(`ws://127.0.0.1:${port}/permission-probe`, options)
    const closed = once(probe, 'close')
    await once(probe, 'open')
    await closed
    assert.equal(service.state().connected, true)
    assert.match(service.state().account || '', /1\.0\.2/)
  } finally {
    probe?.close()
    client?.close()
    await service.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('the bridge exposes a wake address for a suspended extension worker', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-wake-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  try {
    assert.equal(service.wakeUrl(), undefined, 'no bridge, no wake address')
    const port = await service.start()
    assert.equal(service.wakeUrl(), `http://127.0.0.1:${port}/shun-wake`)
  } finally {
    await service.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('every heartbeat is answered on the socket it arrived on', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-heartbeat-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    await once(client, 'open')
    // The handshake tells the extension that this Shun answers heartbeats at all.
    const handshake = once(client, 'message')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.3' }))
    const hello = JSON.parse((await handshake)[0].toString())
    assert.equal(hello.type, 'hello.ack')
    assert.equal(hello.heartbeat, true)
    // A bridge that quits can leave Chrome reporting the closed socket as open,
    // so the extension only trusts a link Shun has answered recently. Every
    // heartbeat is answered on the socket it arrived on, and the answer carries
    // no id so it can never be mistaken for a call result.
    const ack = once(client, 'message')
    client.send(JSON.stringify({ type: 'heartbeat', at: Date.now() }))
    const parsed = JSON.parse((await ack)[0].toString())
    assert.equal(parsed.type, 'heartbeat.ack')
    assert.equal(typeof parsed.at, 'number')
    assert.equal('id' in parsed, false)
  } finally {
    client?.close()
    await service.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('Chrome snapshots are bounded, semantic, and never embed screenshot bytes in text', () => {
  const session: BrowserSession = {
    id: 'browser-1', taskId: 'task-a', createdByRunId: 'run-a', tabId: 42, owned: false, state: 'attached',
    url: 'https://example.com', title: 'Example', createdAt: 1, updatedAt: 1, consoleEntries: 0, pageErrors: 0,
  }
  const text = formatChromeSnapshot({
    tab: { id: 42, title: 'Example', url: 'https://example.com' }, readyState: 'complete', text: 'Visible page text', screenshot: 'very-secret-base64',
    nodes: [{ ref: '99', role: 'button', name: 'Continue', focused: true }], console: [{ level: 'warn', message: 'notice' }], pageErrors: [],
  }, session)
  assert.match(JSON.parse(text).accessibility, /\[99\] button "Continue" focused/)
  assert.match(text, /Visible page text/)
  assert.match(text, /"screenshot_included": true/)
  assert.doesNotMatch(text, /very-secret-base64/)
})

test('persisted Browser Use sessions resume without a failed first call after an app restart', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-restart-'))
  const storage = join(root, 'sessions.json')
  let service: ChromeBrowserService | undefined
  let client: WebSocket | undefined
  try {
    await writeFile(storage, JSON.stringify([{
      id: 'stale', taskId: 'task-a', createdByRunId: 'run-a', tabId: 42, owned: false, state: 'attached',
      url: 'https://example.com/', title: 'Example', createdAt: 1, updatedAt: 1, consoleEntries: 0, pageErrors: 0,
    }]))
    service = new ChromeBrowserService(storage, { ports: [0] })
    assert.equal((await service.listAll())[0].state, 'suspended')
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      const tab = { id: 42, title: 'Example', url: 'https://example.com/' }
      const result = request.method === 'tab.snapshot'
        ? { tab, readyState: 'complete', text: 'Recovered page', nodes: [], console: [], pageErrors: [] }
        : true
      client!.send(JSON.stringify({ id: request.id, result }))
    })
    await once(client!, 'open')
    client!.send(JSON.stringify({ type: 'hello', version: '1.0.0' }))
    assert.match((await service.snapshot('task-a', 'stale')).text, /Recovered page/)
    assert.equal(await service.releaseTask('task-a'), 1, 'a restarted task can hand its quiet tab back')
    const nextOwner = await service.claim('task-b', 'run-b', 42)
    assert.equal(nextOwner.taskId, 'task-b', 'an inactive pre-restart run cannot hold the tab indefinitely')
  } finally {
    client?.close()
    await service?.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('a click that would not reach its control is refused in Shun’s own words', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-blocked-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      if (request.method === 'tab.act') {
        const covered = request.params?.ref === '91'
        client!.send(JSON.stringify(covered
          ? { id: request.id, error: 'The control is behind div "Save changes".', code: 'control_not_reachable', detail: { covering: 'div "Save changes"' } }
          : { id: request.id, error: 'The control is not where its position on the page says it is.', code: 'control_not_found' }))
        return
      }
      const tab = { id: 42, title: 'Example', url: 'https://example.com/', active: true, windowId: 7 }
      const result = request.method === 'tabs.list' ? [tab]
        : request.method === 'tab.snapshot' ? { tab, readyState: 'complete', text: 'Current page', nodes: [{ ref: '91', role: 'button', name: 'Save' }], console: [], pageErrors: [] }
        : true
      client!.send(JSON.stringify({ id: request.id, result }))
    })
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.0' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    const session = await service.claim('task-a', 'run-a', 42)

    // A control behind something is named, and the refusal says what it did not do.
    await assert.rejects(() => service.act('task-a', session.id, { action: 'click', ref: '91' }), (error: Error) => {
      assert.ok(error instanceof BrowserControlBlockedError)
      assert.match(error.message, /behind div "Save changes"/)
      assert.match(error.message, /did not click it/)
      assert.match(error.message, /fresh snapshot/)
      assert.doesNotMatch(error.message, /chrome|debugger|cdp|protocol/i)
      return true
    })

    // A control that is no longer where the snapshot said it was is a different,
    // equally decidable answer, and it never invents a culprit.
    await assert.rejects(() => service.act('task-a', session.id, { action: 'click', ref: '92' }), (error: Error) => {
      assert.ok(error instanceof BrowserControlGoneError)
      assert.ok(error instanceof BrowserControlUnavailableError)
      assert.match(error.message, /no longer where its position/)
      return true
    })
  } finally {
    client?.close()
    await service.stop().catch(() => {})
    await rm(root, { recursive: true, force: true })
  }
})

test('Chrome bridge owns claimed tabs per task, persists latest evidence, and releases without closing by default', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-browser-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  const methods: string[] = []
  const closedTabs: number[] = []
  let discarded = false
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      methods.push(request.method)
      if (request.method === 'tab.release' && request.params.closeTab) closedTabs.push(request.params.tabId)
      const tab = { id: Number(request.params?.tabId || 42), title: 'Example', url: request.params?.url || 'https://example.com/', active: true, windowId: 7, discarded, status: discarded ? 'unloaded' : 'complete' }
      const result = request.method === 'tabs.list' ? [tab]
        : request.method === 'tab.snapshot' ? { tab, readyState: 'complete', text: 'Current page', nodes: [{ ref: '91', role: 'link', name: 'Docs' }], console: [], pageErrors: [], ...(request.params.screenshot ? { screenshot: Buffer.from('png').toString('base64') } : {}) }
        : request.method === 'tab.release' || request.method === 'tab.act' ? true
        : tab
      client!.send(JSON.stringify({ id: request.id, result }))
    })
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.0' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    assert.equal(service.state().connected, true)
    assert.equal((await service.tabs())[0].id, 42)

    const session = await service.claim('task-a', 'run-a', 42)
    assert.equal(session.owned, false)
    assert.equal(session.state, 'suspended')
    assert.deepEqual(methods.slice(-2), ['tab.attach', 'tab.release'])
    await assert.rejects(() => service.claim('task-b', 'run-b', 42), /another Shun task/)
    const beforeSnapshot = methods.length
    const snapshot = await service.snapshot('task-a', session.id, true)
    assert.match(snapshot.text, /Current page/)
    assert.equal(snapshot.session.state, 'suspended')
    assert.deepEqual(methods.slice(beforeSnapshot), ['tab.snapshot', 'tab.release'])
    const beforeNamedAction = methods.filter(method => method === 'tab.act').length
    await assert.rejects(service.act('task-a', session.id, { action: 'click', ref: '91', name: 'Delete' }), /does not match.*No input was sent/)
    assert.equal(methods.filter(method => method === 'tab.act').length, beforeNamedAction)
    await service.act('task-a', session.id, { action: 'click', ref: '91', name: 'Docs' })
    assert.equal(methods.filter(method => method === 'tab.act').length, beforeNamedAction + 1)
    assert.equal((await service.list('task-a')).length, 1)
    await stat(join(root, 'browser-snapshots', `${session.id}.json`))
    await stat(join(root, 'browser-snapshots', `${session.id}.png`))
    assert.doesNotMatch(await readFile(join(root, 'browser-snapshots', `${session.id}.json`), 'utf8'), /cG5n/)

    const released = await service.release('task-a', session.id)
    assert.equal(released.state, 'released')
    assert.equal((await service.list('task-a')).length, 0)
    await assert.rejects(service.act('task-a', session.id, { action: 'click', ref: '4' }), /Released Browser Use session:.*Call browser_snapshot.*same browser_session_id/)
    const activations = methods.filter(method => method === 'tab.activate').length
    await assert.rejects(service.show('task-a', session.id, async () => { throw Error('Foreground work is active') }), /Foreground work is active/)
    assert.equal(methods.filter(method => method === 'tab.activate').length, activations, 'a refused native preparation must not select a Chrome tab')
    let prepared = false
    const shown = await service.show('task-a', session.id, async () => {
      assert.equal(methods.filter(method => method === 'tab.activate').length, activations)
      prepared = true
    })
    assert.equal(prepared, true)
    assert.equal(shown.previous_tab_id, 42)
    assert.equal(shown.previous_window_id, 7)
    await service.release('task-a', session.id)
    const beforeResume = methods.length
    assert.match((await service.snapshot('task-a', session.id)).text, /Current page/)
    assert.deepEqual(methods.slice(beforeResume), ['tab.attach', 'tab.snapshot', 'tab.release'])
    await service.release('task-a', session.id)
    const otherOwner = await service.claim('task-b', 'run-b', 42)
    await assert.rejects(service.snapshot('task-a', session.id), /another Shun task/)
    let otherTaskPrepared = false
    await assert.rejects(service.show('task-a', session.id, async () => { otherTaskPrepared = true }), /another Shun task/)
    assert.equal(otherTaskPrepared, false, 'ownership must be checked before any native focus')
    await service.release('task-b', otherOwner.id)
    const opened = await service.open('task-a', 'run-open', 'https://example.com/path', false)
    const beforeSameNavigation = methods.length
    await service.navigate('task-a', opened.id, 'https://example.com/path')
    assert.deepEqual(methods.slice(beforeSameNavigation), ['tabs.list', 'tab.snapshot', 'tab.release'])
    discarded = true
    const beforeDiscardedNavigation = methods.length
    await service.navigate('task-a', opened.id, 'https://example.com/')
    assert.deepEqual(methods.slice(beforeDiscardedNavigation), ['tabs.list', 'tab.navigate', 'tab.snapshot', 'tab.release'])
    discarded = false
    await service.release('task-a', opened.id)
    const runSession = await service.claim('task-a', 'run-b', 43)
    await service.releaseRun('task-a', 'run-b')
    assert.equal((await service.list('task-a')).find(item => item.id === runSession.id)?.state, 'suspended')
    const resumed = await service.snapshot('task-a', runSession.id)
    assert.equal(resumed.session.state, 'suspended')
    assert.match(resumed.text, /Current page/)
    await service.releaseRun('task-a', 'run-c')
    assert.equal((await service.list('task-a')).find(item => item.id === runSession.id)?.state, 'suspended')
    // A suspended session is between steps: it is released for real when the task
    // is over, which is what takes Chrome's debugging bar off the tab.
    const detached = methods.length
    assert.equal(await service.releaseTask('task-a'), 1)
    // A released session is no longer an active tab of the task, which is what the
    // person sees: no debugging bar, and the tab is theirs again.
    assert.equal((await service.list('task-a')).length, 0)
    assert.deepEqual(methods.slice(detached), ['tab.release'])
    assert.equal(await service.releaseTask('task-a'), 0, 'a released task has nothing left to release')
    assert.deepEqual(closedTabs, [], 'user tabs remain open')
    await service.open('grouped', 'run', 'https://example.com/')
    await service.releaseRun('grouped', 'run')
    assert.deepEqual(closedTabs, [], 'between-step release keeps task tabs available')
    await service.releaseTask('grouped')
    assert.deepEqual(closedTabs, [42], 'completion closes the created tab')
    const popup = await service.claim('popup-owner', 'popup-run', 45)
    client.send(JSON.stringify({ type: 'event', event: 'tab.closed', params: { tabId: 45 } }))
    const closeDeadline = Date.now() + 1_000
    while ((await service.list('popup-owner')).length && Date.now() < closeDeadline) await new Promise(resolve => setTimeout(resolve, 5))
    const beforeClosedRead = methods.length
    const closed = await service.snapshot('popup-owner', popup.id)
    const closedReading = JSON.parse(closed.text)
    assert.equal(closedReading.observation_status, 'closed')
    assert.equal(closedReading.accessibility_nodes, 0)
    assert.match(closed.text, /closure does not prove login succeeded/)
    assert.equal(methods.length, beforeClosedRead, 'a closed popup is not reattached or reopened')
    await assert.rejects(service.snapshot('another-task', popup.id), /Unknown or released/)
    await assert.rejects(service.act('popup-owner', popup.id, { action: 'click', ref: '91' }), /Unknown or released/)
    assert.equal(methods.length, beforeClosedRead, 'closed observations grant no input authority')
    const offline = await service.claim('task-a', 'run-c', 44)
    client.close()
    await once(client, 'close')
    await new Promise(resolve => setTimeout(resolve, 10))
    assert.equal(service.state().connected, false)
    assert.equal((await service.release('task-a', offline.id)).state, 'released')
  } finally {
    client?.close()
    await service.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('a snapshot keeps controls a task can act on instead of truncating by document order', () => {
  const furniture = Array.from({ length: 320 }, (_, index) => ({ ref: String(index + 1), role: 'StaticText', name: `label ${index}` }))
  const control = { ref: '900', role: 'button', name: 'Choose File' }
  const selected = selectSnapshotNodes([...furniture, control], 300)
  assert.equal(selected.truncated, true)
  assert.equal(selected.nodes.length, 300)
  assert.ok(selected.nodes.includes(control), 'a control after the cut is still in the reading')
  assert.deepEqual(selected.nodes.slice(-1), [control], 'the result stays in document order')

  const small = selectSnapshotNodes([control], 300)
  assert.equal(small.truncated, false)
  assert.deepEqual(small.nodes, [control])
})

test('a click on a control that uploads is refused and names the action that uploads', async () => {
  // The page cannot open a file picker, so the click would report success and change nothing;
  // the refusal is what keeps a run from spending an hour clicking a control that cannot work.
  assert.match(fastRefusalSentence('file-input'), /a page cannot open a file picker by itself/i)
  assert.match(fastRefusalSentence('file-input'), /action=upload/)
  const error = new BrowserFileInputError()
  assert.equal(error.code, 'file_input')
  assert.match(error.message, /action=upload/)
})

test('a transient extension handoff is recovered inside the browser call', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-reconnect-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  let replacement: WebSocket | undefined
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    await once(client, 'open')
    client.close()
    await once(client, 'close')

    const tabs = service.tabs()
    await new Promise(resolve => setTimeout(resolve, 150))
    replacement = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    replacement.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (request.method === 'tabs.list') replacement!.send(JSON.stringify({
        id: request.id,
        result: [{ id: 42, title: 'Recovered', url: 'https://example.com/' }],
      }))
    })
    await once(replacement, 'open')
    assert.equal((await tabs)[0].title, 'Recovered')
  } finally {
    client?.close()
    replacement?.close()
    await service.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('a lost click acknowledgement is not replayed onto a replacement connection', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-once-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined, replacement: WebSocket | undefined
  const actions: string[] = []
  try {
    const port = await service.start()
    assert.ok(port && port > 0)
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      if (request.method === 'tab.act') {
        actions.push('original')
        replacement = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
        replacement.on('message', value => {
          const next = JSON.parse(value.toString())
          if (next.method === 'tab.act') actions.push('replacement')
          if (next.id) replacement!.send(JSON.stringify({ id: next.id, result: {} }))
        })
        return
      }
      client!.send(JSON.stringify({ id: request.id, result: { id: 42, url: 'https://example.test/', title: 'Form' } }))
    })
    await once(client, 'open')
    const session = await service.claim('task', 'run', 42)
    await assert.rejects(service.act('task', session.id, { action: 'click', ref: '4' }), BrowserDebuggerInterruptedError)
    assert.deepEqual(actions, ['original'])
  } finally {
    client?.close()
    replacement?.close()
    await service.stop()
    await rm(root, { recursive: true, force: true })
  }
})

test('the fast path observes in one call, acts on a verified control, and refuses a stale one', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-fast-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  const methods: string[] = []
  const fast = {
    url: 'https://example.com/settings', title: 'Settings', readyState: 'complete',
    viewport: { width: 1_200, height: 800 }, scroll: { x: 0, y: 0, max: 300 }, text: 'Settings page',
    marker: '1700000000000', fingerprint: 'page-1', frames: { total: 0, crossOrigin: 0 },
    elements: [{ id: 4, role: 'button', name: 'Continue', value: '', tag: 'button', rect: { x: 10, y: 20, width: 100, height: 30 }, fingerprint: 'control-1' }],
  }
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      methods.push(request.method)
      const tab = { id: Number(request.params?.tabId || 42), title: 'Settings', url: 'https://example.com/settings', active: true, windowId: 7 }
      if (request.method === 'tab.fastSnapshot') {
        client!.send(JSON.stringify({ id: request.id, result: { ...fast, tab } }))
        return
      }
      if (request.method === 'tab.fastAct') {
        // The page refuses a control whose identity it no longer has, and reports what is in
        // the way of the one it does have.
        const stale = request.params.expected?.id === 4
        client!.send(JSON.stringify({
          id: request.id,
          result: stale
            ? { acted: false, stale: true, reason: 'covered', covering: 'div Cookie banner' }
            : { acted: true, ...fast, tab },
        }))
        return
      }
      client!.send(JSON.stringify({ id: request.id, result: request.method === 'tab.release' ? true : tab }))
    })
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.7' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    const session = await service.claim('task-a', 'run-a', 42)

    const before = methods.length
    const observed = await service.fastSnapshot('task-a', session.id)
    assert.deepEqual(methods.slice(before), ['tab.fastSnapshot', 'tab.release'], 'the whole observation is one call')
    assert.equal(observed.fast.fingerprint, 'page-1')
    assert.equal(observed.snapshot.nodes?.[0].ref, '4', 'a page identity becomes the ref an action names')
    assert.equal(observed.snapshot.nodes?.[0].fingerprint, 'control-1')
    assert.match(observed.text, /"observation": "dom"/)
    assert.equal(JSON.parse(observed.text).accessibility, '[f:4] button "Continue"')
    assert.match(JSON.parse(observed.text).ref_note, /not browser_act targets/)
    assert.throws(() => browserNodeRef('f:4'), /fresh ref/i)
    // One observation per step means no file per step: the fast path writes no snapshot.
    await assert.rejects(() => stat(join(root, 'browser-snapshots', `${session.id}.json`)))

    const stale = await service.fastAct('task-a', session.id, { action: 'click', target: { id: 4, role: 'button', name: 'Continue', fingerprint: 'control-1' } })
    assert.equal(stale.status, 'stale')
    assert.equal(stale.status === 'stale' && stale.code, 'covered')
    assert.equal(stale.status === 'stale' && stale.covering, 'div Cookie banner')
    // The page answers in one word; a person and the main model read a sentence.
    assert.match(stale.status === 'stale' ? stale.reason : '', /behind div Cookie banner/)
    assert.match(stale.status === 'stale' ? stale.reason : '', /did not click it/)
    assert.doesNotMatch(stale.status === 'stale' ? stale.reason : '', /covered|stale|cdp|debugger/i)

    const acted = await service.fastAct('task-a', session.id, { action: 'click', target: { id: 9, role: 'link', name: 'Docs' } })
    assert.equal(acted.status, 'acted')
    assert.equal(acted.status === 'acted' && acted.fast?.fingerprint, 'page-1')

    // An extension build that predates the fast path answers with an unknown method, which is
    // a capability boundary: Browser Use is untouched and the fast path simply is not offered.
    client.send(JSON.stringify({ id: 'unsupported-1', method: 'tab.fastSnapshot' }))
    await service.stop()
  } finally {
    client?.close()
    await service.stop().catch(() => {})
    await rm(root, { recursive: true, force: true })
  }
})

test('an extension build without the fast path is reported as a capability, not a failure', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-fast-old-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      const tab = { id: Number(request.params?.tabId || 42), title: 'Old', url: 'https://example.com/', active: true, windowId: 7 }
      if (request.method === 'tab.fastSnapshot' || request.method === 'tab.fastAct') {
        client!.send(JSON.stringify({ id: request.id, error: `Unknown Shun Browser Use method: ${request.method}` }))
        return
      }
      client!.send(JSON.stringify({ id: request.id, result: request.method === 'tab.snapshot' ? { tab, readyState: 'complete', text: 'Old build page', nodes: [], console: [], pageErrors: [] } : tab }))
    })
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.0' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    const session = await service.claim('task-a', 'run-a', 42)

    await assert.rejects(() => service.fastSnapshot('task-a', session.id), (error: Error) => {
      assert.ok(error instanceof BrowserFastUnsupportedError)
      assert.match(error.message, /Chrome Browser Use works as before/)
      assert.doesNotMatch(error.message, /chrome\.debugger|cdp|protocol/i)
      return true
    })
    // The general path is exactly what it was.
    assert.match((await service.snapshot('task-a', session.id)).text, /Old build page/)
  } finally {
    client?.close()
    await service.stop().catch(() => {})
    await rm(root, { recursive: true, force: true })
  }
})

test('a tab Chrome is not rendering is refused as a fact about the tab, not as a failed click', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-hidden-tab-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      const tab = { id: Number(request.params?.tabId || 42), title: 'Hidden', url: 'https://example.com/', active: true, windowId: 7 }
      if (request.method === 'tab.act') {
        client!.send(JSON.stringify({ id: request.id, error: 'Chrome is not showing that tab, so it does not deliver clicks or keys to it.', code: 'tab_not_visible' }))
        return
      }
      client!.send(JSON.stringify({ id: request.id, result: request.method === 'tab.snapshot' ? { tab, readyState: 'complete', text: 'Hidden tab page', nodes: [], console: [], pageErrors: [] } : tab }))
    })
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.8' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    const session = await service.claim('task-a', 'run-a', 42)

    await assert.rejects(() => service.act('task-a', session.id, { action: 'click', ref: '91' }), (error: Error) => {
      assert.ok(error instanceof BrowserTabHiddenError)
      assert.ok(error instanceof BrowserControlUnavailableError)
      assert.match(error.message, /not showing that tab/)
      assert.match(error.message, /Shun did not act/)
      assert.doesNotMatch(error.message, /chrome\.debugger|cdp|protocol|tabs\.update/i)
      return true
    })
  } finally {
    client?.close()
    await service.stop().catch(() => {})
    await rm(root, { recursive: true, force: true })
  }
})

test('a debugger Chrome took away is named in Shun words and does not park the session', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-lost-debugger-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  try {
    const port = await service.start()
    client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
    let actFails = true
    client.on('message', raw => {
      const request = JSON.parse(raw.toString())
      if (!request.id) return
      const tab = { id: Number(request.params?.tabId || 42), title: 'Lost debugger', url: 'https://example.com/', active: true, windowId: 7 }
      if (request.method === 'tab.act' && actFails) {
        actFails = false
        client!.send(JSON.stringify({ id: request.id, error: 'Detached while handling command.', code: 'debugger_lost' }))
        return
      }
      client!.send(JSON.stringify({ id: request.id, result: request.method === 'tab.snapshot' ? { tab, readyState: 'complete', text: 'Still here', nodes: [], console: [], pageErrors: [] } : tab }))
    })
    await once(client, 'open')
    client.send(JSON.stringify({ type: 'hello', version: '1.0.8' }))
    await new Promise(resolve => setTimeout(resolve, 10))
    const session = await service.claim('task-a', 'run-a', 42)

    await assert.rejects(() => service.act('task-a', session.id, { action: 'click', ref: '91' }), (error: Error) => {
      assert.ok(error instanceof BrowserDebuggerInterruptedError)
      assert.match(error.message, /lost access/)
      assert.match(error.message, /outcome is uncertain/)
      assert.doesNotMatch(error.message, /Detached while handling command|chrome\.debugger|cdp|protocol/i)
      return true
    })
    // The page was never the problem, so the session is not left recorded as a broken one: the
    // very next call drives the same tab again.
    const stored = JSON.parse(await readFile(join(root, 'sessions.json'), 'utf8')) as BrowserSession[]
    assert.equal(stored.find(item => item.id === session.id)?.state, 'suspended')
    assert.equal(stored.find(item => item.id === session.id)?.error, undefined)
    assert.match((await service.snapshot('task-a', session.id)).text, /Still here/)
  } finally {
    client?.close()
    await service.stop().catch(() => {})
    await rm(root, { recursive: true, force: true })
  }
})

test('a call that finds nobody connected pokes Chrome once and waits for it', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-chrome-wake-'))
  const service = new ChromeBrowserService(join(root, 'sessions.json'), { ports: [0] })
  let client: WebSocket | undefined
  let wakes = 0
  let port: number | undefined
  try {
    port = await service.start()
    // The bridge holds a socket nobody is on: exactly the state after Shun restarts and the
    // extension's worker has gone to sleep.
    service.onDisconnected(() => {
      wakes += 1
      // The poke is what makes Chrome wake the worker, which then reconnects.
      setTimeout(() => {
        client = new WebSocket(`ws://127.0.0.1:${port}`, { origin: `chrome-extension://${SHUN_CHROME_EXTENSION_ID}` })
        client.on('message', raw => {
          const request = JSON.parse(raw.toString())
          if (!request.id) return
          const tab = { id: 42, title: 'Woken', url: 'https://example.com/', active: true, windowId: 7 }
          client!.send(JSON.stringify({ id: request.id, result: request.method === 'tabs.list' ? [tab] : tab }))
        })
      }, 150)
    })

    const tabs = await service.tabs()
    assert.equal(wakes, 1, 'Chrome is poked exactly once per call')
    assert.equal(tabs[0].title, 'Woken', 'and the call proceeds on the connection that comes back')
  } finally {
    client?.close()
    await service.stop().catch(() => {})
    await rm(root, { recursive: true, force: true })
  }
})


test('a page reading exposes blocking context before the model attempts a covered control', () => {
  const text = formatChromeSnapshot({ tab: { id: 1 }, nodes: [{ ref: 'p:9', role: 'button', name: 'Account', region: 'header', coveredAtCenter: 'div Notification preferences' }], frames: { total: 1, crossOrigin: 1, visible: [{ title: 'Verification challenge' }] } }, { id: 'session', tabId: 1 } as BrowserSession)
  const reading = JSON.parse(text)
  assert.match(reading.accessibility, /covered_at_center="div Notification preferences"/)
  assert.match(reading.accessibility, /region="header"/)
  assert.equal(reading.frames.visible[0].title, 'Verification challenge')
})


test('page observations disclose unsupported native actions before a model attempts them', () => {
  const session = { id: 'session', tabId: 1 } as BrowserSession
  const page = JSON.parse(formatChromeSnapshot({ tab: { id: 1 }, transport: 'page', nodes: [] }, session))
  assert.deepEqual(page.input_capabilities.unsupported_actions, ['keypress', 'scroll', 'upload'])
  assert.ok(page.input_capabilities.supported_actions.includes('fill'))
  assert.equal(page.input_capabilities.delivery, 'synthetic')
  assert.equal(page.ref_format, 'p:<integer>')
  assert.match(page.input_capabilities.note, /Do not try Enter.*resubmit after a site verification failure/)
  const ordinary = JSON.parse(formatChromeSnapshot({ tab: { id: 1 }, nodes: [] }, session))
  assert.equal(ordinary.input_capabilities, undefined, 'page-only restrictions must not leak into another observation channel')
  assert.equal(ordinary.ref_format, '<integer>')
  assert.match(ordinary.ref_note, /Do not add, remove, or invent a prefix/)
})


test('an unloaded document is distinguished from an ordinary page transition', () => {
  const session = { id: 'session', tabId: 1 } as BrowserSession
  const reading = JSON.parse(formatChromeSnapshot({ tab: { id: 1, discarded: true, status: 'unloaded' }, loading: true, nodes: [] }, session))
  assert.equal(reading.observation_status, 'unloaded')
  assert.equal(reading.accessibility_nodes, 0)
})

test('compact observations retain late form controls and disclose how to expand', () => {
  const session = { id: 'owned-session', tabId: 42, url: 'https://example.com/form' } as BrowserSession
  const nodes = [
    ...Array.from({ length: 250 }, (_, i) => ({ ref: String(i + 1), role: 'link', name: `Navigation ${i}`, order: i })),
    { ref: '901', role: 'textbox', name: 'Location', order: 250 },
    { ref: '902', role: 'combobox', name: 'Language', order: 251 },
    { ref: '903', role: 'alert', name: 'Choose a language', order: 252 },
    { ref: '904', role: 'button', name: 'Close dialog', coveredAtCenter: '', order: 253 },
  ]
  const source = { tab: { id: 42 }, text: 'Readable page content. '.repeat(400), nodes }
  const before = structuredClone(source)
  const compact = JSON.parse(formatChromeSnapshot(source, session))
  assert.equal(compact.snapshot_detail, 'compact')
  assert.equal(compact.accessibility_nodes, 120)
  assert.equal(compact.accessibility_nodes_total, 254)
  for (const ref of ['901', '902', '903', '904']) assert.ok(compact.accessibility.includes(`[${ref}]`))
  assert.equal(compact.visible_text.length, 2_000)
  assert.equal(compact.visible_text_truncated, true)
  assert.match(compact.accessibility_note, /detail="full"/)
  const full = JSON.parse(formatChromeSnapshot(source, session, 'full'))
  assert.equal(full.snapshot_detail, 'full')
  assert.equal(full.accessibility_nodes, 254)
  assert.equal(full.visible_text.length, 8_000)
  assert.match(full.accessibility, /\[250\] link "Navigation 249"/)
  assert.deepEqual(source, before, 'wire formatting must not prune the actual page or rewrite observed refs')
  assert.ok(JSON.stringify(compact).length < JSON.stringify(full).length / 2)
})
