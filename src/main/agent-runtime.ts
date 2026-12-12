import { SessionInputReceipts } from './session-input.ts'
import type { SessionInputControl } from './session-input.ts'
import { configuredProviderAdapter } from './provider-adapters.ts'
import { mkdir, readdir, rm, stat } from 'node:fs/promises'
import { join } from 'node:path'
import {
  CONFIG_DIR_NAME,
  createAgentSession,
  DefaultResourceLoader,
  defineTool,
  loadSkills,
  ModelRuntime,
  SessionManager,
  SettingsManager,
  type Skill,
  type AgentSession,
  type AgentSessionEvent,
  type ToolDefinition,
  type ExtensionFactory,
} from '@earendil-works/pi-coding-agent'
import type { AgentMessage, BeforeToolCallContext, ThinkingLevel } from '@earendil-works/pi-agent-core'
import type { AssistantMessage, ImageContent, Model, Usage } from '@earendil-works/pi-ai'
import { Type } from 'typebox'
import { contextAfterCompaction, normalizeProviderConnection, type AgentCompaction, type AgentEvent, type AgentRequest, type AttachmentRef, type ContextBreakdown, type ContextUsage, type ToolEvent } from '../shared.ts'
import type { OutcomePolicy } from './outcome-policy.ts'
import { capabilityPrompt, executionStrategyPrompt, productSystemPrompt, researchExplorerPrompt } from './capabilities.ts'
import { explorerReadGate } from './web-research-policy.ts'
import { externalizeSessionFile } from './session-images.ts'
import { pruneSessionFile, restoreArchivedEntries } from './session-prune.ts'
import type { AttachmentStore } from './attachments.ts'
import { readFanoutProgress } from './research-fanout.ts'
import { skillEnabled } from './skill-manager.ts'
import { stableContextExtension } from './provider-context.ts'
import { deploymentReasoningProvider } from './provider-reasoning.ts'

export type AgentRunOptions = {
  onInputReady?: (control: SessionInputControl) => void
  compactionSettings?: { reserveTokens: number; keepRecentTokens: number }
  agentDir: string
  sessionDir: string
  cwd?: string
  customTools?: ToolDefinition[]
  deferredTools?: DeferredTool[]
  additionalSkills?: Skill[]
  extensions?: ExtensionFactory[]
  enableSkillSearch?: boolean
  inlineSkillLimit?: number
  activeTools: string[]
  initialImages?: ImageContent[]
  materializeToolResultImages?: (result: ToolResultImages) => Promise<AttachmentRef[]>
  enableExtensionTools?: boolean
  extensionToolNames?: string[]
  resolveProjectTrust?: () => Promise<boolean>
  beforeToolCall?: (context: BeforeToolCallContext, signal?: AbortSignal) => Promise<{ block?: boolean; reason?: string; terminate?: boolean } | undefined>
  outcomePolicy?: OutcomePolicy
  branchFrom?: { entryId: string | null }
  beforePrompt?: (context: { parentEntryId: string | null }) => Promise<void>
  /** Where a transcript's images live, so the session store holds references rather than pixels. */
  sessionImages?: SessionImages
}

export type SessionImages = { taskId: string; store: AttachmentStore }

export type DeferredTool = {
  ownerId: string
  ownerName: string
  tool: ToolDefinition
}

export type ToolResultImages = {
  toolCallId: string
  toolName: string
  images: Array<{ mimeType: string; data: string }>
}

type SearchableTool = {
  ownerId: string
  ownerName: string
  name: string
  description: string
}

const TOOL_SEARCH_NAME = 'plugin_tool_search'
const SKILL_SEARCH_NAME = 'skill_search'
const MAX_INLINE_SKILLS = 8
const builtInToolNames = new Set(['read', 'bash', 'edit', 'write', 'grep', 'find', 'ls'])

const zeroUsage: Usage = {
  input: 0,
  output: 0,
  cacheRead: 0,
  cacheWrite: 0,
  totalTokens: 0,
  cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 },
}

