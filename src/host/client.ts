import { request } from 'node:http'
import { lstat, readFile } from 'node:fs/promises'
import { hostPaths } from './paths.ts'
import { HOST_PROTOCOL, type HostCall } from './protocol.ts'

export function socketAddress(paths: ReturnType<typeof hostPaths>, token: string) {
  // A Windows pipe name includes an unguessable component; Unix sockets live
  // inside a private directory and are checked before credentials are sent.
  return process.platform === 'win32' ? `${paths.socket}-${token.slice(0, 24)}` : paths.socket
}
export async function privateSocketDirectory(path: string) {
  const info = await lstat(path)
  if (!info.isDirectory() || info.isSymbolicLink() || (process.getuid && info.uid !== process.getuid()) || (info.mode & 0o077)) throw Error('Shun service socket directory must be private to this user.')
}
export function createHostClient(home?: string, signal?: AbortSignal): HostCall {
  const paths = hostPaths(home)
  return async (method, input = {}) => {
    const token = (await readFile(paths.token, 'utf8')).trim()
    if (!/^[a-f0-9]{64}$/.test(token)) throw Object.assign(Error('Shun service is starting.'), { code: 'SHUN_STARTING' })
    if (process.platform !== 'win32') await privateSocketDirectory(paths.socketDirectory)
    const socketPath = socketAddress(paths, token)
    const body = JSON.stringify({ method, input })
    return new Promise((resolve, reject) => {
      const req = request({ signal, socketPath, path: '/rpc', method: 'POST', headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json', 'content-length': Buffer.byteLength(body) } }, response => {
        const chunks: Buffer[] = []; let size = 0
        response.on('data', chunk => { size += chunk.length; if (size > 64_000_000) response.destroy(Error('Shun response is too large.')); else chunks.push(chunk) })
        response.on('error', reject)
        response.on('end', () => {
          try {
            const value = JSON.parse(Buffer.concat(chunks).toString('utf8'))
            if (!value.ok) reject(Object.assign(Error(value.error || 'Shun request failed.'), { code: response.statusCode === 503 ? 'SHUN_STARTING' : undefined }))
            else resolve(value.result)
          } catch (error) { reject(error) }
        })
      })
      req.setTimeout(120_000, () => req.destroy(Error('Shun service request timed out.')))
      req.on('error', reject)
      req.end(body)
    })
  }
}

export async function verifyHost(call: HostCall) {
  const hello = await call('hello')
  if (hello.protocol !== HOST_PROTOCOL) throw Error('Shun service and interface versions are incompatible. Finish active tasks, then restart the service.')
  return hello
}
