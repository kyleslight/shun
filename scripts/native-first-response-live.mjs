// Native Personal first-visible-text check. Use the selected local connection
// and isolated task journals. No activity is added to the user's conversation.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { crc32, deflateSync } from 'node:zlib'
import { mkdir, mkdtemp, readFile, writeFile, rm, cp } from 'node:fs/promises'
import { createConnection } from 'node:net'
import { homedir, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { performance } from 'node:perf_hooks'

const limit = 20_000
const source = join(homedir(), '.shun')
const settings = JSON.parse(await readFile(join(source, 'native/settings.json'), 'utf8'))
const provider = settings.providers.find(p => p.id === settings.providerId)
assert.equal(provider?.name, 'Spark', 'Select the local connection for this live test')
const exe = resolve(process.env.SHUN_TEST_BIN || 'packages/native/target/release/shun')
const root = await mkdtemp(join(tmpdir(), 'shun-first-'))
const file = name => join(root, name)
const id = 'shun-personal-assistant'
const ids = [id, 'cold', 'parallel-a', 'parallel-b', 'during-summary', 'image']
const results = []
let child, lastSubmitted
const replay = process.env.SHUN_RESPONSE_REPLAY === '1'
async function rpc(method, input = {}) {
  const socket = createConnection(file('native/rpc'))
  socket.setTimeout(5000, () => socket.destroy(Error('Local service timeout')))
  const chunks = []
  socket.write(JSON.stringify({ method, input }) + '\n')
  for await (const bytes of socket) chunks.push(bytes)
  const response = JSON.parse(Buffer.concat(chunks))
  if (response.error) throw Error(response.error)
  return response.result
}

// Local fixtures keep the live check independent of private photos.
function solidPng(rgb) {
  const word = n => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b }
  const chunk = (type, data) => {
    const bytes = Buffer.concat([Buffer.from(type), data])
    return Buffer.concat([word(data.length), bytes, word(crc32(bytes))])
  }
  const width = 946, height = 2048
  const row = Buffer.alloc(1 + width * 3)
  row.fill(Buffer.from(rgb), 1)
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', Buffer.concat([word(width), word(height), Buffer.from([8,2,0,0,0])])),
    chunk('IDAT', deflateSync(Buffer.concat(Array(height).fill(row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]).toString('base64')
}

async function seed(taskId) {
  const journal = 'native/events/' + taskId + '.jsonl'
  if (taskId === id && replay) {
    await cp(join(source, journal), file(journal))
    await cp(join(source, 'native/attachments', taskId), file('native/attachments/' + taskId), { recursive: true })
    await cp(join(source, 'assistant-topics.json'), file('assistant-topics.json'))
    return
  }
  const rows = []
  const append = payload => rows.push(JSON.stringify({ taskId, at: Date.now(), seq: rows.length + 1, payload }))
  for (let i = 0; i < 34; i++) {
    const runId = randomUUID(), messageId = randomUUID()
    append({ type: 'request', messageId, runId, text: '第' + i + '份工作记录 ' + randomUUID(), attachments: [] })
    append({ type: 'round', input: messageId, messages: [
      { role: 'assistant', content: '', tool_calls: [{ id: 'read-' + i, type: 'function', function: { name: 'read', arguments: '{"path":"notes"}' } }] },
      { role: 'tool', tool_call_id: 'read-' + i, content: '以下为历史记录。'.repeat(900) },
    ] })
    append({ type: 'round', input: '', messages: [{ role: 'assistant', content: '已记录第' + i + '份文件。' }] })
  }
  await writeFile(file(journal), rows.join('\n') + '\n')
}

async function ask(taskId, question, expected, attachments = [], requiredTool) {
  const { sequence } = await rpc('task.events', { taskId, after: Number.MAX_SAFE_INTEGER })
  const started = performance.now()
  lastSubmitted = started
  const { runId } = await rpc('task.send', { taskId, text: question, attachments })
  let after = sequence, answer = '', firstVisibleMs, timing, failed
  let firstToolMs, lastToolMs
  const completed = new Set()
  const calls = [], usage = []
  let verifiedAnswer = ''
  while (performance.now() - started < (requiredTool ? 180_000 : 35_000)) {
    const batch = await rpc('task.events', { taskId, after })
    after = batch.sequence
    for (const { payload } of batch.events) {
      if (payload.runId !== runId) continue
      const e = payload.event
      if (e?.type === 'error' || e?.type === 'cancelled') failed = e.type
      if (e?.type === 'context') {
        timing = e.timing
        usage.push({ prompt: timing?.promptTokens, cached: timing?.cachedTokens, completion: timing?.completionTokens, reasoning: timing?.reasoningTokens, firstOutputMs: timing?.firstOutputMs })
      }
      if (e?.type === 'tool') {
        firstToolMs ??= Math.ceil(performance.now() - started)
        if (e.tool.state === 'done') {
          calls.push(e.tool.name)
          completed.add(e.tool.name)
          lastToolMs = Math.ceil(performance.now() - started)
          verifiedAnswer = ''
        }
      }
      if (e?.type === 'delta' && e.text) {
        verifiedAnswer += e.text
        answer += e.text
        if (answer.trim()) firstVisibleMs ??= Math.ceil(performance.now() - started)
      }
    }
    if (!batch.activeRun) break
    // Score the first event independently. Keep collecting usage on a miss.
    await sleep(25)
  }
  if ((await rpc('task.events', { taskId, after })).activeRun) {
    failed ||= 'unfinished'
    await rpc('task.stop', { taskId })
  }
  const firstActivityMs = Math.min(firstVisibleMs ?? Infinity, firstToolMs ?? Infinity)
  const passed = !failed && firstActivityMs <= limit && firstVisibleMs != null && expected.test(verifiedAnswer.trim())
    && (!requiredTool || [...completed].some(name => requiredTool.test(name)))
  // The durable round checkpoint has a sequence but no runId.
  const batches = (await readFile(file('native/events/' + taskId + '.jsonl'), 'utf8')).trim().split('\n')
    .filter(Boolean).map(line => JSON.parse(line))
    .filter(r => r.seq > sequence && r.payload.type === 'round' && r.payload.messages.some(m => m.tool_calls?.length)).length
  const row = { taskId, usage, firstActivityMs, firstVisibleMs, firstTextWithinTwentySeconds: firstVisibleMs <= limit, firstToolMs, lastToolMs, tools: [...completed], calls, batches,
    totalMs: Math.ceil(performance.now() - started), prompt: timing?.promptTokens, cached: timing?.cachedTokens, failed, passed }
  results.push(row)
  console.log(JSON.stringify(row))
}

async function busy() {
  const r = await fetch(provider.endpoint.replace(/\/$/, '') + '/load', {
    headers: { Authorization: 'Bearer ' + provider.apiKey }, redirect: 'error', signal: AbortSignal.timeout(3000),
  })
  assert.ok(r.ok, 'Missing generation activity counters')
  return (await r.json()).running > 0
}

try {
  await mkdir(file('native/events'), { recursive: true })
  await cp(join(source, 'web-network.json'), file('web-network.json')).catch(err => { if (err.code !== 'ENOENT') throw err })
  await writeFile(file('native/settings.json'), JSON.stringify({ ...settings, providers: [provider] }), { mode: 0o600 })
  const tasks = ids.map(id => ({ id, purpose: 'assistant', title: 'Shun', turns: [] }))
  await writeFile(file('state.json'), JSON.stringify({ tasks }))
  await writeFile(file('AGENTS.md'), 'Isolated test workspace ' + randomUUID() + '\n')
  if (process.env.SHUN_RESPONSE_KV !== '1' && process.env.SHUN_KV_IMAGES !== '1') {
    for (const taskId of ids) await seed(taskId)
  }
  child = spawn(exe, ['--serve'], { cwd: root, env: { ...process.env, SHUN_HOME: root, SHUN_USER_DATA: root }, stdio: 'ignore' })
  for (let n = 0; n < 100; n++) {
    if (await rpc('hello').catch(() => null)) break
    await sleep(50)
  }
  if (process.env.SHUN_KV_IMAGES === '1') {
    const photo = async rgb => (await rpc('attachment.add', { taskId:id, name:'screen.png', data:solidPng(rgb) })).id
    const red = await photo([255,0,0])
    const blue = await photo([0,0,255])
    await ask(id, '这两张图按发送顺序分别是什么颜色？只说颜色。', /红.*蓝/s, [red,blue])
    await ask(id, '如果我只保留第二张，留下的是哪种颜色？只说颜色。', /蓝/)
    const before = results[0].usage.at(-1), after = results[1].usage[0]
    // The local image processor expands each 946x2048 fixture to 45x21
    // patches plus row separators and delimiters. Only the prefix before
    // the first image is eligible for a text KV checkpoint.
    const imageRows = 2 * (45 * (21 + 1) + 2)
    const textTokens = before.prompt - imageRows
    console.log(JSON.stringify({imageRows, wholePromptReuse:after.cached / before.prompt,
      textReuse:after.cached / textTokens}))
    assert.ok(textTokens > 0 && after.cached >= textTokens * .95, 'Missing pre-image text checkpoint')
    assert.ok(after.prompt >= before.prompt, 'Both images must remain in the follow-up')
  } else if (process.env.SHUN_RESPONSE_KV === '1') {
    const fixture = file('standalone/' + id)
    await mkdir(fixture, {recursive:true})
    const stress = process.env.SHUN_KV_LONG === '1'
    const files = stress ? ['runs', 'release', 'staging'] : ['runs']
    for (const [index, name] of files.entries()) {
      const version = 143 + 2 * index
      await writeFile(join(fixture, name + '.csv'), 'version,elapsed,ok\n' +
        Array.from({length:stress ? 1300 : 680}, (_, i) => [version+i%2,30+i%11,i%7?1:0].join(',')).join('\n'))
      await ask(id, '用 read 读下当前目录 ' + name + '.csv 全文，告诉我列名和第一行数据，简短。',
        new RegExp(version + '[^\\d]+30[^\\d]+0(?!\\d)'), [], /^read$/)
    }
    await ask(id, '那最后一行呢？', stress ? /148\D+31\D+1(?!\d)/ : /144\D+38\D+0(?!\d)/)
    for (let i = 1; i < results.length; i++) {
      const before = results[i-1].usage.at(-1), after = results[i].usage[0]
      assert.ok(before?.prompt > 0 && after?.cached >= before.prompt * 0.95, 'Expected reuse of the previous input on the first follow-up request')
    }
  } else if (process.env.SHUN_RESPONSE_QUICK === '1') {
    const fixture = file('standalone/parallel-a')
    await mkdir(fixture, {recursive:true})
    for (const [name, count] of [['a', 137], ['b', 206], ['c', 95]]) {
      await writeFile(join(fixture, name + '.txt'), 'items=' + count)
    }
    await ask('parallel-a', '帮我读当前目录的 a.txt、b.txt、c.txt，算一下 items 合计，直接给数字。', /^438/, [], /^(read|bash)$/)

    for (const [task, question] of [
      [id, 'Grok Bot 背后最可能的模型是什么，你看下社区怎么说的'],
      ['cold', '帮我看看社区对双 DGX Spark 跑大模型的速度评价，简单说一下。'],
    ]) {
      await ask(task, question, /[\p{Script=Han}]/u, [], /^web_search$/)
      const { calls, batches } = results.at(-1)
      assert.ok(batches > 0 && calls.every(name => ['web_search', 'web_read'].includes(name)),
        'Quick public lookup should stay on the web')
    }
  } else if (process.env.SHUN_RESPONSE_TOOLS === '1') {
    await ask(id, '帮我查下苹果官方文档，TestFlight 的内部和外部测试分别能加多少人，外部第一版要不要审核，构建能用多久？给我原文链接。',
      /^(?=[\s\S]*100)(?=[\s\S]*(?:10,?000|1\s*万))(?=[\s\S]*90)(?=[\s\S]*developer\.apple\.com)/, [], /^(web_search|web_read|research_fanout)$/)
  } else {
    await ask('cold', '一小时有多少分钟？只回复数字。', /^60/)
    await ask(id, '明白，感谢', /^(?:[\p{Script=Han}]|[\p{Extended_Pictographic}])/u)
    await Promise.all([
      ask('parallel-a', '一周有几天？只回复数字。', /^7/),
      ask('parallel-b', '一年有多少个月？只回复数字。', /^12/),
    ])
    if (process.env.SHUN_RESPONSE_IMAGE) {
      const data = (await readFile(process.env.SHUN_RESPONSE_IMAGE)).toString('base64')
      const attachment = await rpc('attachment.add', { taskId: 'image', name: 'screen.png', data })
      await ask('image', '截图里红框中的第一行错误是什么？只抄写这一行。', /^Model stream ended unexpectedly/i, [attachment.id])
    }
    if (process.env.SHUN_RESPONSE_IDLE === '1') {
      const started = performance.now()
      while (performance.now() - started < 80_000 && !await busy()) await sleep(250)
      assert.ok(performance.now() - lastSubmitted >= 55_000 && await busy(), 'No idle request observed')
      await ask('during-summary', '一天有多少小时？只回复数字。', /^24/)
    }
  }
  assert.ok(results.every(r => r.passed), 'Expected first text or tool within 20 seconds and a complete answer')
} finally {
  if (child) {
    await rpc('service.stop').catch(() => {})
    if (child.exitCode == null) child.kill()
  }
  await rm(root, { recursive: true, force: true })
}
