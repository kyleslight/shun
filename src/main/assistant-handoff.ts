import type { AgentRequest, Task } from '../shared.ts'

export type HandoffExcerpt = { messageId: string; text: string; attachmentIds?: string[] }

export function assistantHandoff(req: AgentRequest, parent: Task, interpretation: string, sourceMessageIds: string[] = [], includeCurrentMessage = true, excerpts: HandoffExcerpt[] = []) {
  const currentId = req.messageId || req.id
  const selectedExcerpts = excerpts.map(item => ({ ...item, messageId: item.messageId === 'current' ? currentId : item.messageId }))
  if (!includeCurrentMessage && selectedExcerpts.some(item => item.messageId === currentId)) throw Error('Current-message excerpts require includeCurrentMessage=true.')
  sourceMessageIds = [...sourceMessageIds, ...selectedExcerpts.filter(item => item.messageId !== currentId).map(item => item.messageId)]
  const selected = [...new Set(sourceMessageIds)].map(id => {
    const turn = parent.turns.find(turn => turn.id === id && turn.role === 'user')
    if (!turn) throw Error('Original user message not found in this conversation.')
    return turn
  }).sort((a, b) => parent.turns.indexOf(a) - parent.turns.indexOf(b))
  const originals = selected.filter(turn => !includeCurrentMessage || turn.id !== req.messageId).map(turn => ({ id: turn.id, text: turn.content, attachments: turn.attachments || [] }))
  if (includeCurrentMessage) originals.push({ id: req.messageId || req.id, text: req.text, attachments: req.attachments || [] })
  const scoped = originals.map(message => {
    const fragments = selectedExcerpts.filter(item => item.messageId === message.id).sort((a, b) => message.text.indexOf(a.text) - message.text.indexOf(b.text))
    for (const fragment of fragments) if (!fragment.text.trim() || !message.text.includes(fragment.text)) throw Error('Selected excerpt must exactly match the original user message.')
    const chosenAttachments = new Set(fragments.flatMap(item => item.attachmentIds || []))
    for (const id of chosenAttachments) if (!message.attachments.some(item => item.id === id)) throw Error('Selected attachment does not belong to this user message.')
    return { ...message, attachments: fragments.length ? message.attachments.filter(item => chosenAttachments.has(item.id)) : message.attachments, text: fragments.length ? [...new Set(fragments.map(item => item.text))].join('\n\n') : message.text, excerpted: fragments.length > 0 }
  })
  return {
    sourceMessageIds: scoped.map(message => message.id),
    displayText: scoped.length ? scoped.map(message => message.text).join('\n\n') : interpretation,
    text: `Selected user requirements, in order (authoritative within this task; later corrections supersede earlier ones). Excerpted messages contain only the assigned portions; other projects in the source conversation are not part of this task:\n${JSON.stringify(scoped.map(({ id, text, excerpted }) => ({ id, text, excerpted })))}\n\nCoordinator's task brief (interpretation, not a replacement for the user's words):\n${interpretation}`,
    attachmentIds: [...new Set(scoped.flatMap(message => message.attachments.map(item => item.id)))],
  }
}
