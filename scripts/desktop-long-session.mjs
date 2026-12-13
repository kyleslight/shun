// Run with node --experimental-strip-types after building the native macOS app.
import { execFileSync, spawn } from 'node:child_process'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { setTimeout as delay } from 'node:timers/promises'
import { HOST_PROTOCOL } from '../src/host/protocol.ts'
import { startHostServer } from '../src/host/transport.ts'

const home = await mkdtemp(join(tmpdir(), 'shun-desktop-bench-'))
const task = { id: 'long', title: 'Long conversation', model: 'fixture', sequence: 1 }
const turns = Array.from({ length: 10000 }, (_, i) => ({
  id: String(i), role: i % 2 ? 'assistant' : 'user', content: i + ' ' + '测试长会话。Long conversation. '.repeat(10),
}))
const server = await startHostServer(home, {
  async initialize() {}, async close() {},
  async call(method) {
    if (method === 'hello') return { protocol: HOST_PROTOCOL }
    if (method === 'configuration') return { model: task.model, providers: [], providerId: '' }
    if (method === 'task.list') return [task]
    if (method === 'task.snapshot') return { task, sequence: 1, turns }
    throw Error('Unexpected method ' + method)
  },
})
const start = performance.now()
const child = spawn(process.argv[2] || 'packages/desktop/target/Shun Native.app/Contents/MacOS/shun-desktop',
  ['--probe', '--open=long'], { env: { ...process.env, SHUN_TEST_TRANSPORT:'1',SHUN_HOME: home }, stdio: ['ignore', 'pipe', 'inherit'] })
const timeout = setTimeout(() => child.kill(), 30000)
try {
  let loaded = false
  for await (const line of createInterface({ input: child.stdout })) {
    console.log(Math.round(performance.now() - start), line)
    if (line === 'turns-ready ' + turns.length) { loaded = true; break }
  }
  if (!loaded) throw Error('Long session did not open')
  await delay(3000)
  console.log(execFileSync('python3', ['scripts/desktop-memory-macos.py', String(child.pid)], { encoding: 'utf8' }))
} finally {
  clearTimeout(timeout)
  child.kill()
  await server.close()
  await rm(home, { recursive: true, force: true })
}