export async function runAgentSession(
  req: AgentRequest,
  signal: AbortSignal,
  emitRaw: (event: AgentEvent) => void,
  options: AgentRunOptions,
) {
  const emit = coalesceStreamedText(emitRaw)
  await mkdir(options.agentDir, { recursive: true })
  await mkdir(options.sessionDir, { recursive: true })
  const cwd = options.cwd || req.settings.workspace || process.cwd()
  const modelRuntime = await createModelRuntime(req)
  const model = modelRuntime.getModel(providerId(req), req.settings.model)
  if (!model) throw Error(`Model ${req.settings.model} is unavailable.`)
  const sessionManager = await openSessionManager(req.taskId || req.id, cwd, options.sessionDir, options.sessionImages, options.branchFrom)
  if (options.branchFrom) {
    if (options.branchFrom.entryId) sessionManager.branch(options.branchFrom.entryId)
    else sessionManager.resetLeaf()
  } else {
    branchPastCrossModelThinkingAbort(sessionManager, model)
  }
  seedLegacyHistory(sessionManager, req, model)
  await options.beforePrompt?.({ parentEntryId: sessionManager.getLeafId() })
  const thinkingLevel = agentThinkingLevel(model, req.settings.reasoningEffort)
  ensurePersistedRuntimeSelection(sessionManager, model, thinkingLevel)
  const settingsManager = SettingsManager.create(cwd, options.agentDir)
  let sessionRef: AgentSession | undefined
  let searchableSkills: Skill[] = []
  const selectedSkillIds = req.capabilities?.skillIds ? new Set(req.capabilities.skillIds.map(id => id.toLowerCase())) : undefined
  const selectedSkill = (name: string) => !selectedSkillIds || selectedSkillIds.has(name.toLowerCase()) || selectedSkillIds.has(`skill:${name.toLowerCase()}`)
  // Which Skills this task may use is one rule, applied to both views of the same
  // data: the list the prompt carries and the catalog skill_search reads.
  const selectSkills = (base: Skill[]): Skill[] => {
    const skills = base.filter(skill => skillEnabled(req.settings, skill.name) && selectedSkill(skill.name))
    const names = new Set(skills.map(skill => skill.name))
    for (const skill of options.additionalSkills || []) if (selectedSkill(skill.name) && !names.has(skill.name)) {
      skills.push(skill)
      names.add(skill.name)
    }
    return skills
  }
  // A Skill is data on disk, not a value a run captures when it starts. A Skill
  // written while this run is working has to be findable in this same run, so the
  // search catalog re-reads the Skill roots when it is asked instead of replaying
  // the set the run began with. The project's own root is part of the project, so it
  // is read only when this run already trusted the project for that scope.
  const liveSearchableSkills = (): Skill[] => {
    const roots = [join(options.agentDir, 'skills')]
    if (settingsManager.isProjectTrusted()) roots.push(join(cwd, CONFIG_DIR_NAME, 'skills'))
    const merged = new Map(searchableSkills.map(skill => [skill.name, skill]))
    for (const skill of loadSkills({ cwd, agentDir: options.agentDir, skillPaths: roots, includeDefaults: false }).skills) {
      const known = merged.get(skill.name)
      // The same file, re-read, replaces the run's copy of it. A name that belongs to
      // a different file keeps the resolution this run already made.
      if (!known || known.filePath === skill.filePath) merged.set(skill.name, skill)
    }
    return selectSkills([...merged.values()]).filter(skill => !skill.disableModelInvocation)
  }
  const deferredTools = options.deferredTools || []
  const previouslyDisclosedToolNames = new Set(sessionManager.getBranch().flatMap(entry =>
    entry.type === 'message' && entry.message.role === 'toolResult'
      ? entry.message.addedToolNames || []
      : [],
  ))
  const customToolNames = new Set(options.customTools?.map(tool => tool.name) || [])
  const searchableTools = (session: AgentSession): SearchableTool[] => {
    const product = deferredTools.map(item => ({
      ownerId: item.ownerId,
      ownerName: item.ownerName,
      name: item.tool.name,
      description: item.tool.description,
    }))
    const deferredNames = new Set(product.map(tool => tool.name))
    const direct = (options.customTools || [])
      .filter(tool => !deferredNames.has(tool.name) && tool.name !== TOOL_SEARCH_NAME)
      .map(tool => ({ ownerId: 'shun-product', ownerName: 'Shun', name: tool.name, description: tool.description }))
    const extensions = options.enableExtensionTools
      ? session.getAllTools()
        .filter(tool => !builtInToolNames.has(tool.name) && !customToolNames.has(tool.name) && tool.name !== TOOL_SEARCH_NAME)
        .filter(tool => !options.extensionToolNames || options.extensionToolNames.includes(tool.name))
        .map(tool => ({ ownerId: 'extension', ownerName: 'Enabled extension', name: tool.name, description: tool.description || '' }))
      : []
    return [...product, ...direct, ...extensions]
  }
  const searchTool = options.enableExtensionTools || deferredTools.length
    ? createPluginToolSearch(() => {
      const session = sessionRef
      return session ? searchableTools(session) : []
    }, () => sessionRef, options.enableSkillSearch ? liveSearchableSkills : undefined)
    : undefined
  const skillSearchTool = options.enableSkillSearch ? createSkillSearch(liveSearchableSkills) : undefined
  const sessionActiveTools = [...new Set([
    ...options.activeTools,
    ...(searchTool ? [TOOL_SEARCH_NAME] : []),
    ...(skillSearchTool ? [SKILL_SEARCH_NAME] : []),
  ])]
  // Guidance follows the same boundary as the provider request. A capability is
  // described exactly when it is callable, so the agent's map matches its terrain:
  // deferred tools arrive with their own descriptions through discovery, which is
  // what plugin_tool_search and skill_search already report.
  const promptToolNames = sessionActiveTools
  const customTools = [...(options.customTools || []), ...(searchTool ? [searchTool] : []), ...(skillSearchTool ? [skillSearchTool] : [])]
  const resourceLoader = new DefaultResourceLoader({
    cwd,
    agentDir: options.agentDir,
    settingsManager,
    extensionFactories: [...(options.extensions || []), ...(req.settings.providers.find(provider => provider.id === req.settings.providerId)?.models?.find(model => model.id === req.settings.model)?.toolSchemaPlacement === 'message' ? [stableContextExtension] : [])],
    systemPrompt: productSystemPrompt(req.settings.model),
    appendSystemPrompt: [...capabilityPrompt(promptToolNames, { workspaceSelected: Boolean(req.settings.workspace) }), ...executionStrategyPrompt(req.settings.executionStrategy)],
    skillsOverride: current => {
      const skills = selectSkills(current.skills)
      searchableSkills = skills.filter(skill => !skill.disableModelInvocation)
      const inlineLimit = Math.max(0, Math.floor(options.inlineSkillLimit ?? MAX_INLINE_SKILLS))
      if (!options.enableSkillSearch || searchableSkills.length <= inlineLimit) return { ...current, skills }
      const inline = new Set([...searchableSkills].sort((a, b) => skillPromptPriority(b) - skillPromptPriority(a) || a.name.localeCompare(b.name)).slice(0, inlineLimit).map(skill => skill.name))
      return {
        ...current,
        skills: skills.map(skill => !skill.disableModelInvocation && !inline.has(skill.name) ? { ...skill, disableModelInvocation: true } : skill),
      }
    },
  })
  await resourceLoader.reload({ resolveProjectTrust: options.resolveProjectTrust || (async () => false) })
  const { session, extensionsResult } = await createAgentSession({
    cwd,
    agentDir: options.agentDir,
    modelRuntime,
    model,
    thinkingLevel,
    ...(searchTool
      ? { noTools: sessionActiveTools.some(name => ['read', 'bash', 'edit', 'write'].includes(name)) ? undefined : 'builtin' as const }
      : { tools: sessionActiveTools }),
    customTools,
    resourceLoader,
    settingsManager,
    sessionManager,
  })
  sessionRef = session
  if (extensionsResult.errors.length) {
    emit({ id: req.id, type: 'phase', text: `Extension warning: ${extensionsResult.errors.map(error => `${error.path}: ${error.error}`).join('; ')}` })
  }
  const currentlySearchableToolNames = new Set(searchableTools(session).map(tool => tool.name))
  const restoredDeferredToolNames = [...previouslyDisclosedToolNames].filter(name => currentlySearchableToolNames.has(name))
  session.setActiveToolsByName([...new Set([...sessionActiveTools, ...restoredDeferredToolNames])])
  session.setAutoCompactionEnabled(true)
  // Session creation and persisted setters reload settings. Apply per-session
  // product configuration afterward without changing another task's settings.
  if (options.compactionSettings) settingsManager.applyOverrides({ compaction: { enabled: true, ...options.compactionSettings } })
  const extensionNames = new Set(session.getAllTools()
    .map(tool => tool.name)
    .filter(name => !builtInToolNames.has(name) && !customTools.some(tool => tool.name === name)))
  const allowedExtensionNames = options.extensionToolNames ? new Set(options.extensionToolNames) : undefined
  const beforeToolCall = async (context: BeforeToolCallContext, toolSignal?: AbortSignal) => {
    if (allowedExtensionNames && extensionNames.has(context.toolCall.name) && !allowedExtensionNames.has(context.toolCall.name)) {
      return { block: true, reason: `Extension tool ${context.toolCall.name} is not enabled for this task.` }
    }
    return options.beforeToolCall?.(context, toolSignal)
  }
  installProductPolicy(session, beforeToolCall, options.outcomePolicy)
  const toolInputs = new Map<string, string>()
  const pendingForwards = new Set<Promise<void>>()
  // The latest presentation reading; compaction replaces stale request usage.
  const contextState: { current?: ContextUsage } = {}
  const inputReceipts = new SessionInputReceipts((messageId, state) => emit({ id: req.id, type: 'input-delivery', inputDelivery: { messageId, state } }))
  let inputReady = false
  let acceptsInput = true
  const unsubscribe = session.subscribe(event => {
    if (event.type === 'message_start') inputReceipts.observe(event.message)
    if (event.type === 'agent_start' && !inputReady) {
      inputReady = true
      options.onInputReady?.({ send: async input => {
        if (!acceptsInput || signal.aborted || !session.isStreaming) throw Error('This run has ended. Send again to continue the conversation.')
        // Queue directly: prompt preparation may await hooks while the run finishes.
        // Native steering enqueues synchronously and never starts a second run.
        inputReceipts.add(input)
        try { await (input.mode === 'steer' ? session.steer(input.text, input.images) : session.followUp(input.text, input.images)) }
        catch (error) { inputReceipts.remove(input); throw error }
      } })
    }
    options.outcomePolicy?.observe(event)
    // A policy watching the model's own stream can stop a generation that is
    // failing observably instead of waiting for the turn to end — the loop reads
    // queued steering between turns, so a note sent now is what keeps a run that
    // was about to stop with nothing left to say going for one more turn.
    const interruption = options.outcomePolicy?.interrupt?.()
    if (interruption) void session.steer(interruption).catch(error => console.warn('[outcome-policy]', error))
    const pending = forwardSessionEvent(req, session, event, toolInputs, emit, cwd, contextState, options.materializeToolResultImages)
    if (pending) {
      pendingForwards.add(pending)
      void pending.finally(() => pendingForwards.delete(pending))
    }
  })
  const abort = () => {
    session.abortCompaction()
    session.abortBranchSummary()
    void session.abort()
  }
  signal.addEventListener('abort', abort, { once: true })
  emit({ id: req.id, type: 'phase', text: req.settings.language === 'zh-CN' ? '思考中' : 'Thinking' })
  try {
    signal.throwIfAborted()
    await session.prompt(req.text, {
      ...(options.initialImages?.length ? { images: options.initialImages } : {}),
      // Prompt preparation can await compaction/auth/extensions before the model
      // run exists. An earlier abort has no run to stop; retain cancellation at
      // the public preflight boundary before that later run can be created.
      preflightResult: () => signal.throwIfAborted(),
    })
    await session.waitForIdle()
    acceptsInput = false
    await Promise.all([...pendingForwards])
    if (signal.aborted) throw signal.reason
    const last = [...session.messages].reverse().find((message): message is AssistantMessage => message.role === 'assistant')
    if (!last) throw Error('Provider returned no assistant message.')
    if (last.stopReason === 'error' || last.stopReason === 'aborted') throw Error(last.errorMessage || `Model stopped: ${last.stopReason}`)
    if (last.stopReason === 'length' && !last.content.some(block => block.type === 'text' && block.text.trim())) throw Error('The model reached its output limit without a reply. Inspect task status and saved progress before continuing.')
    if (!last.content.some(block => block.type === 'text' && block.text.trim())) throw Error(req.settings.language === 'zh-CN' ? '模型没有返回回复正文。请重试，或切换模型后继续。' : 'The model returned no reply text. Retry or choose another model to continue.')
    inputReceipts.close()
    emitContext(req.id, session, emit, contextState)
    emit({ id: req.id, type: 'done' })
  } finally {
    inputReceipts.close()
    acceptsInput = false
    // Whatever was waiting is still part of the answer.
    emit.flush()
    signal.removeEventListener('abort', abort)
    unsubscribe()
    session.dispose()
  }
}

