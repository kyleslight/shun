import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { resolve, join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { stripVTControlCharacters as plain } from 'node:util'
import { createServer } from 'node:http'
import { spawn } from 'node-pty'
import { slashCommands } from '../src/cli/commands.ts'

const exe = resolve(process.argv[2] || 'packages/shun/bin/shun' + (process.platform === 'win32' ? '.exe' : ''))
const home = await mkdtemp(join(tmpdir(), 'shun-tui-'))
const data = join(home, 'desktop')
const env = { ...process.env, SHUN_HOME: home, SHUN_USER_DATA: data, TERM: 'xterm-256color' }
const requests = []
const server = createServer(async (req, res) => {
  if (req.url.endsWith('/models')) return res.end(JSON.stringify({ data: [{ id: 'fixture-model' }] }))
  let raw = ''
  for await (const chunk of req) raw += chunk
  requests.push(JSON.parse(raw))
  res.writeHead(200, { 'content-type': 'text/event-stream' })
  res.end(
    'data: ' +
      JSON.stringify({ choices: [{ index: 0, delta: { content: '**Reply confirmed**' }, finish_reason: null }] }) +
      '\n\ndata: [DONE]\n\n',
  )
})
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
let terminal, output, ended
function start(...args) {
  output = ''
  ended = false
  terminal = spawn(exe, args, { cwd: home, env, cols: 100, rows: 26 })
  terminal.onData((chunk) => {
    output += chunk
  })
  terminal.onExit(() => {
    ended = true
  })
}
// A PTY can split the same repaint across multiple reads. Only assert complete frames.
const frame = () => {
  const last = output.lastIndexOf('\x1b[?25l')
  const end = output.lastIndexOf('\x1b[?25h')
  return last >= 0 && end > last ? plain(output.slice(last, end)) : ''
}
async function until(text) {
  for (let i = 0; i < 120; i++) {
    if (text === null ? ended : frame().includes(text)) return
    await wait(50)
  }
  throw Error('Missing ' + text + ' in ' + frame().slice(-600))
}
async function send(keys, text) {
  output = ''
  terminal.write(keys)
  await until(text)
}
function stop() {
  execFileSync(exe, ['service', 'stop'], { env, stdio: 'pipe' })
}
try {
  const help = execFileSync(exe, ['--help'], { env, encoding: 'utf8' })
  for (const c of slashCommands) assert.ok(help.includes('/' + c.name.padEnd(15) + ' ' + c.description), c.name)
  start()
  await until('Connect a provider')
  await send('Anthropic\r', 'Paste your key')
  await send('fixture-secret', '••••')
  assert.ok(!output.includes('fixture-secret'))
  await send('\x1b', 'No project selected')
  await send('\x04', null)
  stop()
  await mkdir(data, { recursive: true })
  const settings = {
    model: 'fixture-model',
    providerId: 'local',
    providers: [
      {
        name: 'Local',
        id: 'local',
        endpoint: 'http://127.0.0.1:' + server.address().port + '/v1',
        api: 'openai-completions',
        models: [],
      },
    ],
  }
  const tasks = [
    {
      id: 'saved',
      title: 'Saved session',
      createdAt: 1,
      updatedAt: 2,
      workspace: '',
      turns: [
        { role: 'user', id: 'a', content: 'test' },
        {
          role: 'assistant',
          id: 'b',
          content: '## Results\n**Hello**',
          tools: [{ name: 'bash', state: 'done', input: { command: 'echo hi' }, output: 'detail-output' }],
        },
      ],
    },
  ]
  await writeFile(join(data, 'state.json'), JSON.stringify({ settings, tasks }))
  start()
  await until('No project selected')
  assert.ok(output.includes('38;5;205m') && frame().includes('_____') && frame().includes('─'.repeat(100)))
  assert.ok(!frame().includes('/trust'))
  const image = join(home, 'pasted image.png')
  await writeFile(
    image,
    Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
      'base64',
    ),
  )
  await send('\x1b[200~' + image + '\x1b[201~', 'Attached pasted image.png')
  await send('/images\r', 'Pending images')
  await send('\r', 'Remove from message')
  await send('\r', '▀')
  await send('/images\r', 'Pending images')
  await send('\r', 'Remove from message')
  await send('\x1b[B\r', 'No project selected')
  assert.ok(!frame().includes('pasted image.png'))
  await send('/model\r', 'Choose model')
  await send('\r', 'No project selected')
  await send('/providers\r', 'Add provider')
  await send('\x1b', 'Cancelled.')
  await send('/trust\r', 'Trust this project')
  await send('\r', 'No project selected')
  await send('/he', 'Show available commands')
  await send('\t', '/help ')
  await send('\r', 'Commands · choose to insert')
  await send('session\r', '/session ')
  await send('\r', 'Session:')
  await send('/tasks\r', 'Saved session')
  await send('\r', 'Command completed')
  assert.ok(!frame().includes('detail-output') && !frame().includes('**Hello**'))
  await send('\x0f', 'detail-output')
  await send('\x1b[200~你好 Shun\nsecond line\x1b[201~', 'second line')
  terminal.resize(30, 14)
  await wait(200)
  assert.ok(frame().includes('你好 Shun'))
  terminal.resize(100, 26)
  await send('\x03', 'No project selected')
  await send('/resume\r', 'Resume conversation')
  await send('\r', 'second line')
  assert.equal(requests.length, 0)
  await send('\r', 'Choose model')
  await send('\r', 'Reply confirmed')
  assert.ok(JSON.stringify(requests).includes('你好 Shun\\nsecond line'))
  await send('\x1b[A', 'second line')
  await send('\x15\x01\x7f\x15', 'Saved session')
  await send('/name Updated session\r', 'Updated session')
  await send('\x04', null)
  assert.ok(output.includes('shun --session saved'))
  start('-r')
  await until('Resume conversation')
  await send('\x1b', null)
  start('--session', 'saved')
  await until('Command completed')
  await send('\x04', null)
  console.log('Native terminal smoke passed')
} finally {
  server.closeAllConnections()
  server.close()
  if (!ended) terminal?.kill()
  try {
    stop()
  } catch {}
  await rm(home, { recursive: true, force: true })
}
