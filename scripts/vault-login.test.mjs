import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import {runInNewContext} from 'node:vm'

const source = readFileSync(new URL('../packages/desktop/ShunVault.swift', import.meta.url),'utf8')
const script = source.split('static let script = #"""')[1].split('"""#')[0]

function appleForm() {
  let time = 0, poll, clicks = 0
  const timers = [], events = [], listeners = {}
  const element = () => ({
    getClientRects: () => [1], closest: () => null, matches: () => false,
    value: '', blur() {}, click() { clicks++ },
  })
  const user = element(), submit = element()
  user.value = 'user@example.test'
  const nodes = {'#account_name_text_field':user,'#sign-in':submit}
  const window = {}
  const document = {
    addEventListener(type, action) {listeners[type] = action},
    querySelectorAll: () => [],
    querySelector: selector => nodes[selector],
  }
  runInNewContext(script, {
    document,window,top:{},self:{},location:{origin:'https://idmsa.apple.com'},
    getComputedStyle: () => ({opacity:'1'}),
    webkit:{messageHandlers:{vault:{postMessage: e => events.push(e.kind)}}},
    Date:{now:()=>time},setInterval: f => {poll=f},
    setTimeout: (f,delay) => timers.push({f,at:time+delay}),
  })
  poll()
  assert.deepEqual(events,['account'])
  window.applyAnswer({account:user.value})
  return {
    nodes,submit,user,window,listeners,
    clicks:()=>clicks,
    advance(ms) {
      const end = time+ms
      while (timers.length && timers[0].at<=end) {
        const {at,f} = timers.shift()
        time=at
        f()
      }
      time=end
    },
  }
}

test('waits through button replacement and submits only once', () => {
  const form=appleForm()
  form.advance(300)
  assert.equal(form.clicks(),0)
  const replacement = {...form.submit, matches:()=>true}
  form.nodes['#sign-in']=replacement
  form.advance(500)
  replacement.matches=()=>false
  form.advance(300)
  assert.equal(form.clicks(),0)
  form.advance(5000)
  assert.equal(form.clicks(),1)
})

test('manual takeover, edits and a form already submitted cancel a pending click', () => {
  for (const act of [f=>f.window.stopVault(), f=>f.listeners.pointerdown(), f=>f.listeners.submit(), f=>{f.user.value=''}]) {
    const form=appleForm()
    form.advance(200)
    act(form)
    form.advance(5000)
    assert.equal(form.clicks(),0)
  }
})
