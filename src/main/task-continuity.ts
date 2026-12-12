import { listProviderModelRefs } from './provider-connection.ts'
import type { ExtensionFactory } from '@earendil-works/pi-coding-agent'
import type { Settings } from '../shared.ts'
import { withReasoningBudget } from './provider-reasoning.ts'

type Discovery = typeof listProviderModelRefs

/** Product session policy. Recovery remains inside the native session's queue. */
export function taskContinuityExtension(settings: Settings, discover: Discovery = listProviderModelRefs): ExtensionFactory {
  const provider = settings.providers.find(p => p.id === settings.providerId)
  const model = provider?.models?.find(m => m.id === settings.model)
  return api => {
    let attempted = false
    let recovering = false
    let sequence = 0
    let appliedBudget: number | undefined
    let capability: Promise<'thinking_budget' | undefined> | undefined
    api.on('before_provider_request', async event => {
      appliedBudget = undefined
      if (!provider || provider.authMode || (provider.api && provider.api !== 'openai-completions') || model?.reasoning === false) return
      if (!recovering && model?.reasoning !== true) return
      // Resolve once per run, before spending a generation. A transient discovery
      // failure is recorded and may be retried; it must not silently disable recovery.
      let discovery: 'supported' | 'unsupported' | 'failed' = 'unsupported'
      let parameter: 'thinking_budget' | undefined
      try {
        capability ??= discover(provider.endpoint, provider.apiKey, provider.api, fetch, { timeoutMs: 5000 })
          .then(refs => refs.find(m => m.id === settings.model)?.reasoningBudgetParameter)
        parameter = await capability
        discovery = parameter ? 'supported' : 'unsupported'
      } catch { capability = undefined; discovery = 'failed' }
      const payload = event.payload as Record<string, unknown>
      const ceiling = Number(payload?.max_tokens ?? payload?.max_completion_tokens ?? settings.maxTokens)
      let result: unknown = payload
      if (parameter && Number.isFinite(ceiling) && ceiling >= 2048) {
        // Preserve almost all ordinary reasoning capacity, but leave space for an
        // answer or tool call. Only an exhausted generation gets a tighter retry.
        const reserve = recovering ? Math.floor(ceiling / 2) : Math.min(2048, Math.floor(ceiling / 8))
        result = withReasoningBudget(payload, parameter, ceiling - reserve)
        appliedBudget = (result as Record<string, number>)[parameter]
      }
      api.appendEntry('shun:response-budget:v1', {
        request: ++sequence, stage: 'request', recovery: recovering, discovery,
        outputLimit: Number.isFinite(ceiling) ? ceiling : undefined, thinkingBudget: appliedBudget,
      })
      return result
    })
    api.on('message_end', event => {
      if (!sequence || event.message.role !== 'assistant') return
      const message = event.message
      const reasoningTokens = message.usage.reasoning
      api.appendEntry('shun:response-budget:v1', {
        request: sequence, stage: 'response', stopReason: message.stopReason,
        outputTokens: message.usage.output, reasoningTokens, thinkingBudget: appliedBudget,
        // Some endpoints count their forced closing marker as one reasoning token.
        ...(appliedBudget !== undefined && reasoningTokens !== undefined
          ? { budgetHonored: reasoningTokens <= appliedBudget + 8 } : {}),
      })
    })
    api.on('turn_end', event => {
      const message = event.message
      if (recovering) { recovering = false; return }
      if (attempted || message.role !== 'assistant' || message.stopReason !== 'length') return
      if (!message.content.some(b => b.type === 'thinking') || message.content.some(b => b.type === 'text' && b.text.trim() || b.type === 'toolCall')) return
      attempted = recovering = true
      api.sendUserMessage('[Shun recovery notice — not a new user request] The preceding generation exhausted its output budget before producing an answer or action. Continue the existing task from the evidence already gathered. Produce the next concrete action, a supported answer, or a concise unresolved blocker. Do not restart the investigation or repeat completed actions. This is a single recovery attempt.', { deliverAs: 'steer' })
    })
  }
}

/** Leave headroom for a large tool result and output; retain recent detail in the native summary. */
export function taskCompactionSettings(settings: Pick<Settings, 'contextWindow' | 'maxTokens'>) {
  const window = settings.contextWindow
  const reserveTokens = Math.min(Math.floor(window / 2), Math.max(16384, settings.maxTokens, Math.floor(window / 4)))
  return { reserveTokens, keepRecentTokens: Math.max(1024, Math.min(65536, Math.floor((window - reserveTokens) / 4))) }
}
