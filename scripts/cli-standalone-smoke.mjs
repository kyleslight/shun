import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { createServer } from 'node:http'
import { mkdtemp, mkdir, rm, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { promisify } from 'node:util'
import { createConnection } from 'node:net'

const execute = promisify(execFile)
const archive = resolve(process.argv[2] || `release-cli/shun-cli-${process.platform}-${process.arch}.${process.platform === 'win32' ? 'zip' : 'tar.gz'}`)
const temporary = await mkdtemp(join(tmpdir(), 'shun-standalone-smoke-'))
const home = join(temporary, 'home'), workspace = join(temporary, 'work')
async function call(method,input={}) {
  const rpc = join(home,'native','rpc')
  const socket = createConnection(process.platform === 'win32' ? '\\\\.\\pipe\\shun-'+await readFile(rpc,'utf8') : rpc)
  socket.setTimeout(5000,()=>socket.destroy(Error('RPC timeout')))
  socket.write(JSON.stringify({method,input})+'\n')
  const chunks=[]
  for await (const chunk of socket) chunks.push(chunk)
  const {error,result}=JSON.parse(Buffer.concat(chunks))
  if (error) throw Error(error)
  return result
}
let servicePid
const provider = createServer(async (req, res) => {
  let raw = ''; for await (const chunk of req) raw += chunk
  const body = JSON.parse(raw)
  res.writeHead(200, { 'content-type': 'text/event-stream' })
  const base = { id: 'standalone', object: 'chat.completion.chunk', model: body.model, created: 1 }
  res.write(`data: ${JSON.stringify({ ...base, choices: [{ index: 0, delta: { role: 'assistant', content: 'Standalone Shun works.' }, finish_reason: null }] })}\n\n`)
  res.end(`data: ${JSON.stringify({ ...base, choices: [{ index: 0, delta: {}, finish_reason: 'stop' }] })}\n\ndata: [DONE]\n\n`)
})
try {
  if(process.argv[2] !== '--installed') await execute('tar', ['-xf', archive, '-C', temporary])
  await mkdir(workspace)
  const executable = process.argv[2] === '--installed' ? resolve(process.argv[3]) : join(temporary, 'shun', process.platform === 'win32' ? 'shun.exe' : 'shun')
  const options = { cwd: workspace, env: { ...process.env, SHUN_HOME: home, SHUN_USER_DATA: home, SHUN_API_KEY: "fixture", PATH: process.argv[2] === '--installed' ? process.env.PATH : process.platform === 'win32' ? join(process.env.SystemRoot || 'C:\\Windows', 'System32') : '/usr/bin:/bin' }, timeout: 30000 }
  assert.match((await execute(executable, ['--version'], options)).stdout, /^Shun /)
  // Simultaneous initial clients must settle on one service owner.
  await Promise.all([execute(executable, ['tasks'], options), execute(executable, ['tasks'], options)])
  servicePid = (await call('hello')).pid
  await new Promise(resolve => provider.listen(0, '127.0.0.1', resolve))
  await execute(executable,['connect',`http://127.0.0.1:${provider.address().port}/v1`,'standalone-fixture'], options)
  const task = await call('task.create', { workspace })
  const result = await execute(executable, ['run', 'Hello', '--task', task.id], options)
  assert.match(result.stdout, /Standalone Shun works/)
  assert.equal((await call('hello')).pid, servicePid)
  assert.equal((await call('task.snapshot', { taskId: task.id })).turns.length, 2)
  await execute(executable, ['service', 'stop'], options)
  for (let attempt = 0; attempt < 50; attempt++) {
    try { await call('hello') } catch { servicePid = undefined; break }
    await new Promise(resolve => setTimeout(resolve, 100))
  }
  assert.equal(servicePid, undefined, 'service must shut down cleanly')
  console.log(process.argv[2] === '--installed' ? 'Installed npm smoke passed.' : 'Standalone smoke passed: no system Node/npm, simultaneous startup, provider configuration, real session execution, task persistence, graceful shutdown.')
} finally {
  if (servicePid) try { process.kill(servicePid, 'SIGTERM') } catch {}
  provider.closeAllConnections()
  await new Promise(resolve => provider.close(resolve))
  await rm(temporary, { recursive: true, force: true })
}
