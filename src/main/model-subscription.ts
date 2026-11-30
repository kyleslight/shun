import { SubscriptionCatalog } from './subscription-catalog.ts'
import { registerProviderAdapter } from './provider-adapters.ts'
import { createModels, type Credential, type CredentialStore, type OAuthAuth, type Model } from '@earendil-works/pi-ai'
import { openaiCodexProvider } from '@earendil-works/pi-ai/providers/openai-codex'
import type { PluginSecretStore } from './plugin-secrets.ts'
import type { Provider, SubscriptionState } from '../shared.ts'

const providerId = 'chatgpt-subscription'
const upstream = openaiCodexProvider()

/** Serialize login, logout and rotated refresh tokens across all desktop tasks. */
export class SubscriptionCredentialStore implements CredentialStore {
  private pending: Promise<unknown> = Promise.resolve()
  private secrets: PluginSecretStore
  constructor(secrets: PluginSecretStore) { this.secrets = secrets }
  async read(id: string): Promise<Credential | undefined> {
    const value = await this.secrets.get(id)
    return value ? JSON.parse(value) : undefined
  }
  async list() {
    const credential = await this.read(providerId)
    return credential ? [{ providerId, type: credential.type }] : []
  }
  modify(id: string, fn: (current: Credential | undefined) => Promise<Credential | undefined>) {
    const operation = this.pending.then(async () => {
      const current = await this.read(id), next = await fn(current)
      if (next) await this.secrets.set(id, JSON.stringify(next))
      return next || current
    })
    this.pending = operation.catch(() => {})
    return operation
  }
  delete(id: string) {
    const operation = this.pending.then(() => this.secrets.delete(id))
    this.pending = operation.catch(() => {})
    return operation
  }
}

export function subscriptionConfiguration(source = upstream.getModels()): Provider {
  const models = source.map(model => ({ id: model.id, name: model.name, contextWindow: model.contextWindow, maxOutputTokens: model.maxTokens, reasoning: model.reasoning, vision: model.input.includes('image') }))
  return { id: providerId, name: 'ChatGPT subscription', kind: 'cloud', authMode: 'subscription', endpoint: upstream.baseUrl!, apiKey: '', contextWindow: models[0]?.contextWindow || 128000, models }
}

