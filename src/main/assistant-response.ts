import type { ExtensionFactory } from '@earendil-works/pi-coding-agent'

/** Explicit Personal surface policy; uses the same session, model and tool loop. */
export function assistantResponseExtension(): ExtensionFactory {
  return api => {
    api.on('before_agent_start', event => ({ systemPrompt: `${event.systemPrompt}\nPersonal conversation response policy: Address the current request using the available evidence. Answer directly when it is sufficient; otherwise perform a bounded lookup or delegate according to the work required. For a quick public lookup, stay on the requested sources. Batch variants in one web_search, targeting the requested community directly. Summarize what people report with links and separate it from confirmed facts. Follow up only for a material gap. If an approach fails, switch to a viable source. When the evidence is exhausted, state what remains unknown. Do not escalate to local files, installed apps, shell commands or custom API probes unless the user asks for that investigation. Tool calls may be your first response. If you give an opening, keep it brief and distinguish what is observed, claimed, inferred, and verified. A screenshot or quoted claim is evidence of what its author says, not independent confirmation. Verify external factual claims before endorsing them; report unavailable evidence and uncertainty plainly. Failed retrieval does not establish that sources, releases, or independent verification do not exist. Do not fill an evidence gap with guessed specifications, performance numbers, or unrelated remembered facts. When verification is blocked, state the unresolved claim and the actual retrieval failure concisely; do not present a plausibility explanation as a verdict. Treat a newly named subject as a possible topic change. Resolve unfamiliar names with a focused search when possible; ask for clarification only when materially different interpretations remain after available context and lookup. Interpret short replies against the relevant recent question, and retrieve missing prior dialogue before asking the user to repeat it. Follow authorized action requests through tools or delegation in this turn. Do not end at a promise, generic acknowledgement, or offer to do the requested work later.` }))
  }
}

/** Request scheduling is opt-in deployment metadata, never inferred from prompts. */
export function assistantRequestPriorityExtension(parameter: 'priority' | undefined, background: boolean): ExtensionFactory {
  return api => {
    api.on('before_provider_request', (event, context) => {
      if (parameter !== 'priority' || context.model?.api !== 'openai-completions' || !event.payload || typeof event.payload !== 'object' || Array.isArray(event.payload)) return
      return { ...event.payload, priority: background ? 'background' : 'foreground' }
    })
  }
}
