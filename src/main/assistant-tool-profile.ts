import type { DeferredTool } from './agent-runtime.ts'
import type { ToolDefinition } from '@earendil-works/pi-coding-agent'

const directTools = new Set([
  'memory_search', 'memory_update', 'topic_read', 'topic_update', 'history_search',
  'assistant_task_start', 'assistant_task_continue', 'assistant_task_read',
  'web_search', 'web_read', 'web_history_read', 'research_fanout',
])

/** The personal surface is explicit product configuration, independent of message content.
 * Other installed capabilities stay registered and discoverable, including after disclosure. */
export function assistantToolProfile(tools: ToolDefinition[], deferred: DeferredTool[]) {
  const existing = new Map(deferred.map(item => [item.tool.name, item]))
  return {
    tools,
    deferred: tools.filter(tool => !directTools.has(tool.name)).map(tool => existing.get(tool.name)
      || { ownerId: 'shun-product', ownerName: 'Shun', tool }),
  }
}
