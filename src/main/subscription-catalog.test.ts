import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { openaiCodexProvider } from '@earendil-works/pi-ai/providers/openai-codex'
import { SubscriptionCatalog } from './subscription-catalog.ts'
const template = openaiCodexProvider().getModels()[0]
const token = (account = 'fixture') => `x.${Buffer.from(JSON.stringify({ 'https://api.openai.com/auth': { chatgpt_account_id: account } })).toString('base64url')}.x`
const payload = (id = 'future-model') => ({ models: [{ slug: id, display_name: id, visibility: 'list', priority: 1, context_window: 500000, supported_reasoning_levels: [{ effort: 'low' }], input_modalities: ['text', 'image'] }, { slug: 'hidden', visibility: 'hide', context_window: 1000 }] })
test('subscription catalog automatically discovers new models and coalesces concurrent refreshes', async () => {
  let now = 1000, calls = 0
  const catalog = new SubscriptionCatalog({ template, now: () => now, fetcher: async () => { calls++; return Response.json(payload(`model-${calls}`)) } })
  const first = await Promise.all([catalog.models(token()), catalog.models(token())])
  assert.equal(calls, 1); assert.equal(first[0][0].id, 'model-1'); assert.equal(first[0].length, 1)
  now += 3600001
  assert.equal((await catalog.models(token()))[0].id, 'model-2')
  assert.equal((await catalog.models(token(), true))[0].id, 'model-3')
})
test('a restart and network failure retain the last valid account catalog', async () => {
  const cacheFile = join(await mkdtemp(join(tmpdir(), 'shun-catalog-')), 'models.json')
  const initial = new SubscriptionCatalog({ template, cacheFile, now: () => 1000, fetcher: async () => Response.json(payload()) })
  await initial.models(token())
  let calls = 0
  const offline = new SubscriptionCatalog({ template, cacheFile, now: () => 4000000, fetcher: async () => { calls++; throw Error('offline') } })
  assert.equal((await offline.models(token()))[0].id, 'future-model')
  await offline.models(token()); assert.equal(calls, 1)
  await assert.rejects(offline.models(token(), true), /offline/)
  await assert.rejects(offline.models(token('another-account')), /could not be refreshed/)
})
test('an empty or malformed refreshed catalog does not erase the valid list', async () => {
  let bad = false
  const catalog = new SubscriptionCatalog({ template, fetcher: async () => Response.json(bad ? {models: []} : payload()) })
  await catalog.models(token()); bad = true
  await assert.rejects(catalog.models(token(), true), /previous list/)
  assert.equal((await catalog.models(token()))[0].id, 'future-model')
})

test('catalog updates preserve the selected model and custom limits, and do not restore a removed provider', async () => {
  const { mergeSubscriptionCatalog } = await import('../provider-settings.ts')
  const provider = { id: 'subscription', name: 'Subscription', authMode: 'subscription' as const, kind: 'cloud' as const, endpoint: '', apiKey: '', contextWindow: 200000, models: [{id:'current',contextWindow:200000,maxOutputTokens:64000}] }
  const settings = { providers:[provider],providerId:provider.id,model:'current',endpoint:'',apiKey:'',contextWindow:160000,maxTokens:32000 }
  const catalog = { ...provider,models:[{id:'new',contextWindow:500000,maxOutputTokens:128000},{id:'current',contextWindow:400000,maxOutputTokens:128000}] }
  const next = mergeSubscriptionCatalog(settings,catalog)
  assert.equal(next.model,'current');assert.equal(next.contextWindow,160000);assert.equal(next.maxTokens,32000)
  assert.equal(next.providers[0].models[0].id,'new')
  assert.equal(mergeSubscriptionCatalog(next,catalog),next)
  const removed={...settings,providers:[]};assert.equal(mergeSubscriptionCatalog(removed,catalog),removed)
})
