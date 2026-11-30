import { readFile, mkdir, writeFile, rename } from 'node:fs/promises'
import { dirname } from 'node:path'
import type { Model } from '@earendil-works/pi-ai'

// This version describes the catalog wire contract, not the Shun release.
const catalogUrl = 'https://chatgpt.com/backend-api/codex/models?client_version=0.171.0'
export function subscriptionAccount(token: string): string {
  try {
    const claims = JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString())
    const id = claims['https://api.openai.com/auth']?.chatgpt_account_id
    if (typeof id === 'string' && id) return id
  } catch {}
  throw Error('Sign in again to refresh subscription models.')
}
export function parseSubscriptionModels(payload: unknown, template: Model<any>): Model<any>[] {
  const rows = (payload as { models?: unknown[] })?.models
  if (!Array.isArray(rows)) throw Error('The subscription model list could not be read.')
  const seen = new Set<string>()
  const models = rows.filter((row: any) => row && typeof row.slug === 'string' && row.visibility === 'list' && row.supported_in_api !== false)
    .sort((a: any, b: any) => (a.priority ?? 999) - (b.priority ?? 999))
    .flatMap((row: any) => {
      if (seen.has(row.slug) || !Number.isFinite(row.context_window) || row.context_window <= 0) return []
      seen.add(row.slug)
      return [{ ...template, id: row.slug, name: typeof row.display_name === 'string' ? row.display_name : row.slug,
        contextWindow: row.context_window, maxTokens: Math.min(row.context_window, Number.isFinite(row.max_output_tokens) && row.max_output_tokens > 0 ? row.max_output_tokens : template.maxTokens),
        reasoning: Array.isArray(row.supported_reasoning_levels) && row.supported_reasoning_levels.length > 0,
        input: row.input_modalities?.includes('image') ? ['text', 'image'] : ['text'] } as Model<any>]
    })
  if (!models.length) throw Error('No subscription models are available. The previous list has been kept.')
  return models
}
export class SubscriptionCatalog {
  private held?: { account: string; fetchedAt: number; payload: unknown }
  private loaded = false
  private pending?: Promise<Model<any>[]>
  private retryAfter = 0
  private options: { template: Model<any>; fetcher?: typeof fetch; cacheFile?: string; now?: () => number }
  constructor(options: { template: Model<any>; fetcher?: typeof fetch; cacheFile?: string; now?: () => number }) { this.options = options }
  async models(token: string, force = false): Promise<Model<any>[]> {
    const account = subscriptionAccount(token), now = (this.options.now || Date.now)()
    if (!this.loaded) {
      this.loaded = true
      if (this.options.cacheFile) try { const saved = JSON.parse(await readFile(this.options.cacheFile, 'utf8')); parseSubscriptionModels(saved.payload, this.options.template); this.held = saved } catch {}
    }
    const previous = this.held?.account === account ? this.held : undefined
    if (!force && previous && now - previous.fetchedAt < 3600000) return parseSubscriptionModels(previous.payload, this.options.template)
    if (this.pending) return this.pending.then(() => this.models(token, force && this.held?.account !== account))
    if (!force && now < this.retryAfter) {
      if (previous) return parseSubscriptionModels(previous.payload, this.options.template)
      throw Error('Subscription models could not be refreshed. Try again shortly.')
    }
    this.pending = (async () => {
      try {
        const response = await (this.options.fetcher || fetch)(catalogUrl, { headers: { Authorization: `Bearer ${token}`, 'ChatGPT-Account-Id': account, Accept: 'application/json' }, signal: AbortSignal.timeout(15000) })
        if (!response.ok) throw Error('Subscription models could not be refreshed. Check your connection and sign-in.')
        const payload = await response.json(), models = parseSubscriptionModels(payload, this.options.template)
        this.held = { account, fetchedAt: now, payload }
        this.retryAfter = 0
        if (this.options.cacheFile) {
          const path = this.options.cacheFile
          await mkdir(dirname(path), { recursive: true })
          await writeFile(`${path}.tmp`, JSON.stringify(this.held), { mode: 0o600 })
          await rename(`${path}.tmp`, path)
        }
        return models
      } catch (error) {
        this.retryAfter = now + 60000
        if (!force && previous) return parseSubscriptionModels(previous.payload, this.options.template)
        throw error
      } finally { this.pending = undefined }
    })()
    return this.pending
  }
}
