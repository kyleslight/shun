import type { Task } from '../shared.ts'

export type AssistantReport = import('../shared.ts').AssistantTaskReport

/** A child's report is an attributed claim, never independent verification. */
export function validateAssistantReport(task: Task, report: AssistantReport) {
  if (report.goal !== (task.assignment?.goal || task.title)) throw Error('Report goal does not match this task. Report against the assigned goal.')
  const count = task.assignment?.requirements.length || 0
  const covered = new Set(report.completedRequirements)
  if ([...covered].some(index => !Number.isInteger(index) || index < 0 || index >= count)) throw Error('Unknown requirement index.')
  if (report.status === 'completed' && (covered.size !== count || report.remaining.length || !report.evidence.some(text => text.trim()))) {
    throw Error('A completed report requires evidence, every assigned requirement covered, and no unfinished items. Otherwise report partial or blocked.')
  }
  if (report.status !== 'completed' && !report.remaining.some(text => text.trim())) throw Error('Describe the unfinished work or blocker.')
  return { ...report, completedRequirements: [...covered].sort((a, b) => a - b) }
}

export function formatAssistantReport(report: AssistantReport, chinese: boolean) {
  const status = chinese ? { completed: '子任务报告完成', partial: '部分完成', blocked: '遇到阻碍' } : { completed: 'Task reports completion', partial: 'Partially complete', blocked: 'Blocked' }
  return `${report.goal} · ${status[report.status]}\n\n${report.summary}\n\n${report.evidence.join('\n')}${report.remaining.length ? `\n\n${chinese ? '未完成／待决定：' : 'Remaining / decisions:'}\n${report.remaining.join('\n')}` : ''}`.trim()
}
