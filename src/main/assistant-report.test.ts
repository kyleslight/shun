import assert from 'node:assert/strict'
import test from 'node:test'
import { validateAssistantReport, formatAssistantReport, type AssistantReport } from './assistant-report.ts'
import type { Task } from '../shared.ts'
const task = { title: 'MCP', assignment: { goal: 'Build MCP and authorization', requirements: ['MCP tools', 'Login authorization'] } } as Task
const report: AssistantReport = { goal: task.assignment!.goal, status: 'completed', summary: 'Implemented both', evidence: ['tests: 12 passed; docs/mcp.md'], remaining: [], completedRequirements: [0, 1] }

test('a benchmark for a different goal cannot be recorded as the MCP result', () => {
  assert.throws(() => validateAssistantReport(task, { ...report, goal: 'Compare Electron and GPUI' }), /goal does not match/)
  assert.throws(() => validateAssistantReport(task, { ...report, completedRequirements: [0] }), /every assigned requirement/)
  assert.throws(() => validateAssistantReport(task, { ...report, evidence: [] }), /requires evidence/)
  assert.throws(() => validateAssistantReport(task, { ...report, remaining: ['Authorization unimplemented'] }), /unfinished/)
  assert.throws(() => validateAssistantReport(task, { ...report, completedRequirements: [2] }), /Unknown requirement/)
})
test('partial work stays explicit and reported completion is attributed, not independently verified', () => {
  const partial = validateAssistantReport(task, { ...report, status: 'partial', completedRequirements: [0], remaining: ['Authorization unimplemented'] })
  assert.match(formatAssistantReport(partial, true), /部分完成/)
  assert.match(formatAssistantReport(partial, true), /Authorization unimplemented/)
  assert.match(formatAssistantReport(validateAssistantReport(task, report), false), /Task reports completion/)
  assert.throws(() => validateAssistantReport(task, { ...report, status: 'blocked' }), /unfinished work or blocker/)
})
