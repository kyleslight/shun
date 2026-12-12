import test from 'node:test'
import assert from 'node:assert/strict'
import { taskModelSettings, selectModelSettings } from './task-model-settings.ts'
import type { Settings } from '../shared.ts'

test('resuming a task uses its selected model window rather than the legacy global default', () => {
  const settings = { contextWindow: 32768, maxTokens: 4096, model: 'small', providerId: 'local', providers: [{ id: 'local', endpoint: 'http://localhost', contextWindow: 131072, models: [{ id: 'large', contextWindow: 524288, maxOutputTokens: 16384 }] }] } as Settings
  const resolved = selectModelSettings(settings, { workspace: '/project', model: 'large' })
  assert.equal(resolved.contextWindow, 524288)
  assert.equal(resolved.maxTokens, 16384)
  assert.equal(resolved.workspace, '/project')
  assert.equal(settings.contextWindow, 32768)
  assert.throws(() => selectModelSettings(settings, { workspace: '' }), /unavailable/)
  assert.equal(selectModelSettings({ ...settings, providers: [{ ...settings.providers[0], models: undefined }] }, { workspace: '' }).contextWindow, 131072)
})

test('a subscription task retains its connection and limits when the global provider changes to local', () => {
  const settings = { model: 'local-model', providerId: 'local', endpoint: 'http://localhost', contextWindow: 32768, maxTokens: 32768,
    providers: [
      { id: 'local', endpoint: 'http://localhost', contextWindow: 32768, models: [{ id: 'local-model', contextWindow: 524288, maxOutputTokens: 32768 }] },
      { id: 'subscription', endpoint: 'https://example.com/subscription', apiKey: '', models: [{ id: 'astra', contextWindow: 272000, maxOutputTokens: 128000 }] },
    ] } as unknown as Settings
  const resolved = selectModelSettings(settings, { workspace: '/project', model: 'astra' })
  assert.equal(resolved.providerId, 'subscription')
  assert.equal(resolved.endpoint, 'https://example.com/subscription')
  assert.equal(resolved.contextWindow, 272000)
  assert.equal(resolved.maxTokens, 128000)
  assert.equal(settings.providerId, 'local')
  assert.equal(selectModelSettings(settings, { workspace: '', model: 'local-model' }).providerId, 'local')
  assert.throws(() => selectModelSettings(settings, { workspace: '', model: 'removed-model' }), /unavailable/)
  const duplicated = { ...settings, providers: [...settings.providers, { ...settings.providers[1], id: 'another-subscription' }] }
  assert.throws(() => selectModelSettings(duplicated, { workspace: '', model: 'astra' }), /multiple/)
})

test('main and delegated tasks share the current model despite saved overrides', () => {
  const configured = { model: 'current', providerId: 'subscription', providers: [
    { id: 'subscription', endpoint: 'https://example.com', models: [{ id: 'current', contextWindow: 272000, maxOutputTokens: 128000 }] },
    { id: 'local', endpoint: 'http://localhost', models: [{ id: 'old', contextWindow: 32768 }] },
  ] } as unknown as Settings
  for (const model of ['old', 'removed', undefined]) {
    const resolved = taskModelSettings(configured, { workspace: '/project', model })
    assert.equal(resolved.model, 'current')
    assert.equal(resolved.providerId, 'subscription')
    assert.equal(resolved.contextWindow, 272000)
  }
})
