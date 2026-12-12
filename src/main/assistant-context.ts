import type { AgentRequest } from '../shared.ts'

export const ASSISTANT_WORKING_SET_TOKENS = 65_536

/** Keep the working set small without misrepresenting the deployment's physical
 * window: provider adapters need the latter to reserve room for a real answer.
 * The session service remains responsible for compaction and transcript storage.
 */
export function assistantContextPolicy(request: AgentRequest, purpose?: string, child = false) {
  if (purpose !== 'assistant') return { request, compactionSettings: undefined, workingSetTokens: undefined }
  const physicalWindow = request.settings.contextWindow
  const workingSetTokens = Math.min(physicalWindow, ASSISTANT_WORKING_SET_TOKENS)
  // The working set is an idle-maintenance target, not a model capacity.
  // Reserve actual response space; fixed prompt/tool overhead may itself exceed
  // the soft target and cannot be reduced by summarizing conversation history.
  const headroom = Math.min(Math.floor(physicalWindow / 2), Math.max(4096, request.settings.maxTokens || 8192) + 4096)
  return {
    request,
    workingSetTokens,
    compactionSettings: {
      reserveTokens: headroom,
      keepRecentTokens: Math.min(24_576, Math.floor(physicalWindow / 4), Math.floor(workingSetTokens * 3 / 8)),
    },
  }
}

/** Keep successful answers out of foreground maintenance. Capacity recovery is
 * still owned by the session service; this hook only defers optional work. */
export function assistantForegroundContextExtension(request: AgentRequest, deferThreshold = true, signal?: AbortSignal): import('@earendil-works/pi-coding-agent').ExtensionFactory {
  return api => {
    let completedAnswer = false
    let started = false
    api.on('agent_start', () => { started = true })
    api.on('agent_end', event => {
      const last = [...event.messages].reverse().find(message => message.role === 'assistant')
      completedAnswer = last?.role === 'assistant' && last.stopReason === 'stop'
    })
    api.on('session_before_compact', (event, context) => {
      // Cancellation may arrive before post-run maintenance has started.
      if (signal?.aborted) return { cancel: true }
      // Selection of retained entries is already complete. Bound only the
      // summarizer output budget, not the physical-window trigger or transcript.
      if (event.preparation.settings) event.preparation.settings = { ...event.preparation.settings, reserveTokens: Math.min(event.preparation.settings.reserveTokens, 8192) }
      if (event.reason === 'manual' || event.willRetry) return
      if (completedAnswer) return { cancel: true }
      // Only physical capacity can block foreground input. Optional working-set
      // maintenance is scheduled separately after the conversation becomes idle.
      const policy = assistantContextPolicy(request, 'assistant')
      const deferralLimit = request.settings.contextWindow - policy.compactionSettings!.reserveTokens
      if ((deferThreshold || !started) && event.reason === 'threshold' && event.preparation.tokensBefore < deferralLimit) return { cancel: true }
    })
  }
}
