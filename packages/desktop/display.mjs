import { hostTaskLink } from '../../src/task-link.ts'
import { Marked } from 'marked'
import { normalizeMarkdown, compactCount, contextMeterValues } from '../../src/conversation-display.ts'
import { conversationModels } from '../../src/conversation-display.ts'

const parser = new Marked({ breaks: true, gfm: true })

function inline(tokens, style = {}) {
  return tokens.flatMap(t => {
    if (t.type === 'html') return /^<br\s*\/?>$/i.test(t.raw) ? [{ text: '\n' }] : []
    if (t.type === 'br') return [{ text: '\n' }]
    if (t.tokens) {
      const next = { ...style }
      if (['strong','em','del'].includes(t.type)) next[t.type] = true
      if (t.type === 'link' && /^https?:\/\//i.test(t.href)) next.href = t.href
      if (t.type === 'link') {
        const task = hostTaskLink(t.href)
        if (task) next.href = 'shun://task/' + task.taskId
      }
      return inline(t.tokens, next)
    }
    return [{ ...style, text: t.text ?? t.raw, ...(t.type === 'codespan' ? { code: true } : {}) }]
  })
}

function blocks(tokens, level=0) {
  return tokens.flatMap(t => {
    switch (t.type) {
      case 'space': case 'def': return []
      case 'code': return [{ kind:'code', text:t.text, lang:t.lang }]
      case 'hr': return [{kind:'hr'}]
      case 'blockquote': return [{kind:'quote', children:blocks(t.tokens,level)}]
      case 'table': return [{kind:'table', align:t.align, rows:[t.header,...t.rows].map(row => row.map(c => inline(c.tokens)))}]
      case 'list': return [{kind:'list', level, items:t.items.map((item,i) => ({
        label:item.task ? (item.checked ? '☑' : '☐') : t.ordered ? (t.start+i)+'.' : '•',
        children:blocks(item.tokens,level+1),
      }))}]
      default: return [{kind:t.type, depth:t.depth, spans:inline(t.tokens ?? [t])}]
    }
  })
}

export function markdown(text) {
  if (!text || !/[\n#*_~`<>|\[\\]|https?:|^[-+>] |^\d+[.)] /.test(text)) return
  try { return blocks(parser.lexer(normalizeMarkdown(text))) } catch { return undefined }
}

export function meter(config, task, usage) {
  const {selectedModelDefinition: def, provider} = conversationModels(config, task)
  const window = def?.contextWindow || config.contextWindow || provider?.contextWindow || 32768
  const output = def?.maxOutputTokens || config.maxTokens || 8192
  const {used,budget,percent,remaining} = contextMeterValues(usage,window,output)
  const b = usage?.breakdown
  const rows = [['System prompt',b?.systemTokens],['Tools',b?.toolTokens]]
  if (b?.mcpTokens) rows.push(['MCP bridge',b.mcpTokens])
  rows.push(['Conversation',b?.conversationTokens])
  return {used:compactCount(used),budget:compactCount(budget),percent,exact:!!usage?.exactTokens,
    remaining:compactCount(remaining),window:compactCount(window),output:compactCount(output),pending:!b,
    rows:rows.map(([label,n])=>[label,n==null?'—':compactCount(n)])}
}

import { groupedTimeline, settledToolForDisplay, actionGroupCopy, isRecoveredBrowserConnectionFailure } from '../../src/renderer/src/activity-display.ts'
import { hostToolLabel } from '../../src/host/protocol.ts'
import { turnTools } from '../../src/conversation-display.ts'

const singleLine = value => String(value ?? '').replace(/\s+/gu, ' ').trim().slice(0, 320)
const prose = text => markdown(text) ?? [{kind:'paragraph', spans:[{text}]}]

export function activityBlocks(turn, workspace, running) {
  const timeline = turn.timeline?.length ? turn.timeline : null
  const tools = timeline ? [] : turnTools(turn)
  if (!timeline && !tools.length) return markdown(turn.content)
  const groups = groupedTimeline(timeline ?? tools.map(tool => ({type:'tool',tool})))
  const lastText = groups.findLastIndex(entry => entry.type==='text' && entry.text.trim())
  const result = groups.flatMap((entry,i) => {
    if (entry.type === 'text') return prose(entry.text)
    if (entry.type !== 'tool-group') return prose(entry.context?.message || 'Context compacted')
    const live = running && i > lastText && (timeline || !turn.content)
    const settled = entry.tools.map(tool => settledToolForDisplay(tool, live))
    const visible = settled.filter(tool => !isRecoveredBrowserConnectionFailure(tool, settled))
    if (!visible.length) return []
    const copy = actionGroupCopy(visible, entry.kind, 'en', workspace)
    const zh = actionGroupCopy(visible, entry.kind, 'zh', workspace)
    const attachments = [...new Map(visible.flatMap(tool => tool.attachments ?? []).map(a => [a.id,a])).values()]
    return [{kind:'activity', attachments, titleZh:singleLine(zh.title), detailZh:singleLine(zh.detail), category:entry.kind, title:singleLine(copy.title), detail:singleLine(copy.detail),
      tools:visible.map(tool => ({id:tool.id,label:singleLine(hostToolLabel(tool)),state:tool.state}))}]
  })
  if (lastText < 0 && turn.content) result.push(...prose(turn.content))
  return result
}