export class ModelSubscriptionService {
  private state: SubscriptionState = { status: 'disconnected' }
  private login?: AbortController
  private catalog: SubscriptionCatalog
  private currentModels = upstream.getModels()
  readonly models
  private credentials: CredentialStore
  private open: (url: string) => Promise<void>
  private oauth: OAuthAuth
  constructor(credentials: CredentialStore, open: (url: string) => Promise<void>, oauth: OAuthAuth = upstream.auth.oauth!, catalogOptions: { fetcher?: typeof fetch; cacheFile?: string } = {}) {
    this.credentials = credentials; this.open = open; this.oauth = oauth
    this.catalog = new SubscriptionCatalog({ template: upstream.getModels()[0], ...catalogOptions })
    this.models = createModels({ credentials })
    this.models.setProvider({ ...upstream, id: providerId, getModels: () => this.currentModels.map(model => ({ ...model, provider: providerId })), auth: { oauth } })
  }
  async status(): Promise<SubscriptionState> {
    if (this.state.status === 'pending' || this.state.status === 'error') return { ...this.state }
    if (!await this.credentials.read(providerId)) return { status: 'disconnected' }
    try { await this.refreshModels() } catch {}
    return { status: 'connected', provider: subscriptionConfiguration(this.currentModels) }
  }
  async refreshModels(force = false): Promise<Provider> {
    const auth = await this.auth()
    this.currentModels = await this.catalog.models(auth.auth.apiKey!, force)
    this.models.setProvider({ ...upstream, id: providerId, getModels: () => this.currentModels.map(model => ({ ...model, provider: providerId })), auth: { oauth: this.oauth } })
    return subscriptionConfiguration(this.currentModels)
  }
  async model(id: string): Promise<Model<any>> {
    try { await this.refreshModels() } catch {}
    const model = this.currentModels.find(model => model.id === id)
    if (!model) throw Error('Refresh subscription models to select an available model.')
    return model
  }
  start(): SubscriptionState {
    if (this.login) return { ...this.state }
    const controller = new AbortController()
    this.login = controller
    this.state = { status: 'pending' }
    void this.oauth.login({
      signal: controller.signal,
      prompt: async prompt => {
        if (prompt.type === 'select' && prompt.options.some(item => item.id === 'device_code')) return 'device_code'
        throw Error('Unsupported sign-in step.')
      },
      notify: event => {
        if (this.login !== controller) return
        if (event.type === 'device_code') {
          this.state = { status: 'pending', code: event.userCode, url: event.verificationUri }
          void this.open(event.verificationUri).catch(() => {})
        }
      },
    }).then(async credential => {
      await this.credentials.modify(providerId, async current => this.login === controller && !controller.signal.aborted ? credential : current)
      if (this.login !== controller) return
      this.state = { status: 'connected', provider: subscriptionConfiguration() }
    }).catch(() => {
      if (this.login === controller) this.state = { status: 'error', message: 'Sign-in did not complete. Please try again.' }
    }).finally(() => { if (this.login === controller) this.login = undefined })
    return { ...this.state }
  }
  async logout() {
    this.login?.abort()
    this.login = undefined
    await this.models.logout(providerId)
    this.state = { status: 'disconnected' }
    return this.state
  }
  async auth(signal?: AbortSignal) {
    const result = await this.models.getAuth(providerId, { signal })
    if (!result) throw Error('Sign in to your ChatGPT subscription in Shun Settings.')
    return result
  }
  async test(modelId: string) {
    const started = Date.now()
    try {
      await this.model(modelId)
      const model = this.models.getModel(providerId, modelId)
      if (!model) throw Error('Choose a model from the subscription model list.')
      const result = await this.models.completeSimple(model, { messages: [{ role: 'user', content: 'Reply with OK.', timestamp: Date.now() }] }, { signal: AbortSignal.timeout(15000), maxTokens: 64 })
      if (result.stopReason === 'error' && result.errorMessage?.includes('not supported')) return { ok: false, latencyMs: Date.now() - started, message: 'This model is not available with your subscription. Choose another model.' }
      if (result.stopReason === 'error' || !result.content.some(block => block.type === 'text' && block.text.trim())) throw Error('The model did not return a reply. Check your subscription and try again.')
      return { ok: true, latencyMs: Date.now() - started, message: 'Model responded successfully' }
    } catch { return { ok: false, latencyMs: Date.now() - started, message: 'Subscription connection failed. Check sign-in, model access and remaining usage.' } }
  }
}

let service: ModelSubscriptionService | undefined
export function configureModelSubscription(value: ModelSubscriptionService) {
  service = value
  registerProviderAdapter('subscription', (provider, settings) => subscriptionRuntimeProvider(provider.id, settings.model, settings.contextWindow, settings.maxTokens))
}
export function modelSubscription() {
  if (!service) throw Error('Use Shun Desktop to connect your ChatGPT subscription.')
  return service
}
export async function subscriptionRuntimeProvider(id: string, modelId: string, contextWindow?: number, maxTokens?: number) {
  const model = await modelSubscription().model(modelId)
  if (!model) throw Error('Choose a model from the subscription model list.')
  return { ...upstream, id, getModels: () => [{ ...model, provider: id, contextWindow: Math.min(model.contextWindow, contextWindow || model.contextWindow), maxTokens: Math.min(model.maxTokens, maxTokens || model.maxTokens) }], auth: { apiKey: { name: 'Subscription', resolve: ({ signal }: { signal: AbortSignal }) => modelSubscription().auth(signal) } } }
}
