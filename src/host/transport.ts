import { createServer } from 'node:http'
import { createConnection } from 'node:net'
import { randomBytes, timingSafeEqual } from 'node:crypto'
import { chmod, mkdir, readFile, rename, rm, stat, unlink, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { hostPaths } from './paths.ts'
import { HOST_PROTOCOL } from './protocol.ts'
import { ShunHostService } from './service.ts'

import { privateSocketDirectory, socketAddress } from './client.ts'
export { createHostClient, verifyHost } from './client.ts'

const maxBody = 29_000_000
async function socketIsAlive(socket: string) {
  return new Promise<boolean>((resolve, reject) => {
    const connection = createConnection(socket)
    connection.setTimeout(2000)
    connection.once('connect', () => { connection.destroy(); resolve(true) })
    connection.once('timeout', () => { connection.destroy(); reject(Error('Shun service is not responding.')) })
    connection.once('error', (error: NodeJS.ErrnoException) => {
      if (['ENOENT', 'ECONNREFUSED'].includes(error.code || '')) resolve(false)
      else reject(error)
    })
  })
}

export async function startHostServer(home?: string, suppliedService?: Pick<ShunHostService, 'initialize' | 'close' | 'call' | 'runs'>) {
  const paths = hostPaths(home)
  await mkdir(paths.serviceRoot, { recursive: true, mode: 0o700 })
  await chmod(paths.serviceRoot, 0o700)
  if (process.platform !== 'win32') {
    await mkdir(paths.socketDirectory, { recursive: true, mode: 0o700 })
    await privateSocketDirectory(paths.socketDirectory)
  }
  const lock = join(paths.serviceRoot, 'owner')
  try { await mkdir(lock, { mode: 0o700 }) }
  catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
    let stale = false
    try {
      const pid = Number(await readFile(join(lock, 'pid'), 'utf8'))
      if (Number.isInteger(pid) && pid > 0) {
        try { process.kill(pid, 0) } catch (error) { stale = (error as NodeJS.ErrnoException).code === 'ESRCH' }
      }
    } catch { stale = Date.now() - (await stat(lock)).mtimeMs > 30_000 }
    if (!stale) throw Error('Shun service is already running or starting.')
    await rm(lock, { recursive: true, force: true })
    await mkdir(lock, { mode: 0o700 })
  }
  // Remove ownership atomically. If the desktop exits during recursive
  // cleanup, the next launch must never find an empty owner directory.
  async function releaseOwner() {
    const retired = join(paths.serviceRoot, 'retired-' + randomBytes(12).toString('hex'))
    await rename(lock, retired)
    await rm(retired, { recursive: true, force: true })
  }
  try {
  await writeFile(join(lock, 'pid'), String(process.pid), { mode: 0o600 })
  try { await writeFile(paths.token, randomBytes(32).toString('hex'), { flag: 'wx', mode: 0o600 }) }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error }
  const token = (await readFile(paths.token, 'utf8')).trim()
  if (!/^[a-f0-9]{64}$/.test(token)) throw Error('Shun service access token is invalid.')
  const socketPath = socketAddress(paths, token)
  if (await socketIsAlive(socketPath)) throw Error('Shun service is already running.')
  if (process.platform !== 'win32') await unlink(socketPath).catch(error => { if (error.code !== 'ENOENT') throw error })
  const service = suppliedService || new ShunHostService(home)
  let ready = false
  const server = createServer(async (req, res) => {
    const answer = (status: number, value: unknown) => { res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' }); res.end(JSON.stringify(value)) }
    const auth = Buffer.from(req.headers.authorization || ''), expected = Buffer.from(`Bearer ${token}`)
    if (req.method !== 'POST' || req.url !== '/rpc' || req.headers.origin || auth.length !== expected.length || !timingSafeEqual(auth, expected)) {
      answer(403, { ok: false, error: 'Shun connection is not authorized.' }); return
    }
    if (!ready) { answer(503, { ok: false, error: 'Shun service is starting.' }); return }
    try {
      let size = 0; const chunks: Buffer[] = []
      for await (const chunk of req) {
        size += chunk.length
        if (size > maxBody) { answer(413, { ok: false, error: 'Shun request is too large.' }); return }
        chunks.push(chunk)
      }
      const { method, input } = JSON.parse(Buffer.concat(chunks).toString('utf8'))
      if (typeof method !== 'string' || !input || typeof input !== 'object' || Array.isArray(input)) throw Error('Invalid Shun request.')
      if (method === 'service.stop') {
        if (Object.keys(service.runs.snapshot()).length) throw Error('Stop active tasks before stopping the Shun service.')
        answer(200, { ok: true, result: true })
        setImmediate(() => server.emit('shun-stop'))
        return
      }
      answer(200, { ok: true, result: await service.call(method, input) })
    } catch (error) { answer(400, { ok: false, error: error instanceof Error ? error.message : 'Shun request failed.' }) }
  })
  server.requestTimeout = 125_000
  await new Promise<void>((resolve, reject) => { server.once('error', reject); server.listen(socketPath, resolve) })
  try {
    if (process.platform !== 'win32') await chmod(socketPath, 0o600)
    await service.initialize()
    ready = true
  } catch (error) { server.close(); await service.close(); throw error }
  let closing: Promise<void> | undefined
  async function close() {
    ready = false
    await service.close()
    server.closeIdleConnections()
    await new Promise<void>(resolve => server.close(() => resolve()))
    await releaseOwner()
  }
  return { service, server, socketPath, close: () => closing ??= close() }
  } catch (error) { await releaseOwner(); throw error }
}