/**
 * How long streamed text may wait to be handed on with the next piece.
 *
 * A model writes a token at a time, and every token was its own event: its own
 * row on disk, its own message over IPC, and its own frame on the link — which
 * is what a link is metered in. One streaming answer was reaching most of a
 * connection's whole budget on its own.
 *
 * A person reads far slower than a model writes. Text is gathered and handed on
 * together; everything that is not text goes immediately, and flushes what is
 * waiting first, so the transcript is never reordered — only made less chatty.
 */
export const STREAM_COALESCE_MS = 120

export type CoalescedEmit = ((event: AgentEvent) => void) & { flush(): void }

export function coalesceStreamedText(emit: (event: AgentEvent) => void, intervalMs = STREAM_COALESCE_MS): CoalescedEmit {
  let waiting: { id: string; type: 'delta' | 'reasoning'; text: string } | undefined
  let timer: NodeJS.Timeout | undefined

  const flush = () => {
    if (timer) { clearTimeout(timer); timer = undefined }
    const event = waiting
    waiting = undefined
    if (event) emit({ id: event.id, type: event.type, text: event.text })
  }

  const send = (event: AgentEvent) => {
    if (event.type === 'delta' || event.type === 'reasoning') {
      // A new turn or a switch between writing and thinking is a new piece.
      if (waiting && (waiting.id !== event.id || waiting.type !== event.type)) flush()
      waiting = waiting
        ? { id: waiting.id, type: waiting.type, text: waiting.text + (event.text || '') }
        : { id: event.id, type: event.type, text: event.text || '' }
      if (!timer) timer = setTimeout(flush, intervalMs)
      return
    }
    flush()
    emit(event)
  }

  return Object.assign(send, { flush })
}

