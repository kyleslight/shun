import assert from 'node:assert/strict'
import test from 'node:test'
import { assistantToolProfile } from './assistant-tool-profile.ts'
import type { ToolDefinition } from '@earendil-works/pi-coding-agent'

test('personal tools keep direct lookup and delegation while preserving discoverable capabilities', () => {
  const names = ['memory_search', 'memory_update', 'topic_read', 'topic_update', 'history_search', 'web_search', 'web_read', 'web_history_read', 'assistant_task_start', 'assistant_task_continue', 'assistant_task_read', 'research_fanout', 'browser_click', 'schedule_create', 'plugin_action']
  const tools = names.map(name => ({ name, description: name })) as ToolDefinition[]
  const plugin = { ownerId: 'installed-package', ownerName: 'Installed package', tool: tools.at(-1)! }
  const profile = assistantToolProfile(tools, [plugin, { ...plugin, tool: tools[4] }])
  assert.equal(profile.tools, tools)
  assert.deepEqual(profile.deferred.map(item => item.tool.name), ['browser_click', 'schedule_create', 'plugin_action'])
  assert.equal(profile.deferred.at(-1), plugin)
  assert.equal(profile.deferred[0].tool, tools[12])
})
