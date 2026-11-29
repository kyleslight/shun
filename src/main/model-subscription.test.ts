import test from 'node:test'
import assert from 'node:assert/strict'
import { ModelSubscriptionService, SubscriptionCredentialStore, subscriptionConfiguration } from './model-subscription.ts'
import { MemoryPluginSecretStore } from './plugin-secrets.ts'
import type { OAuthAuth, OAuthCredential } from '@earendil-works/pi-ai'
const credential: OAuthCredential = { type: 'oauth', access: 'secret-access', refresh: 'secret-refresh', expires: Date.now() + 3600000 }
const tick = () => new Promise(resolve => setImmediate(resolve))

test('subscription login exposes only a device code and model configuration', async () => {
  const store = new SubscriptionCredentialStore(new MemoryPluginSecretStore())
  let finish!: (value: OAuthCredential) => void
  const opened: string[] = []
  const oauth: OAuthAuth = { name: 'Test', login: async interaction => {
    assert.equal(await interaction.prompt({ type: 'select', message: '', options: [{ id: 'device_code', label: '' }] }), 'device_code')
    interaction.notify({ type: 'device_code', userCode: 'TEST-CODE', verificationUri: 'https://auth.openai.com/codex/device' })
    return new Promise(resolve => { finish = resolve })
  }, refresh: async value => value, toAuth: async value => ({ apiKey: value.access }) }
  const service = new ModelSubscriptionService(store, async url => { opened.push(url) }, oauth)
  service.start(); await tick()
  assert.equal((await service.status()).code, 'TEST-CODE')
  assert.equal(opened.length, 1)
  finish(credential); await tick()
  const status = await service.status()
  assert.equal(status.status, 'connected')
  assert.ok(status.provider?.models?.length)
  assert.doesNotMatch(JSON.stringify(status), /secret-access|secret-refresh/)
  assert.equal((await service.auth()).auth.apiKey, 'secret-access')
  await service.logout()
  await assert.rejects(service.auth(), /Sign in/)
})

test('cancelling a login prevents a late token response from restoring it', async () => {
  const store = new SubscriptionCredentialStore(new MemoryPluginSecretStore())
  let finish!: (value: OAuthCredential) => void
  const oauth: OAuthAuth = { name: 'Test', login: async () => new Promise(resolve => { finish = resolve }), refresh: async value => value, toAuth: async value => ({ apiKey: value.access }) }
  const service = new ModelSubscriptionService(store, async () => {}, oauth)
  service.start(); await tick(); await service.logout(); finish(credential); await tick()
  assert.equal((await service.status()).status, 'disconnected')
  assert.equal(await store.read(subscriptionConfiguration().id), undefined)
})

test('parallel model requests refresh a rotating credential only once', async () => {
  const store = new SubscriptionCredentialStore(new MemoryPluginSecretStore())
  await store.modify(subscriptionConfiguration().id, async () => ({ ...credential, expires: 0 }))
  let refreshes = 0
  const service = new ModelSubscriptionService(store, async () => {}, { name: 'Test', login: async () => credential, refresh: async () => { refreshes++; await tick(); return credential }, toAuth: async value => ({ apiKey: value.access }) })
  await Promise.all(Array.from({ length: 5 }, () => service.auth()))
  assert.equal(refreshes, 1)
})
