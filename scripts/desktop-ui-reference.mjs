// Capture the production renderer on an isolated profile and record its resolved interaction styles.
import { mkdtemp, mkdir, writeFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createRequire } from 'node:module'
import { promisify } from 'node:util'
import { execFile, spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { setTimeout as delay } from 'node:timers/promises'
import puppeteer from 'puppeteer-core'

const require = createRequire(import.meta.url)
const root = fileURLToPath(new URL('../', import.meta.url))
const output = process.argv[2] ? resolve(process.argv[2]) : await mkdtemp(join(tmpdir(), 'shun-ui-reference-'))
await mkdir(output, { recursive: true })
const profile = await mkdtemp(join(tmpdir(), 'shun-ui-profile-'))
const userData = join(profile, 'user')
await mkdir(userData)
const endpoint = 'http://127.0.0.1:1/v1'
await writeFile(join(userData, 'state.json'), JSON.stringify({
  settings: { providerId: 'fixture', model: 'reference', language: 'en', theme: 'dark',
    providers: [{ id: 'fixture', kind: 'custom', name: 'Reference', endpoint, apiKey: '', models: [{ id: 'reference', name: 'Reference' }] }],
    endpoint, workspace: '', apiKey: '', maxTokens: 8192, contextWindow: 32768 },
  tasks: [],
}))
const compare = process.env.SHUN_COMPARE_NATIVE
const home = join(profile, 'home')
const server = compare ? await (await import('../src/host/transport.ts')).startHostServer(home) : null
async function sample(pid) {
  await delay(3000)
  return JSON.parse((await promisify(execFile)('python3', ['scripts/desktop-memory-macos.py', String(pid), '--idle', '6'], { encoding: 'utf8' })).stdout).desktop
}
const start = performance.now()
let browser
try {
  browser = await puppeteer.launch({
    executablePath: require('electron'), args: [root], ignoreDefaultArgs: true,
    pipe: true, headless: false, defaultViewport: null,
    env: { ...process.env, SHUN_USER_DATA: join(profile, 'user'), SHUN_TEST_TRANSPORT:'1',SHUN_HOME: join(profile, 'home') },
  })
  const target = await browser.waitForTarget(item => item.url().startsWith('file:') && item.url().includes('index.html'))
  const page = await target.page()
  const composer = await page.waitForSelector('.composer textarea', { visible: true })
  const deadline = performance.now() + 15000
  for (;;) {
    await composer.click()
    await page.keyboard.type('x')
    if (await composer.evaluate(e => e.value === 'x')) break
    if (performance.now() > deadline) throw Error('The visible composer did not accept input')
  }
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))
  const readyMs = Math.round(performance.now() - start)
  await page.keyboard.press('Backspace')
  await composer.evaluate(e => e.blur())
  await page.evaluate(() => document.fonts.ready)
  const desktop = compare ? await sample(browser.process().pid) : undefined
  const button = await page.waitForSelector('.sidebar-primary button:nth-child(2)')
  const states = {}
  async function capture(name) {
    // CSS transitions may be defined on the button or its children.
    await page.evaluate(async () => {
      await new Promise(requestAnimationFrame)
      const nav = document.querySelector('.sidebar-primary button:nth-child(2)')
      void getComputedStyle(nav).backgroundColor
      await new Promise(requestAnimationFrame)
      await Promise.allSettled(nav.getAnimations({ subtree: true }).filter(a => Number.isFinite(a.effect?.getComputedTiming().endTime)).map(animation => animation.finished))
    })
    states[name] = await button.evaluate(e => {
      const style = getComputedStyle(e), rect = e.getBoundingClientRect()
      return { x: rect.x, y: rect.y, width: rect.width, height: rect.height,
        background: style.backgroundColor, color: style.color, radius: style.borderRadius,
        cursor: style.cursor, font: style.font, transition: style.transition }
    })
    await page.screenshot({ path: join(output, name + '.png') })
  }
  await page.mouse.move(0, 0)
  await capture('normal')
  await button.hover()
  await capture('hover')
  await page.mouse.down()
  await capture('pressed')
  await page.mouse.up()
  await page.mouse.move(0, 0)
  await capture('released')
  await page.click('.context-meter')
  await page.waitForSelector('.context-popover')
  await delay(350)
  await page.screenshot({path:join(output,'usage.png')})
  const elements = await page.evaluate(()=>Array.from(document.querySelectorAll('.sidebar *, .stage>header *, .empty *, .dock *, .context-popover *')).map(e=>{
    const s=getComputedStyle(e),r=e.getBoundingClientRect()
    return {tag:e.tagName,c:e.getAttribute('class'),text:e.children.length?'':e.textContent,box:[r.x,r.y,r.width,r.height].map(Math.round),fs:s.fontSize,fw:s.fontWeight,lh:s.lineHeight,color:s.color,bg:s.backgroundColor,sw:s.strokeWidth,fill:s.fill,svg:e.tagName==='svg'?e.outerHTML:undefined}
  }).filter(e=>e.box[2]&&e.box[3]))
  await writeFile(join(output,'elements.json'),JSON.stringify(elements,null,2))
  await page.keyboard.press('Escape')
  const metadata = await page.evaluate(() => ({
    viewport: [innerWidth, innerHeight], deviceScaleFactor: devicePixelRatio,
    platform: document.documentElement.dataset.platform, theme: document.documentElement.dataset.theme,
  }))
  let native
  if (compare) {
    await browser.close()
    browser = undefined
    const launch = performance.now()
    const child = spawn(compare, ['--probe'], { env: { ...process.env, SHUN_TEST_TRANSPORT:'1',SHUN_HOME: home }, stdio: ['ignore', 'pipe', 'inherit'] })
    const timeout = setTimeout(() => child.kill(), 30000)
    try {
      for await (const line of createInterface({ input: child.stdout })) {
        if (line.startsWith('input-ready-ms')) native = { readyMs: Math.round(performance.now() - launch), ...await sample(child.pid) }
        if (native) break
      }
      if (!native) throw Error('Native input probe failed')
    } finally {
      clearTimeout(timeout)
      child.kill()
    }
  }
  await writeFile(join(output, 'reference.json'), JSON.stringify({ readyMs, desktop, native, ...metadata, states }, null, 2))
  console.log(output, readyMs + 'ms')
} finally {
  await browser?.close()
  await server?.close()
  await rm(profile, { recursive: true, force: true })
}
