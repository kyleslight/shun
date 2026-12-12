import type { ExtensionFactory } from '@earendil-works/pi-coding-agent'
import { projectWebEvidence } from './web-context.ts'

const answerScope = `For an ordinary factual lookup or brief comparison:
- When the answer depends on external facts, first retrieve evidence for the complete requested outcome. Analyze the answer after retrieval. Do not substitute remembered specifications or estimates for missing evidence.
- Scale the answer to the question, with supporting source links and all essential conditions and uncertainty. Answer only the question asked; omit related prices, history, specifications, recommendations, tables and recaps.
- Plan the smallest complete evidence check. Start a comparison with one focused search containing both exact names and versions together. Prefer a shared measurement over separate product descriptions. Read supplied or already discovered source URLs directly.
- Successful pages in web_search are already fetched evidence. Use them when they answer the question. Retrieve again only for a specific missing fact or contradiction that could change the answer; do not add dimensions to the comparison or reopen a source merely to validate its citation.
- Name the measurement supporting a comparison and distinguish independent tests from vendor reports or aggregations. Size, positioning and release date do not establish superiority. Close scores alone do not establish statistical equivalence; do not invent error bars or a historical first from a current ranking. If comparable evidence is absent, state what the checked sources support and what remains undecided.
- Earlier assistant summaries are not verified sources. When original web text is archived, use web_history_read to check a needed detail or condition that is absent from retained fetched evidence.
- Preserve exact entities, versions, units and conditions. Free does not mean unlimited. An unspecified cap stays unspecified. Distinguish measured conditions from general limits and recommendations. Failed access or an old pending status does not establish current absence. Report bounded uncertainty instead of searching for universal proof.
Select fact_lookup for this scope; reserve deep_research for a requested detailed investigation or comprehensive report. Keep all required evidence checks even when the final answer is short.`

/** Evidence projection only; lookup depth never lowers configured reasoning. */
export function createLookupDeliveryExtension(options: { enabled: boolean }): ExtensionFactory {
  return api => {
    let active = false, firstUser = true
    api.on('before_agent_start', event => {
      active = options.enabled
      firstUser = true
      if (active) return { systemPrompt: `${event.systemPrompt}\n\n${answerScope}` }
    })
    api.on('message_start', event => {
      if (!active || event.message.role !== 'user') return
      if (firstUser) { firstUser = false; return }
      active = false
    })
    api.on('context', event => {
      if (!active) return
      const projected = projectWebEvidence(event.messages)
      return projected.some((message, index) => message !== event.messages[index]) ? { messages: projected } : undefined
    })
    api.on('agent_end', () => { active = false })
  }
}
