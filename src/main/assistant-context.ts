import { estimateContextBreakdown } from './agent-runtime.ts'
import type { AgentRequest } from '../shared.ts'

/** Keep the working set small without misrepresenting the deployment's physical
 * window: provider adapters need the latter to reserve room for a real answer.
 * The session service remains responsible for compaction and transcript storage.
 */
export function assistantContextPolicy(request: AgentRequest, purpose?: string, child = false) {
  if (purpose !== 'assistant' && !child) return { request, compactionSettings: undefined, workingSetTokens: undefined }
  const physicalWindow = request.settings.contextWindow
  const personal = purpose === 'assistant'
  const workingSetTokens = Math.min(physicalWindow, personal ? 24_576 : 65_536)
  const headroom = Math.min(8_192, Math.floor(workingSetTokens / 8))
  return {
    request,
    workingSetTokens,
    compactionSettings: {
      reserveTokens: physicalWindow - workingSetTokens + headroom,
      keepRecentTokens: Math.min(personal ? 8_192 : 12_288, Math.floor(physicalWindow / 4), Math.floor(workingSetTokens / (personal ? 2 : 4))),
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
      if (event.preparation.settings) event.preparation.settings = { ...event.preparation.settings, reserveTokens: Math.min(event.preparation.settings.reserveTokens, deferThreshold ? 4096 : 8192) }
      if (event.reason === 'manual' || event.willRetry) return
      if (completedAnswer) return { cancel: true }
      // A queued next message must not pay for a soft working-set threshold.
      // Deferral must remain bounded even when idle maintenance is starved.
      // The personal burst ceiling is 32K of dynamic context; child sessions retain their own budget.
      const reserve = Math.max(8192, request.settings.maxTokens || 0) + 8192 + request.text.length
      const workingSet = assistantContextPolicy(request, deferThreshold ? 'assistant' : undefined, !deferThreshold).workingSetTokens!
      const active = new Set(api.getActiveTools?.() || [])
      const breakdown = deferThreshold ? estimateContextBreakdown(Number.MAX_SAFE_INTEGER, context?.getSystemPrompt?.() || '',
        (api.getAllTools?.() || []).filter(tool => active.has(tool.name))) : undefined
      const fixedTokens = breakdown ? breakdown.systemTokens + breakdown.toolTokens + breakdown.mcpTokens : 0
      const deferralLimit = Math.min(request.settings.contextWindow - reserve, fixedTokens + (deferThreshold ? 32_768 : workingSet * 2))
      if ((deferThreshold || !started) && event.reason === 'threshold' && event.preparation.tokensBefore < deferralLimit) return { cancel: true }
    })
  }
}