function createSkillSearch(catalog: () => Skill[]): ToolDefinition {
  return defineTool({
    name: SKILL_SEARCH_NAME,
    label: 'Find installed Skills',
    description: 'Search installed and enabled Agent Skills by capability. Returns exact Skill metadata and SKILL.md locations for progressive disclosure; it does not search remote catalogs or install anything.',
    parameters: Type.Object({
      query: Type.String({ minLength: 1, maxLength: 240 }),
      limit: Type.Optional(Type.Integer({ minimum: 1, maximum: 5 })),
    }, { additionalProperties: false }),
    execute: async (_id, args) => {
      const matches = searchSkills(catalog(), args.query, args.limit)
      return {
        content: [{
          type: 'text' as const,
          text: matches.length
            ? `Installed Skill matches:\n${matches.map(skill => `${skill.name} — ${skill.description}\nSKILL.md: ${skill.filePath}`).join('\n\n')}\nLoad the relevant SKILL.md with the canonical read tool before following it.`
            : `No enabled installed Skill matched ${JSON.stringify(args.query)}.`,
        }],
        details: { query: args.query, matches: matches.map(skill => skill.name) },
      }
    },
  })
}

export function searchSkills(catalog: Skill[], query: string, limit = 3) {
  const terms = normalizeSearchTerms(query)
  const phrase = query.trim().toLowerCase()
  return catalog
    .map(skill => {
      const name = skill.name.toLowerCase(), description = skill.description.toLowerCase()
      let score = phrase && name.includes(phrase) ? 20 : 0
      for (const term of terms) {
        if (name.includes(term)) score += 8
        if (description.includes(term)) score += 3
      }
      return { skill, score }
    })
    .filter(match => match.score >= 3)
    .sort((a, b) => b.score - a.score || a.skill.name.localeCompare(b.skill.name))
    .slice(0, Math.max(1, Math.min(5, Number(limit) || 3)))
    .map(match => match.skill)
}

function skillPromptPriority(skill: Skill) {
  if (skill.sourceInfo?.scope === 'project') return 3
  if (skill.sourceInfo?.source === 'product-plugin') return 2
  return 1
}

function createPluginToolSearch(
  catalog: () => SearchableTool[],
  session: () => AgentSession | undefined,
  skills?: () => Skill[],
): ToolDefinition {
  return defineTool({
    name: TOOL_SEARCH_NAME,
    label: 'Find enabled tools',
    description: 'Find tools supplied by Shun, plugins, and extensions already enabled for this task, including directly available tools. Return their exact names and expose matching deferred schemas when needed. Also returns matching installed Skill entry points when a capability is supplied by scripts instead of dedicated tools. This never installs, connects, or enables a plugin.',
    parameters: Type.Object({
      query: Type.String({ minLength: 1, maxLength: 240 }),
      plugin: Type.Optional(Type.String({ maxLength: 120 })),
      limit: Type.Optional(Type.Integer({ minimum: 1, maximum: 5 })),
    }, { additionalProperties: false }),
    execute: async (_id, args) => {
      const current = session()
      if (!current) throw Error('Enabled tool search is unavailable before the task session starts.')
      const matches = searchPluginTools(catalog(), args.query, args.plugin, args.limit)
      const skillMatches = skills ? searchSkills(skills(), args.query, args.limit) : []
      const skillText = skillMatches.length
        ? `\n\nInstalled Skill entry points (these capabilities do not require dedicated tools):\n${skillMatches.map(skill => `${skill.name} — ${skill.description}\nSKILL.md: ${skill.filePath}`).join('\n\n')}\nRead the relevant SKILL.md before using its scripts. A missing dedicated tool does not mean this capability is unavailable.`
        : ''
      const active = current.getActiveToolNames()
      const added = matches.map(item => item.name).filter(name => !active.includes(name))
      if (added.length) current.setActiveToolsByName([...new Set([...active, ...added])])
      const rows = matches.map(item => `${item.name} — ${item.description || 'No description.'} [${item.ownerName}]`)
      return {
        content: [{
          type: 'text' as const,
          text: (matches.length
            ? `${added.length ? `Loaded exact tools: ${added.join(', ')}` : 'Matching tools were already active.'}\n${rows.join('\n')}`
            : toolSearchMissMessage(catalog(), args.query, args.plugin)) + skillText,
        }],
        details: { query: args.query, matches: matches.map(item => item.name), added, plugin: args.plugin, skills: skillMatches.map(skill => skill.name) },
      }
    },
  })
}

export function searchPluginTools(catalog: SearchableTool[], query: string, plugin?: string, limit = 3) {
  const terms = normalizeSearchTerms(query)
  const owner = normalizeOwner(plugin)
  const boundedLimit = Math.max(1, Math.min(5, Number(limit) || 3))
  return catalog
    .filter(item => !owner || normalizeOwner(item.ownerId) === owner || normalizeOwner(item.ownerName) === owner)
    .map(item => ({ item, score: toolSearchScore(item, query, terms) }))
    .filter(match => match.score >= 3)
    .sort((a, b) => b.score - a.score || a.item.name.localeCompare(b.item.name))
    .slice(0, boundedLimit)
    .map(match => match.item)
}

function normalizeSearchTerms(value: string) {
  return value.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(term => term.length > 1)
}

