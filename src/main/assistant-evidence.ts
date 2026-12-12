import type { AgentMessage } from '@earendil-works/pi-agent-core'
import type { ExtensionFactory } from '@earendil-works/pi-coding-agent'
import { Type } from 'typebox'

const pageCharacters = 12000
const historicalCharacters = 12000
/** Bound replay cost, retaining the original result in the session for exact paging. */
export function projectAssistantEvidence(messages: AgentMessage[]): AgentMessage[] {
  const latestUser = messages.findLastIndex(message => message.role === 'user')
  return messages.map((message, index) => {
    // Keep all evidence for the current request, including earlier tool batches.
    // Capacity is managed by native token-based compaction, not text clipping.
    if (message.role !== 'toolResult' || (latestUser >= 0 && index > latestUser)) return message
    const allowance = historicalCharacters
    let remaining = allowance
    const content = message.content.map((block, blockIndex) => {
      if (block.type !== 'text') return block
      if (block.text.length <= remaining) { remaining -= block.text.length; return block }
      const allowance = remaining
      remaining = 0
      return { ...block, text: `${block.text.slice(0, Math.floor(allowance * 0.7))}\n[Result excerpt; ${block.text.length} characters in original. Read omitted text with history_read_result using toolCallId=${JSON.stringify(message.toolCallId)}, blockIndex=${blockIndex}, offset=${Math.floor(allowance * 0.7)}. Do not infer omitted evidence.]\n${Math.floor(allowance * 0.3) > 0 ? block.text.slice(-Math.floor(allowance * 0.3)) : ''}` }
    })
    return content.every((block, index) => block === message.content[index]) ? message : { ...message, content }
  })
}

export const assistantEvidenceExtension: ExtensionFactory = api => {
  api.registerTool({
    name: 'history_read_result', label: 'Read original result',
    description: 'Read an exact page of a tool result abbreviated in this conversation. Use its toolCallId, blockIndex and nextOffset. Original results remain stored; read omitted details before drawing conclusions that depend on them.',
    parameters: Type.Object({ toolCallId: Type.String(), blockIndex: Type.Optional(Type.Integer({ minimum: 0 })), offset: Type.Optional(Type.Integer({ minimum: 0 })) }),
    async execute(_id, args, _signal, _update, context) {
      const entry = context.sessionManager.getBranch().find(entry => entry.type === 'message' && entry.message.role === 'toolResult' && entry.message.toolCallId === args.toolCallId)
      const message = entry?.type === 'message' && entry.message.role === 'toolResult' ? entry.message : undefined
      const block = message?.content[args.blockIndex || 0]
      if (!block || block.type !== 'text') throw Error('Original text result not found in this conversation.')
      const offset = args.offset || 0
      return { content: [{ type: 'text', text: JSON.stringify({ toolCallId: args.toolCallId, blockIndex: args.blockIndex || 0, offset, characters: block.text.length, text: block.text.slice(offset, offset + pageCharacters), ...(offset + pageCharacters < block.text.length ? { nextOffset: offset + pageCharacters } : {}) }) }], details: undefined }
    },
  })
  api.on('context', event => ({ messages: projectAssistantEvidence(event.messages) }))
}