// A plugin is written as an id by the code and as a name by the person asking
// (“browser-use” against “Browser Use”). Comparing those exactly turned a correct
// query into “no tool matched”, which reads as the capability not existing, and an
// agent that believes that starts building workarounds instead of asking again.
function normalizeOwner(value: unknown) {
  return String(value || '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '')
}

// The message a search with no matches gets. It names what was actually wrong —
// an unknown plugin, or a query whose words appear nowhere — and says what to try
// instead, because a silent “no match” is what makes an agent report a capability
// as unavailable when it was only unsearched.
export function toolSearchMissMessage(catalog: SearchableTool[], query: string, plugin?: string) {
  const sources = [...new Set(catalog.map(item => item.ownerName).filter(Boolean))].slice(0, 8)
  const listed = sources.length ? ` Enabled sources: ${sources.join(', ')}.` : ''
  const requested = normalizeOwner(plugin)
  const knownPlugin = !requested || catalog.some(item => normalizeOwner(item.ownerId) === requested || normalizeOwner(item.ownerName) === requested)
  return knownPlugin
    ? `No enabled tool matched ${JSON.stringify(query)}. A tool's own name is the surest query, and a different phrasing often finds what this one missed; only an empty catalog means a capability is truly absent.${listed}`
    : `No enabled tool belongs to plugin ${JSON.stringify(plugin)}.${listed}`
}

function toolSearchScore(item: SearchableTool, query: string, terms: string[]) {
  const name = item.name.toLowerCase(), description = item.description.toLowerCase()
  const owner = `${item.ownerId} ${item.ownerName}`.toLowerCase(), phrase = query.trim().toLowerCase()
  let score = phrase && name.includes(phrase) ? 20 : 0
  for (const term of terms) {
    if (name.includes(term)) score += 8
    if (description.includes(term)) score += 3
    if (owner.includes(term)) score += 2
  }
  return score
}

export async function runUtilityPrompt(
  req: AgentRequest,
  prompt: string,
  signal: AbortSignal,
  options: Pick<AgentRunOptions, 'agentDir' | 'cwd'>,
) {
  await mkdir(options.agentDir, { recursive: true })
  const cwd = options.cwd || req.settings.workspace || process.cwd()
  const modelRuntime = await createModelRuntime(req)
  const model = modelRuntime.getModel(providerId(req), req.settings.model)
  if (!model) throw Error(`Model ${req.settings.model} is unavailable.`)
  const settingsManager = SettingsManager.create(cwd, options.agentDir)
  const resourceLoader = new DefaultResourceLoader({
    cwd,
    agentDir: options.agentDir,
    settingsManager,
    noExtensions: true,
    systemPrompt: productSystemPrompt(req.settings.model),
  })
  await resourceLoader.reload()
  const { session } = await createAgentSession({
    cwd,
    agentDir: options.agentDir,
    modelRuntime,
    model,
    thinkingLevel: utilityThinkingLevel(model),
    noTools: 'all',
    resourceLoader,
    settingsManager,
    sessionManager: SessionManager.inMemory(cwd),
  })
  const abort = () => {
    session.abortCompaction()
    session.abortBranchSummary()
    void session.abort()
  }
  signal.addEventListener('abort', abort, { once: true })
  try {
    signal.throwIfAborted()
    await session.prompt(prompt)
    await session.waitForIdle()
    if (signal.aborted) throw signal.reason
    const last = [...session.messages].reverse().find((message): message is AssistantMessage => message.role === 'assistant')
    if (!last) throw Error('Provider returned no assistant message.')
    if (last.stopReason === 'error' || last.stopReason === 'aborted') throw Error(last.errorMessage || `Model stopped: ${last.stopReason}`)
    return last.content.map(block => block.type === 'text' ? block.text : '').join('').trim()
  } finally {
    signal.removeEventListener('abort', abort)
    session.dispose()
  }
}

/**
 * One parallel research explorer: its own context window, the research tools, and a
 * single question. This is the same in-memory session recipe the utility prompts use,
 * so an explorer runs the kernel's own loop with the application's own tools rather
 * than a second loop written for research.
 *
 * It is not a utility prompt, though, and it is not run like one. Reading in several
 * directions at once is the hardest work this application asks for, so an explorer is
 * given the session's own research rules and the session's own thinking effort, and it
 * is held to the rule the session itself is held to: discovery that never opens a page is
 * not research.
 */
export async function runResearchExplorer(
  req: AgentRequest,
  question: string,
  signal: AbortSignal,
  options: Pick<AgentRunOptions, 'agentDir' | 'cwd'> & { tools: unknown[] },
) {
  await mkdir(options.agentDir, { recursive: true })
  const cwd = options.cwd || req.settings.workspace || process.cwd()
  const modelRuntime = await createModelRuntime(req)
  const model = modelRuntime.getModel(providerId(req), req.settings.model)
  if (!model) throw Error(`Model ${req.settings.model} is unavailable.`)
  const settingsManager = SettingsManager.create(cwd, options.agentDir)
  const resourceLoader = new DefaultResourceLoader({
    cwd,
    agentDir: options.agentDir,
    settingsManager,
    noExtensions: true,
    systemPrompt: researchExplorerPrompt(req.settings.model),
  })
  await resourceLoader.reload()
  const { session } = await createAgentSession({
    cwd,
    agentDir: options.agentDir,
    modelRuntime,
    model,
    thinkingLevel: agentThinkingLevel(model, req.settings.reasoningEffort),
    noTools: 'builtin',
    customTools: options.tools as never,
    resourceLoader,
    settingsManager,
    sessionManager: SessionManager.inMemory(cwd),
  })
  // The same rule the session itself runs under, kept per explorer: a fan-out's lines share the
  // caller's web policy and cannot be told apart inside it, so the line that would spend its
  // whole allowance on searches without opening one of the pages they returned is told so here.
  // Whatever an extension already registered keeps its say first, the way the session's own
  // policy leaves it.
  {
    const extensionBefore = session.agent.beforeToolCall
    const readGate = explorerReadGate()
    session.subscribe(event => {
      if (event.type === 'tool_execution_end' && event.toolName === 'web_search' && !event.isError) {
        readGate.observeSearch(resultText(event.result.content))
      }
    })
    session.agent.beforeToolCall = async (context, signal) => {
      const extensionResult = await extensionBefore?.(context, signal)
      if (extensionResult?.block) return extensionResult
      return readGate(context)
    }
  }
  const abort = () => {
    session.abortCompaction()
    session.abortBranchSummary()
    void session.abort()
  }
  signal.addEventListener('abort', abort, { once: true })
  const report = () => {
    const last = [...session.messages].reverse().find((message): message is AssistantMessage => message.role === 'assistant')
    if (!last) return { text: '', stop: 'no message' }
    if (last.stopReason === 'error' || last.stopReason === 'aborted') return { text: '', stop: last.errorMessage || `stopped: ${last.stopReason}` }
    return { text: last.content.map(block => block.type === 'text' ? block.text : '').join('').trim(), stop: '' }
  }
  try {
    signal.throwIfAborted()
    await session.prompt(question)
    await session.waitForIdle()
    if (signal.aborted) throw signal.reason
    let found = report()
    if (!found.text && !found.stop) {
      // A model can spend a whole turn deliberating and write nothing back: asked to stop and
      // report, most do. A line that comes home empty costs the fan-out a line and the lead agent a
      // finding, and the fix is one bounded turn rather than reporting an empty one as an answer.
      await session.prompt('Report now what you established: the answer to your line, the exact source URL that states it, and what stayed unestablished. Do not search again unless a page you opened is what is missing.')
      await session.waitForIdle()
      if (signal.aborted) throw signal.reason
      found = report()
    }
    if (found.stop) throw Error(found.stop)
    if (!found.text) throw Error('Provider returned no assistant message.')
    return found.text
  } finally {
    signal.removeEventListener('abort', abort)
    session.dispose()
  }
}

export function utilityThinkingLevel(model: Pick<Model<any>, 'reasoning'>): ThinkingLevel {
  return model.reasoning ? 'low' : 'off'
}

/** Main sessions and research contexts use the person's configured reasoning effort. */
export function agentThinkingLevel(model: Pick<Model<any>, 'reasoning'>, effort: AgentRequest['settings']['reasoningEffort'] = 'medium'): ThinkingLevel {
  return model.reasoning ? effort : 'off'
}

export function configureManualCompaction(settingsManager: SettingsManager) {
  settingsManager.applyOverrides({
    compaction: {
      ...settingsManager.getCompactionSettings(),
      enabled: true,
      keepRecentTokens: 1,
    },
  })
}

export async function compactAgentSession(req: AgentRequest, options: Pick<AgentRunOptions, 'agentDir' | 'sessionDir' | 'cwd' | 'sessionImages' | 'extensions'> & { signal?: AbortSignal; compactionSettings?: { reserveTokens: number; keepRecentTokens: number } }, instructions?: string): Promise<AgentCompaction> {
  await mkdir(options.agentDir, { recursive: true })
  await mkdir(options.sessionDir, { recursive: true })
  const cwd = options.cwd || req.settings.workspace || process.cwd()
  const modelRuntime = await createModelRuntime(req)
  const model = modelRuntime.getModel(providerId(req), req.settings.model)
  if (!model) throw Error(`Model ${req.settings.model} is unavailable.`)
  const sessionManager = await openSessionManager(req.taskId || req.id, cwd, options.sessionDir, options.sessionImages)
  seedLegacyHistory(sessionManager, req, model)
  const settingsManager = SettingsManager.create(cwd, options.agentDir)
  const resourceLoader = new DefaultResourceLoader({
    cwd,
    agentDir: options.agentDir,
    settingsManager,
    noExtensions: true,
    extensionFactories: options.extensions,
    systemPrompt: productSystemPrompt(req.settings.model),
  })
  await resourceLoader.reload()
  const { session } = await createAgentSession({ cwd, agentDir: options.agentDir, modelRuntime, model, thinkingLevel: utilityThinkingLevel(model), noTools: 'all', resourceLoader, settingsManager, sessionManager })
  const abort = () => session.abortCompaction()
  options.signal?.addEventListener('abort', abort, { once: true })
  const unsubscribe = session.subscribe(event => { if (event.type === 'compaction_start' && options.signal?.aborted) abort() })
  try {
    // Creating the session reloads settings, so an explicit compaction has to
    // widen its own boundary after that reload to summarize a short session.
    if (options.compactionSettings) settingsManager.applyOverrides({ compaction: { enabled: true, ...options.compactionSettings } })
    else configureManualCompaction(settingsManager)
    options.signal?.throwIfAborted()
    const result = await session.compact(instructions)
    return {
      summary: result.summary,
      tokensBefore: Number(result.tokensBefore) || 0,
      tokensAfter: Number(result.estimatedTokensAfter) || 0,
    }
  } finally { options.signal?.removeEventListener('abort', abort); unsubscribe(); session.dispose() }
}

export async function createModelRuntime(req: AgentRequest) {
  const runtime = await ModelRuntime.create({ refreshOnCreate: false, modelsPath: null })
  const selected = req.settings.providers.find(provider => provider.id === req.settings.providerId)
  const selectedModel = selected?.models?.find(model => model.id === req.settings.model)
  const id = providerId(req)
  const adapter = await configuredProviderAdapter(selected, req.settings)
  if (adapter) {
    runtime.registerNativeProvider(adapter)
    return runtime
  }
  const deepSeek = /deepseek/i.test([id, selected?.name, req.settings.model, req.settings.endpoint].filter(Boolean).join(' '))
  // Capability metadata belongs to the deployment. An absent declaration leaves
  // the endpoint's default intact; only an explicit false requests thinking off.
  // The model id selects the wire format, not a capability or execution policy.
  const reasoning = selectedModel?.reasoning === true
  const { api, endpoint } = resolveAgentProviderConnection(req)
  runtime.registerProvider(id, {
    name: selected?.name || id,
    baseUrl: endpoint,
    apiKey: req.settings.apiKey || 'shun-local',
    authHeader: api === 'openai-completions' && Boolean(req.settings.apiKey),
    api,
    models: [{
      id: req.settings.model,
      name: req.settings.model,
      api,
      reasoning,
      // Tool results can introduce screenshots after a text-only prompt. Declaring
      // Image input up front lets the runtime carry those results to a vision-capable model;
      // providers that truly reject images remain the source of truth.
      input: ['text', 'image'],
      cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
      contextWindow: req.settings.contextWindow,
      maxTokens: req.settings.maxTokens,
      samplingParams: { temperature: req.settings.temperature },
      ...(api === 'openai-completions' ? { compat: {
        ...(deepSeek ? { requiresReasoningContentOnAssistantMessages: true, thinkingFormat: 'deepseek' as const } : {}),
        // This wire format is opt-in: the deployment must understand tool
        // declarations in system messages. Registration stays with the session.
        ...(selectedModel?.toolSchemaPlacement === 'message' ? { deferredToolsMode: 'kimi' as const } : {}),
      } } : {}),
    }],
  })
  if (selectedModel?.reasoning === false && deepSeek && api === 'openai-completions') {
    const model = runtime.getModel(id, req.settings.model)
    if (model) {
      const auth = await runtime.getAuth(model)
      if (auth) runtime.registerNativeProvider(deploymentReasoningProvider(model, auth))
    }
  }
  return runtime
}

export function resolveAgentProviderConnection(req: AgentRequest) {
  const selected = req.settings.providers.find(provider => provider.id === req.settings.providerId)
  return normalizeProviderConnection({ api: selected?.api, endpoint: req.settings.endpoint })
}

function providerId(req: AgentRequest) {
  return req.settings.providerId || 'shun-provider'
}

async function openSessionManager(id: string, cwd: string, sessionDir: string, images?: SessionImages, branchFrom?: { entryId: string | null }) {
  const names = (await readdir(sessionDir)).filter(name => name.endsWith(`_${id}.jsonl`))
  const matches = await Promise.all(names.map(async name => ({ path: join(sessionDir, name), modified: (await stat(join(sessionDir, name))).mtimeMs })))
  const existing = matches.sort((a, b) => b.modified - a.modified)[0]
  if (!existing) return SessionManager.create(cwd, sessionDir, { id })
  // A session written before images moved to the attachment store carries its
  // pixels inline. Rewriting it once is what keeps a long conversation from
  // paying for every picture it has ever seen on every run.
  if (images) await externalizeSessionFile(existing.path, images.taskId, images.store).catch(error => console.warn('[session-images]', error))
  // Compaction bounds the model's context, not the file. Dropping what it has
  // already summarized is what keeps a long conversation's memory bounded.
  await pruneSessionFile(existing.path).catch(error => console.warn('[session-prune]', error))
  let manager = SessionManager.open(existing.path, sessionDir, cwd)
  // An edit that reaches before the retained window needs the summarized past
  // back before it can branch from it.
  if (branchFrom?.entryId && !manager.getEntries().some(entry => entry.id === branchFrom.entryId)) {
    if (await restoreArchivedEntries(existing.path).catch(error => { console.warn('[session-prune]', error); return false })) {
      manager = SessionManager.open(existing.path, sessionDir, cwd)
    }
  }
  return manager
}

export async function removeAgentSessions(id: string, sessionDir: string) {
  let names: string[]
  try { names = await readdir(sessionDir) } catch { return 0 }
  const suffix = `_${id}.jsonl`, matches = names.filter(name => name.endsWith(suffix) || name.endsWith(`${suffix}.archive.jsonl`))
  await Promise.all(matches.map(name => rm(join(sessionDir, name), { force: true })))
  return matches.length
}

function seedLegacyHistory(manager: SessionManager, req: AgentRequest, model: Model<any>) {
  if (manager.getEntries().length || !req.history.length) return
  for (const message of req.history) {
    if (message.role === 'user') manager.appendMessage({ role: 'user', content: message.content, timestamp: Date.now() })
    else manager.appendMessage({
      role: 'assistant',
      content: [{ type: 'text', text: message.content }],
      api: model.api,
      provider: model.provider,
      model: model.id,
      usage: zeroUsage,
      stopReason: 'stop',
      timestamp: Date.now(),
    })
  }
}

function ensurePersistedRuntimeSelection(manager: SessionManager, model: Model<any>, thinkingLevel: ThinkingLevel) {
  const context = manager.buildSessionContext()
  if (!context.messages.length) return
  if (context.model?.provider !== model.provider || context.model?.modelId !== model.id) {
    manager.appendModelChange(model.provider, model.id)
  }
  const savedThinking = [...manager.getBranch()].reverse().find(entry => entry.type === 'thinking_level_change')
  if (!savedThinking || savedThinking.thinkingLevel !== thinkingLevel) manager.appendThinkingLevelChange(thinkingLevel)
}

export function branchPastCrossModelThinkingAbort(
  manager: SessionManager,
  model: Pick<Model<any>, 'provider' | 'id'>,
) {
  const leaf = manager.getLeafEntry()
  if (leaf?.type !== 'message' || leaf.message.role !== 'assistant' || leaf.message.stopReason !== 'aborted') return false
  const content = leaf.message.content
  if (!content.length || content.some(block => block.type !== 'thinking')) return false
  if (leaf.message.provider === model.provider && leaf.message.model === model.id) return false
  if (leaf.parentId) manager.branch(leaf.parentId)
  else manager.resetLeaf()
  return true
}

/** Marks guidance the product itself raised, so no reader mistakes it for the user's words — or answers it as if a person had objected. */
const policySteeringPrefix = '[Shun · automated notice, not the user] '

function installProductPolicy(session: AgentSession, before?: AgentRunOptions['beforeToolCall'], outcome?: OutcomePolicy) {
  const extensionBefore = session.agent.beforeToolCall
  if (before) {
    session.agent.beforeToolCall = async (context, signal) => {
      const extensionResult = await extensionBefore?.(context, signal)
      if (extensionResult?.block) return extensionResult
      return before(context, signal)
    }
  }
  if (outcome) {
    const extensionPrepare = session.agent.prepareNextTurnWithContext
    session.agent.prepareNextTurnWithContext = async (turn, signal) => {
      const update = await extensionPrepare?.(turn, signal)
      const verdict = await outcome.evaluate(turn)
      // Policy feedback rides the steering channel, which is the channel a user's own
      // message arrives on. Unmarked, a product instruction is read as the user's
      // request, and the turn answers that instead of the question.
      if (verdict.status === 'continue' && verdict.feedback) await session.steer(`${policySteeringPrefix}${verdict.feedback}`)
      return update
    }
  }
}

function forwardSessionEvent(
  req: AgentRequest,
  session: AgentSession,
  event: AgentSessionEvent,
  toolInputs: Map<string, string>,
  emit: (event: AgentEvent) => void,
  taskRoot: string,
  contextState: { current?: ContextUsage },
  materializeToolResultImages?: AgentRunOptions['materializeToolResultImages'],
): Promise<void> | void {
  if (event.type === 'message_update') {
    const update = event.assistantMessageEvent
    if (update.type === 'text_delta') emit({ id: req.id, type: 'delta', text: update.delta })
    else if (update.type === 'thinking_delta') emit({ id: req.id, type: 'reasoning', text: update.delta })
    return
  }
  if (event.type === 'tool_execution_start') {
    const input = redactTaskRoot(JSON.stringify(event.args), taskRoot)
    toolInputs.set(event.toolCallId, input)
    emit({ id: req.id, type: 'tool', tool: { id: event.toolCallId, name: event.toolName, input, state: 'running' } })
    return
  }
  if (event.type === 'tool_execution_update') {
    const details: any = (event as { partialResult?: { details?: unknown } }).partialResult?.details
    const fanout = readFanoutProgress(details?.fanout)
    emit({ id: req.id, type: 'tool', tool: { id: event.toolCallId, name: event.toolName, input: redactTaskRoot(JSON.stringify(event.args), taskRoot), output: redactTaskRoot(resultText(event.partialResult.content), taskRoot), ...(fanout ? { fanout } : {}), state: 'running' } })
    return
  }
  if (event.type === 'tool_execution_end') {
    const details: any = event.result.details
    const base: ToolEvent = {
      id: event.toolCallId,
      name: event.toolName,
      input: toolInputs.get(event.toolCallId) || '{}',
      output: redactTaskRoot(resultText(event.result.content), taskRoot),
      ...(typeof details?.patch === 'string' || typeof details?.diff === 'string' ? { diff: redactTaskRoot(details.patch || details.diff, taskRoot) } : {}),
      ...(typeof details?.changed === 'boolean' ? { changed: details.changed } : {}),
      ...(['plugin_view_present', 'background_start', 'browser_debug', 'browser_preview_act', 'sites_publish', 'sites_access', 'sites_delete', 'sites_setup'].includes(event.toolName) && details?.pluginView && typeof details.pluginView === 'object' ? { pluginView: details.pluginView } : {}),
      ...(readFanoutProgress(details?.fanout) ? { fanout: readFanoutProgress(details.fanout) } : {}),
      state: event.isError ? 'error' : 'done',
    }
    toolInputs.delete(event.toolCallId)
    const images = resultImages(event.result.content)
    if (!images.length || !materializeToolResultImages) {
      emit({ id: req.id, type: 'tool', tool: base })
      emitContext(req.id, session, emit, contextState)
      return
    }
    return materializeToolResultImages({ toolCallId: event.toolCallId, toolName: event.toolName, images })
      .then(attachments => {
        emit({ id: req.id, type: 'tool', tool: attachments.length ? { ...base, attachments } : base })
        emitContext(req.id, session, emit, contextState)
      })
      .catch(error => {
        console.warn(`[tool-image:${event.toolName}]`, error)
        emit({ id: req.id, type: 'tool', tool: base })
        emitContext(req.id, session, emit, contextState)
      })
  }
  if (event.type === 'compaction_start') {
    const context = contextUsage(session, 'compacting', req.settings.contextWindow)
    contextState.current = context
    emit({ id: req.id, type: 'context', context })
    return
  }
  if (event.type === 'compaction_end') {
    const previous = contextState.current, result = event.result
    if (!result || event.aborted || event.errorMessage) {
      const next = previous ? { ...previous, state: 'ready' as const } : contextUsage(session, 'ready', req.settings.contextWindow)
      contextState.current = next
      emit({ id: req.id, type: 'context', context: next })
      return
    }
    // The post-compaction message estimate is authoritative; the prior usage
    // can still refer to a request before an earlier compaction.
    const next = (result && contextAfterCompaction(previous, { tokensBefore: Number(result.tokensBefore), tokensAfter: Number(result.estimatedTokensAfter) }))
      || (previous ? { ...previous, state: 'compacted' as const } : contextUsage(session, 'compacted', req.settings.contextWindow))
    contextState.current = next
    emit({ id: req.id, type: 'context', context: next })
    emit({ id: req.id, type: 'compacted', text: result?.summary || '' })
  }
}

export function redactTaskRoot(value: string, taskRoot: string) {
  if (!value || !taskRoot) return value
  const normalized = taskRoot.replace(/\\/g, '/'), windows = normalized.replace(/\//g, '\\')
  const variants = [...new Set([
    taskRoot,
    normalized,
    windows,
    JSON.stringify(taskRoot).slice(1, -1),
    JSON.stringify(normalized).slice(1, -1),
    JSON.stringify(windows).slice(1, -1),
  ].filter(Boolean))].sort((a, b) => b.length - a.length)
  let redacted = value
  for (const root of variants) redacted = redacted.split(root).join('.')
  return redacted
}

function emitContext(id: string, session: AgentSession, emit: (event: AgentEvent) => void, contextState: { current?: ContextUsage }) {
  const usage = session.getContextUsage()
  if (!usage) return
  const context = contextUsage(session, 'ready', usage.contextWindow)
  contextState.current = context
  emit({ id, type: 'context', context })
}

type ContextToolInfo = {
  name: string
  description?: string
  parameters?: unknown
  promptGuidelines?: unknown
}

/**
 * Provider usage is authoritative for the total, but providers do not expose a
 * category breakdown. Estimate categories from the exact prompt and active tool
 * schemas the runtime is about to send, then assign the remainder to conversation data.
 */
export function estimateContextBreakdown(totalTokens: number, systemPrompt: string, tools: ContextToolInfo[]): ContextBreakdown {
  const active = tools.map(tool => ({
    name: tool.name,
    description: tool.description || '',
    parameters: tool.parameters || {},
    promptGuidelines: tool.promptGuidelines || [],
  }))
  const mcpTools = active.filter(tool => isMcpBridgeTool(tool.name))
  const regularTools = active.filter(tool => !isMcpBridgeTool(tool.name))
  // An empty list serializes to "[]" and would estimate as one token, which reports a bridge cost
  // for a session that has no bridge. A category with nothing in it costs nothing.
  const estimateTools = (list: ContextToolInfo[]) => (list.length ? estimateTextTokens(safeJson(list)) : 0)
  const estimates = [
    estimateTextTokens(systemPrompt),
    estimateTools(regularTools),
    estimateTools(mcpTools),
  ]
  const fixed = estimates.reduce((sum, value) => sum + value, 0)
  if (fixed > totalTokens && fixed > 0) {
    const scale = totalTokens / fixed
    const scaled = estimates.map(value => Math.floor(value * scale))
    scaled[0] += Math.max(0, totalTokens - scaled.reduce((sum, value) => sum + value, 0))
    return { systemTokens: scaled[0], toolTokens: scaled[1], mcpTokens: scaled[2], conversationTokens: 0, estimated: true }
  }
  return {
    systemTokens: estimates[0],
    toolTokens: estimates[1],
    mcpTokens: estimates[2],
    conversationTokens: Math.max(0, totalTokens - fixed),
    estimated: true,
  }
}

function contextUsage(session: AgentSession, state: ContextUsage['state'], fallbackWindow: number): ContextUsage {
  const usage = session.getContextUsage()
  const usedTokens = Math.max(0, usage?.tokens || 0)
  const activeNames = new Set(session.getActiveToolNames())
  return {
    state,
    usedCharacters: usedTokens * 3,
    budgetCharacters: (usage?.contextWindow || fallbackWindow) * 3,
    usedTokens,
    budgetTokens: usage?.contextWindow || fallbackWindow,
    exactTokens: usage?.tokens != null,
    breakdown: estimateContextBreakdown(
      usedTokens,
      session.systemPrompt,
      // The MCP bridge stays part of the session while plugin_tool_search keeps
      // its schemas deferred, so the bridge row reports that cost instead of 0.
      session.getAllTools().filter(tool => activeNames.has(tool.name) || isMcpBridgeTool(tool.name)),
    ),
  }
}

/** Tools that bridge installed plugin and MCP capabilities into the session. */
const mcpBridgeTools = new Set(['mcp_list', 'mcp_call'])

export function isMcpBridgeTool(name: string) {
  return mcpBridgeTools.has(name)
}

function estimateTextTokens(value: string) {
  if (!value) return 0
  let ascii = 0
  for (const character of value) ascii += character.charCodeAt(0) <= 0x7f ? 1 : 0
  return Math.ceil(ascii / 4 + (value.length - ascii) / 1.5)
}

function safeJson(value: unknown) {
  try { return JSON.stringify(value) } catch { return '' }
}

function resultText(content: Array<{ type: string; text?: string }>) {
  return content.filter(item => item.type === 'text').map(item => item.text || '').join('\n')
}

function resultImages(content: Array<{ type: string; mimeType?: string; data?: string }>) {
  return content.flatMap(item => item.type === 'image' && typeof item.mimeType === 'string' && typeof item.data === 'string'
    ? [{ mimeType: item.mimeType, data: item.data }]
    : [])
}
