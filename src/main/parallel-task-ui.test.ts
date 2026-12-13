import { sidebarTaskPageSize } from '../renderer/src/sidebar-task-order.ts'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import { Marked } from 'marked'
import { buildExcalidrawFlowSkeleton, stableExcalidrawSeed } from '../renderer/src/mermaid/excalidraw-flow-model.ts'
import { accentColor, accentOptions } from '../renderer/src/accent.ts'
import { markedMathExtension } from '../renderer/src/math-markdown.ts'
import { upsertContext, applyAgentRunState, applyTurnCompaction, compactActivityTarget, compactShellActivity, completedMermaidBlockCount, feedFollowsDockGrowth, feedIsNearEnd, feedScrollModeAfterScroll, finishTaskRun, latestActivityDetail, nextRunnablePrompt, nextStreamingText, normalizeRestoredTurn, runningTurnAnchorId, settleTurnCompaction, streamedFeedIsCaughtUp, streamedFeedScrollTop, summarizedFailureCount, taskHasActiveBackground, taskRunIsActive, toolChangesSkillCatalog, trailingTurnCompaction, turnAwaitsModelOutput, turnIsCompacting, verificationActivityResult, visibleWorkspaceChangeCount } from '../renderer/src/task-runtime.ts'
import { sidebarTaskRecency, sortTasksForSidebar } from '../renderer/src/sidebar-task-order.ts'
import { rendererPlatform } from '../renderer/src/platform.ts'
import type { Task, TimelineEntry } from '../shared.ts'

test('streamed text reveals small chunks character by character and catches up on large chunks', () => {
  assert.equal(nextStreamingText('', '你好'), '你')
  assert.equal(nextStreamingText('你', '你好'), '你好')
  assert.equal(nextStreamingText('', 'abcdefghijklmnopqrstuvwxyz'), 'ab')
  const largeStep = nextStreamingText('', 'x'.repeat(1_000))
  assert.ok(largeStep.length > 4 && largeStep.length < 1_000)
  assert.equal(nextStreamingText('old', 'replacement'), 'replacement')
  assert.equal(nextStreamingText('done', 'done'), 'done')
})

test('live activity shows only the latest backend action while its hidden count keeps moving', () => {
  assert.equal(latestActivityDetail(['python repro.py', 'grep src', 'npm test'], 3, 'en'), 'npm test +2 more')
  assert.equal(latestActivityDetail(['src/rules.js', 'src/rules.js'], 2, 'en', true), '+1 more')
  assert.equal(latestActivityDetail(['.', 'tests/test_rules.py'], 2, 'zh'), 'tests/test_rules.py +1 项')
})

test('opaque inline scripts do not leak meaningless fragments into collapsed activity', () => {
  assert.equal(compactShellActivity(`node -e "const value = require('./src/rules.js'); console.log(value)"`, '/repo'), '')
  assert.equal(compactShellActivity(`python3 -c "print('probe')"`, '/repo'), '')
  assert.equal(compactShellActivity(`python3 - <<'PY'\nprint('probe')\nPY`, '/repo'), '')
  assert.equal(compactShellActivity('node scripts/check-rules.mjs', '/repo'), 'node scripts/check-rules.mjs')
  assert.equal(compactShellActivity('cp src/Tokenizer.js /tmp/Tokenizer.js.bak', '/repo'), 'cp src/Tokenizer.js /tmp/Tokenizer.js.bak')
})

test('an interrupted restored turn is settled and remains retryable', () => {
  const restored = normalizeRestoredTurn({
    id: 'run-interrupted',
    role: 'assistant',
    content: '',
    phase: 'Preparing workspace',
    startedAt: 100,
    lastActivityAt: 125,
  })

  assert.equal(restored.content, 'Run interrupted.')
  assert.equal(restored.phase, '')
  assert.equal(restored.error, true)
  assert.equal(restored.completedAt, 125)
})

test('remote commands wait for the renderer handler during Desktop startup', async () => {
  const [preload, main] = await Promise.all([
    readFile(new URL('../preload/index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
  ])

  assert.match(preload, /const queuedRemoteRequests = new Map<string, RemoteBridgeRequest>\(\)/)
  assert.match(preload, /if \(!handler\) \{[\s\S]*queuedRemoteRequests\.set\(request\.id, request\)[\s\S]*return/)
  assert.match(preload, /remoteRequestHandler = fn[\s\S]*void drainRemoteRequests\(\)/)
  assert.doesNotMatch(preload, /Shun Desktop is still loading/)
  assert.match(main, /frame\.kind === 'task\.context\.compact' \? 120_000 : 45_000/)
  assert.ok(main.indexOf('createWindow(await storedWindowTheme())') < main.indexOf('await remoteRelay.start()'))
})

test('high-frequency run events stay bounded and streaming markdown is always rendered', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const onEvent = app.slice(app.indexOf('function onEvent'), app.indexOf('function onBackgroundEvent'))
  const message = app.slice(app.indexOf('const Message = memo'), app.indexOf('async function renderMermaid'))

  assert.match(onEvent, /frame\.current = window\.setTimeout\([\s\S]*applyPending\(xs, pending\)[\s\S]*}, 50\)/)
  assert.match(onEvent, /event\.type === "reasoning"[\s\S]*now - previous < 1000/)
  assert.match(onEvent, /event\.tool\?\.state === "running"[\s\S]*if \(!visibleRunningTools\.current\.has\(key\)\)[\s\S]*visibleRunningTools\.current\.add\(key\)[\s\S]*else \{[\s\S]*pendingToolUpdates[\s\S]*}, 100\)/)
  assert.match(message, /const Message = memo\(function Message/)
  assert.match(message, /minimumInterval = target\.length > 48_000 \? 100 : target\.length > 12_000 \? 50 : 32/)
  assert.match(message, /renderMarkdownFragment\(renderedText\)/)
  assert.match(message, /dangerouslySetInnerHTML=\{\{ __html: renderedHtml \}\}/)
  assert.doesNotMatch(message, /stream-markdown-tail|stableMarkdownBoundary/)
  assert.match(app, /streaming=\{turn\.id === running && i === entries\.length - 1\}/)
})

test('streaming tasks keep a stable sidebar order until a run finishes', () => {
  const task = (id: string, runId: string, startedAt: number, updatedAt: number): Task => ({
    id,
    title: id,
    workspace: '',
    turns: [{ id: runId, role: 'assistant', content: '', startedAt }],
    createdAt: startedAt,
    updatedAt,
  })
  const olderRun = task('older-run', 'run-1', 100, 900)
  const newerRun = task('newer-run', 'run-2', 200, 800)
  const running = { 'older-run': 'run-1', 'newer-run': 'run-2' }

  assert.equal(sidebarTaskRecency(olderRun, running), 100)
  assert.deepEqual(sortTasksForSidebar([olderRun, newerRun], running).map((item) => item.id), ['newer-run', 'older-run'])
  assert.deepEqual(sortTasksForSidebar([
    { ...olderRun, updatedAt: 1_100 },
    { ...newerRun, updatedAt: 1_000 },
  ], running).map((item) => item.id), ['newer-run', 'older-run'])
  assert.deepEqual(sortTasksForSidebar([olderRun, newerRun], {}).map((item) => item.id), ['older-run', 'newer-run'])
})

test('thinking uses a decoded image shimmer while elapsed time updates in an isolated turn header', async () => {
  const [app, css, composerCss, main, darkShimmer, lightShimmer, darkThinking, lightThinking] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/composer-state.css', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/assets/status-shimmer-dark.webp', import.meta.url)),
    readFile(new URL('../renderer/src/assets/status-shimmer-light.webp', import.meta.url)),
    readFile(new URL('../renderer/src/assets/thinking-shimmer-dark.webp', import.meta.url)),
    readFile(new URL('../renderer/src/assets/thinking-shimmer-light.webp', import.meta.url)),
  ])

  assert.match(app, /return <span class="swipe-layers">\{text\}<\/span>/)
  assert.equal(app.match(/<SwipeLayers /g)?.length, 4)
  assert.match(app, /<b class="thinking-label text-swipe">\s*<SwipeLayers text=\{label\} \/>\s*<\/b>/)
  assert.match(app, /executing \? <SwipeLayers text=\{copy\.title\} \/> : copy\.title/)
  assert.match(app, /executing \? <SwipeLayers text="Working" \/> : sentence/)
  assert.match(app, /tool\.state === "running" \? <SwipeLayers text=\{detail\.title\} \/> : detail\.title/)
  assert.match(css, /\.thinking\{[^}]*display:flex;align-items:baseline;[^}]*padding:4px 0;[^}]*line-height:20px/)
  assert.match(css, /\.thinking \.thinking-label\{[^}]*font-size:12\.5px;[^}]*font-weight:480/)
  assert.doesNotMatch(css, /\.thinking\{[^}]*padding-left:/)
  assert.doesNotMatch(composerCss, /\.thinking>span\{/)
  assert.match(css, /\.swipe-layers\{[^}]*background-image:url\('\.\/assets\/status-shimmer-dark\.webp'\);[^}]*background-clip:text;[^}]*-webkit-text-fill-color:transparent/)
  assert.match(css, /:root\[data-theme="light"\] \.swipe-layers\{background-image:url\('\.\/assets\/status-shimmer-light\.webp'\)\}/)
  assert.match(css, /\.text-swipe \.swipe-layers\{background-image:url\('\.\/assets\/thinking-shimmer-dark\.webp'\)\}/)
  assert.match(css, /:root\[data-theme="light"\] \.text-swipe \.swipe-layers\{background-image:url\('\.\/assets\/thinking-shimmer-light\.webp'\)\}/)
  assert.ok(darkShimmer.length < 10_000 && lightShimmer.length < 10_000)
  assert.ok(darkThinking.length < darkShimmer.length && lightThinking.length < lightShimmer.length)
  assert.equal(darkShimmer.subarray(0, 4).toString(), 'RIFF')
  assert.equal(lightShimmer.subarray(0, 4).toString(), 'RIFF')
  const swipeCss = css.slice(css.indexOf('/* Running-state shimmer'), css.indexOf('.turn-runtime'))
  assert.doesNotMatch(swipeCss, /background-position:|animation:|will-change:|clip-path:|mask-image:/)
  assert.doesNotMatch(app, /shimmerFrames|requestAnimationFrame\(runShimmerFrames\)|canvasRef/)
  assert.doesNotMatch(css, /\.text-swipe\{[^}]*color:transparent/)
  assert.doesNotMatch(css, /\.(?:sidebar|stage)\{[^}]*backdrop-filter:/)
  assert.doesNotMatch(css, /:root \.sidebar[^}]*backdrop-filter:/)
  assert.doesNotMatch(css, /\.feed article,\.feed \.tool,\.feed \.tool pre\{animation:none/)
  assert.match(main.slice(main.indexOf('function createWindow'), main.indexOf('async function inspectLocalPage')), /vibrancy:\s*'under-window'[\s\S]*visualEffectState:\s*'active'/)
  const motion = await readFile(new URL('../renderer/src/motion.css', import.meta.url), 'utf8')
  assert.match(motion, /article\{animation:message \.28s var\(--ease\)\}/)
  assert.match(motion, /\.tool\{animation:tool-in \.24s var\(--ease\);/)
  assert.match(motion, /\.tool pre\{animation:reveal \.2s var\(--ease\)\}/)
  assert.doesNotMatch(motion, /(?:article|\.tool|\.tool pre)\{animation:[^}]* both/)
  const thinkingIndicator = app.slice(app.indexOf('function ThinkingIndicator'), app.indexOf('const fullscreenIcon'))
  assert.match(app, /<TurnRuntime turn=\{turn\} running=\{running\} language=\{language\} \/>/)
  assert.doesNotMatch(app, /class="turn-runtime active"/)
  assert.match(app, /class="turn-runtime completed">\s*<span>[\s\S]*<time>/)
  assert.match(css, /\.turn-runtime\{[^}]*margin:8px 0 0;[^}]*padding:0;[^}]*display:flex;[^}]*justify-content:flex-start/)
  assert.doesNotMatch(css, /\.turn-runtime\{[^}]*border/)
  assert.match(thinkingIndicator, /<ThinkingElapsed key=\{turn\.id\} startedAt=\{turn\.startedAt\} \/>/)
  assert.match(thinkingIndicator, /const ThinkingLabel = memo/)
  assert.match(thinkingIndicator, /runningTool = turnTools\(turn\)\.some\(\(tool\) => tool\.state === "running"\)/)
  assert.match(thinkingIndicator, /\[quietAfterText, setQuietAfterText\] = useState\(false\)/)
  assert.match(thinkingIndicator, /window\.setTimeout\(\(\) => setQuietAfterText\(true\), 300\)/)
  assert.match(thinkingIndicator, /\[awaitingOutput, runningTool, runningTurn, turn\.content\]/)
  assert.match(thinkingIndicator, /runningTurn && !runningTool && \(awaitingOutput \|\| quietAfterText\)/)
  assert.match(app, /const ThinkingElapsed = memo[\s\S]*elapsed = startedAt \? Math\.max\(0, now - startedAt\) : 0[\s\S]*hidden = elapsed < 1000[\s\S]*textContent = elapsed < 1000 \? "" : formatElapsed\(elapsed\)[\s\S]*window\.setTimeout\(update/)
  assert.match(app, /return <time ref=\{elapsedRef\} class="thinking-elapsed" hidden \/>/)
  const history = app.slice(app.indexOf('function TaskHistory'), app.indexOf('function TurnRuntime'))
  assert.ok(history.indexOf('<TurnContent ') < history.indexOf('<ThinkingIndicator '))
  assert.ok(history.indexOf('<ThinkingIndicator ') < history.indexOf('<TurnRuntime '))
  assert.match(css, /\.thinking-elapsed\{[^}]*font-variant-numeric:tabular-nums/)
  assert.doesNotMatch(thinkingIndicator, /useElapsedClock/)
  assert.doesNotMatch(app, /\[clock, setClock\] = useState/)
})

test('conversation chrome follows the interface language and message editing stays in one compact surface', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])
  const history = app.slice(app.indexOf('function TaskHistory'), app.indexOf('function TurnRuntime'))

  assert.doesNotMatch(app, /function taskLanguage/)
  assert.match(app, /<TaskHistory[\s\S]*language=\{uiLanguage\}/)
  assert.match(app, /zh = uiLanguage === "zh"/)
  assert.match(app, /\{item\.pending \? <><LoaderCircle class="loading-spinner" \/>\{zh \? '发送中' : 'Sending'\}<\/> : \(zh \? '已排队' : 'Queued'\)\}/)
  assert.match(history, /language: UiLanguage/)
  assert.match(history, /class=\{`body\$\{editing\?\.id === turn\.id \? " editing" : ""\}`\}/)
  assert.match(css, /\.user \.body\.editing\{[^}]*width:min\(620px,88%\);[^}]*max-width:min\(620px,88%\)/)
  assert.match(css, /\.turn-editor\{width:100%;min-width:0;/)
  assert.match(css, /\.turn-editor textarea\{[^}]*width:100%;[^}]*border:0;[^}]*background:transparent/)
  assert.doesNotMatch(css, /\.turn-editor\{width:min\(620px,calc\(100vw/)
})

test('a settled tool restores model activity until the next text delta starts', () => {
  const base = {
    id: 'run-1', role: 'assistant' as const, content: 'I will inspect the design.', phase: 'Thinking',
  }
  assert.equal(turnAwaitsModelOutput(base), false)
  assert.equal(turnAwaitsModelOutput({
    ...base,
    timeline: [
      { type: 'text', text: 'I will inspect the design.' },
      { type: 'tool', tool: { id: 'read-1', name: 'figma_read_design', input: '{}', state: 'done' } },
    ],
  }), true)
  assert.equal(turnAwaitsModelOutput({
    ...base,
    timeline: [
      { type: 'text', text: 'I will inspect the design.' },
      { type: 'tool', tool: { id: 'read-1', name: 'figma_read_design', input: '{}', state: 'running' } },
    ],
  }), false)
  assert.equal(turnAwaitsModelOutput({
    ...base,
    content: 'I will inspect the design. The result is clear.',
    timeline: [
      { type: 'text', text: 'I will inspect the design.' },
      { type: 'tool', tool: { id: 'read-1', name: 'figma_read_design', input: '{}', state: 'done' } },
      { type: 'text', text: 'The result is clear.' },
    ],
  }), false)
})

test('context compaction is mutually exclusive with model activity', async () => {
  const compacting = {
    id: 'run-1', role: 'assistant' as const, content: '', phase: 'Thinking',
    contextUsage: { state: 'compacting' as const, usedCharacters: 0, budgetCharacters: 100_000 },
    timeline: [{ type: 'context' as const, context: { state: 'compacting' as const, usedCharacters: 0, budgetCharacters: 100_000 } }],
  }
  assert.equal(turnAwaitsModelOutput(compacting), false)
  assert.equal(turnIsCompacting(compacting), true)
  assert.equal(turnIsCompacting({ ...compacting, content: 'Let me continue.', contextUsage: undefined }), true)
  const settled = settleTurnCompaction(compacting)
  assert.equal(settled.contextUsage?.state, 'compacted')
  assert.equal(turnIsCompacting(settled), false)
  assert.equal(settled.timeline?.[0].type === 'context' && settled.timeline[0].context.state, 'compacted')

  const [runtime, app] = await Promise.all([
    readFile(new URL('./agent-runtime.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
  ])
  const indicator = app.slice(app.indexOf('function ThinkingIndicator'), app.indexOf('const ThinkingLabel'))
  // Both the immediate status and the delayed quiet-after-text fallback must
  // stop during compaction, including when the fallback was already visible.
  assert.match(indicator, /const runningTurn = turn.id === running && Boolean\(turn.phase\) && !turnIsCompacting\(turn\)/)
  assert.match(indicator, /if \(!runningTurn \|\| runningTool \|\| awaitingOutput\) return/)
  assert.match(indicator, /const active = runningTurn &&/)
  const end = runtime.slice(runtime.indexOf("event.type === 'compaction_end'"), runtime.indexOf('\n  }\n}', runtime.indexOf("event.type === 'compaction_end'")))
  assert.ok(end.indexOf("state: 'compacted'") < end.indexOf("type: 'compacted'"))
  assert.match(runtime, /configureManualCompaction\(settingsManager\)/)
  assert.match(runtime, /keepRecentTokens: 1/)
  assert.doesNotMatch(app, /contextPercent[^\n]*disabled|disabled[^\n]*contextPercent/)
  assert.match(app, /zh \? "系统提示词" : "System prompt"/)
  assert.match(app, /zh \? "MCP 桥接" : "MCP bridge"/)
  assert.match(app, /breakdown\.mcpTokens > 0/)
  assert.match(app, /tokens == null \? "—" : compactCount\(tokens\)/)
  assert.doesNotMatch(app, /breakdownRows\.length > 0/)
})

test('explicit compaction shows its own conversation state and blocks new prompts', async () => {
  const contextStates = (value: { timeline?: TimelineEntry[] } | undefined) => (value?.timeline || []).flatMap(entry => entry.type === 'context' ? [entry.context.state] : [])
  const context = { state: 'ready' as const, usedCharacters: 300_000, budgetCharacters: 600_000, usedTokens: 100_000, budgetTokens: 200_000 }
  const turn = { id: 'run-1', role: 'assistant' as const, content: 'Done.', contextUsage: context, timeline: [{ type: 'text' as const, text: 'Done.' }] }
  const compacting = applyTurnCompaction([turn], { state: 'compacting', context })
  assert.equal(compacting[0].contextUsage?.state, 'compacting')
  assert.equal(compacting[0].contextUsage?.usedTokens, 100_000)
  assert.deepEqual(contextStates(compacting[0]), ['compacting'])

  const compactedContext = { ...context, state: 'ready' as const, usedTokens: 20_000, usedCharacters: 60_000 }
  const settled = applyTurnCompaction(compacting, { state: 'compacted', context: compactedContext })
  assert.equal(settled[0].contextUsage?.state, 'compacted')
  assert.equal(settled[0].contextUsage?.usedTokens, 20_000)
  assert.deepEqual(contextStates(settled[0]), ['compacted'])

  // Undoing an in-flight notice restores the previous reading and removes it.
  const reverted = applyTurnCompaction(compacting, { state: 'reverted', context })
  assert.equal(reverted[0].contextUsage, context)
  assert.deepEqual(contextStates(reverted[0]), [])

  // A task without a context reading keeps its turns untouched.
  assert.deepEqual(applyTurnCompaction([{ id: 'user-1', role: 'user' as const, content: 'Hi' }], { state: 'compacting', context }), [{ id: 'user-1', role: 'user' as const, content: 'Hi' }])

  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  assert.match(app, /if \(compacting\) \{[\s\S]*压缩完成后才能发送消息[\s\S]*return;/)
  assert.match(app, /compacting \? \([\s\S]*aria-label=\{zh \? "正在压缩上下文" : "Compacting context"\}[\s\S]*disabled/)
  assert.match(app, /applyTurnCompaction\(x\.turns, \{ state: "compacting", context: previousContext \}\)/)
  assert.match(app, /contextAfterCompaction\(previousContext, compaction\)/)
})

test('a compaction that closes a turn renders below the turn, not inside the reply', async () => {
  const context = { state: 'compacted' as const, usedCharacters: 60_000, budgetCharacters: 600_000 }
  const turn = { id: 'run-1', role: 'assistant' as const, content: 'Done.', completedAt: 1, timeline: [{ type: 'text' as const, text: 'Done.' }] }

  // The common case: the summary lands once the reply is finished, so the notice
  // belongs to the boundary after the turn.
  assert.equal(trailingTurnCompaction({ ...turn, timeline: [...turn.timeline, { type: 'context' as const, context }] }), context)
  // A compaction that happened while the turn kept working keeps its place.
  assert.equal(trailingTurnCompaction({ ...turn, timeline: [{ type: 'context' as const, context }, ...turn.timeline] }), undefined)
  // A running turn has no boundary yet, and a turn with nothing else to read has none either.
  assert.equal(trailingTurnCompaction({ ...turn, completedAt: undefined, timeline: [...turn.timeline, { type: 'context' as const, context }] }), undefined)
  assert.equal(trailingTurnCompaction({ ...turn, content: '', timeline: [{ type: 'context' as const, context }] }), undefined)

  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  // The reading is taken once per turn, where the turn is drawn.
  assert.match(app, /trailingCompaction = trailingTurnCompaction\(turn\)/)
  // The boundary notice is the last thing in the turn, after its duration footer
  // and actions, so the reply's own content is untouched.
  assert.match(app, /<TurnContent turn=\{body\}[\s\S]*<TurnRuntime turn=\{turn\}[\s\S]*turn-actions[\s\S]*trailingCompaction && <ContextNotice/)
})

test('sidebar keeps device pairing grouped and settings directly accessible alongside the update action', async () => {
  const [app, css, updateCss] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/app-update.css', import.meta.url), 'utf8'),
  ])

  assert.match(app, /class=\{`sidebar-version\$\{import\.meta\.env\.DEV \? " development" : ""\}`\}/)
  assert.match(app, /displayedVersion = appUpdate\?\.currentVersion \|\| __SHUN_VERSION__/)
  assert.match(app, /v\{displayedVersion\}/)
  assert.match(css, /\.sidebar-version\.development\{color:#58b87a\}/)
  assert.match(app, /class="nav sidebar-utilities"/)
  assert.match(app, /class="sidebar-devices"/)
  assert.match(app, /beginPairing\(\)/)
  assert.doesNotMatch(app, /sidebar-footer-icon sidebar-pair-device/)
  assert.match(app, /class=\{`sidebar-update \$\{appUpdate\.status\}`\}/)
  assert.match(app, /<Download \/>/)
  assert.match(app, /zh \? "更新" : "Update"/)
  assert.match(app, /appUpdate\.targetVersion \? ` v\$\{appUpdate\.targetVersion\}`/)
  assert.doesNotMatch(app, /sidebar-version-action/)
  assert.match(css, /\.sidebar \.sidebar-footer\{[^}]*display:flex!important;[^}]*align-items:center;[^}]*justify-content:space-between/)
  assert.match(css, /\.sidebar-footer-left\{[^}]*display:flex;[^}]*align-items:center;[^}]*gap:0/)
  assert.match(css, /\.sidebar-footer-left \.sidebar-footer-icon\{[^}]*width:27px/)
  assert.doesNotMatch(css, /sidebar-footer:has\(\.sidebar-update\)/)
  assert.match(updateCss, /\.sidebar-update\{[^}]*border:1px solid[^}]*background:color-mix/)
  assert.match(css, /\.sidebar-settings svg\{[^}]*flex:0 0 15px/)
})

test('project tasks share the project-name text baseline while standalone tasks stay top-level', async () => {
  const css = await readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8')

  assert.match(css, /\.workspace-head\{padding-left:10px\}/)
  assert.match(css, /\.workspace-head>svg\{[^}]*width:17px;[^}]*flex:0 0 17px/)
  assert.match(css, /\.workspace-tasks \.task\{[^}]*margin-inline:0;[^}]*padding:0 9px 0 35px/)
  assert.match(css, /\.workspace-group\.loose \.workspace-tasks \.task\{padding-left:9px\}/)
})

test('sidebar task groups reveal bounded pages without hiding a selected older task', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/task-tree.css', import.meta.url), 'utf8'),
  ])

  assert.equal(sidebarTaskPageSize(""), 50)
  assert.equal(sidebarTaskPageSize("/project"), 5)
  assert.match(app, /groupTasks = group\.tasks\.slice\(0, groupLimit\)/)
  assert.match(app, /\(current\[limitKey\] \|\| pageSize\) \+ pageSize/)
  assert.match(app, /revealSidebarTask\(next\)/)
  assert.match(app, /Math\.ceil\(\(index \+ 1\) \/ pageSize\) \* pageSize/)
  assert.match(css, /\.workspace-more\{width:100%;height:29px;/)
})

test('the composer project context stays compact above the input surface', async () => {
  const [app, composer, project, interaction] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/composer.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/project-picker.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/interaction-fix.css', import.meta.url), 'utf8'),
  ])
  const dockMarkup = '<div class="dock" ref={dock}>', dock = app.slice(app.indexOf(dockMarkup), app.indexOf('{!!queued.filter', app.indexOf(dockMarkup)))
  assert.match(composer, /\.context-strip \{[^}]*height: 32px;/)
  assert.match(composer, /\.context-strip \{[^}]*border-radius: 11px 11px 0 0;/)
  assert.match(composer, /\.context-strip \{[^}]*background: linear-gradient\(180deg, #1c1c1cf2 0%, #202020f2 100%\);/)
  assert.match(project, /\.project-menu\{position:absolute/)
  assert.match(interaction, /\.context-strip\{[^}]*height:34px[^}]*margin:0 0 -5px 14px[^}]*padding:3px 4px 6px[^}]*border-radius:10px 10px 0 0/)
  // A task that already has messages is locked to its project, so the strip belongs to
  // the draft and draws nothing else.
  assert.match(dock, /\{!showRemote && task\?\.purpose !== 'assistant' && !turns\.length && \(\s*<div class="context-strip">/)
  assert.match(dock, /<div class="draft-project-control">/)
  assert.doesNotMatch(dock, /context-workspace/)
  assert.doesNotMatch(project, /context-workspace/)
  assert.match(interaction, /\.context-strip\{[^}]*background:linear-gradient\(180deg,#212121 0%,#232323 100%\)/)
  assert.doesNotMatch(interaction, /\.context-strip\{[^}]*height:42px/)
  assert.doesNotMatch(dock, /changeCount|Review workspace changes/)
  assert.match(app, /class="repository-branch"[\s\S]*repository\.files\.length > 0[\s\S]*<em>\{repository\.files\.length\}<\/em>/)
})

test('settings group appearance choices without nested cards and keep the provider list unframed', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])

  assert.match(app, /class="appearance-choice-list"/)
  assert.equal(app.match(/class="appearance-choice-row"/g)?.length, 4)
  assert.match(css, /\.settings-modal \.appearance-choice-row \.segmented button:hover\{background:color-mix\(/)
  assert.match(css, /\.settings-modal \.provider-list,:root\[data-theme="light"\] \.settings-modal \.provider-list\{[^}]*background:transparent/)
})

test('appearance offers a broad, soft accent palette backed by one color source', () => {
  assert.ok(accentOptions.length > 7)
  assert.equal(new Set(accentOptions).size, accentOptions.length)
  for (const accent of accentOptions) assert.match(accentColor(accent), /^#[0-9a-f]{6}$/i)
  assert.equal(accentColor('unknown'), accentColor('blue'))
})

test('settings share one surface, hover, and selection hierarchy', async () => {
  const css = await readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8')

  assert.match(css, /--settings-surface:/)
  assert.match(css, /--settings-hover:/)
  assert.match(css, /--settings-selected:/)
  assert.match(css, /\.settings-modal \.settings-layout>nav button\.active[^}]*background:var\(--settings-surface\)/)
  assert.match(css, /\.settings-modal \.provider-list>button\.active[^}]*background:var\(--settings-surface\)/)
  assert.match(css, /\.settings-modal \.provider-editor[^}]*background:var\(--settings-surface\)/)
})

test('diff hover fixes stay scoped and do not recolor the sidebar', async () => {
  const css = await readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8')

  assert.match(css, /--hover-bg:#252525/)
  assert.match(css, /--sidebar-item-hover:#242424/)
  assert.match(css, /--sidebar-item-selected:#2b2b2b/)
  assert.match(css, /\.diff-files\{border-color:var\(--border-1\);background:var\(--sidebar-bg\)/)
  assert.match(css, /\.diff-files button:hover\{background:var\(--sidebar-hover-bg\)/)
  assert.match(css, /\.diff-files button\.active\{background:var\(--sidebar-item-selected\)/)
})

test('settings share quiet module styling without rewriting component layouts', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])

  assert.equal(app.match(/class="appearance-choice-row"/g)?.length, 4)
  assert.doesNotMatch(app, /class="appearance-group"/)
  assert.match(css, /Settings modules share one quiet surface treatment without changing their layout/)
  assert.match(css, /\.settings-modal \.choice\{[^}]*grid-template-columns:1fr 1fr;[^}]*gap:7px/)
  assert.match(css, /\.settings-modal \.provider-model-row\{border:0;border-radius:10px;background:var\(--settings-field\)\}/)
})

test('task and settings sidebars share panel and item interaction tokens', async () => {
  const css = await readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8')

  assert.match(css, /--sidebar-item-height:36px/)
  assert.match(css, /--sidebar-item-radius:8px/)
  assert.match(css, /:root \.sidebar,:root \.settings-modal \.settings-layout>nav\{[^}]*background:var\(--sidebar-glass\)/)
  assert.match(css, /\.sidebar \.workspace-tasks \.task:not\(\.active\):hover,[\s\S]*\.settings-modal \.settings-layout>nav button:not\(\.active\):hover\{[\s\S]*background:var\(--sidebar-item-hover\)/)
  assert.match(css, /\.sidebar \.workspace-tasks \.task\.active,[\s\S]*\.settings-modal \.settings-layout>nav button\.active,[\s\S]*background:var\(--sidebar-item-selected\)/)
})

test('delete confirmation dismisses task menus and keeps its destructive action red', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])
  const deleteTask = app.slice(app.indexOf('function deleteTask'), app.indexOf('function beginRename'))

  assert.match(deleteTask, /setItemMenu\(""\)/)
  assert.match(deleteTask, /setTaskMenuPosition\(null\)/)
  assert.match(deleteTask, /await removeLocalTask\(id\)/)
  assert.doesNotMatch(deleteTask, /removeTaskAttachments/)
  assert.match(css, /\.confirm-veil\{z-index:100\}/)
  assert.match(css, /:root\[data-theme="light"\] \.confirm-dialog button\.danger\{[^}]*background:#b94f59;[^}]*color:#fff/)
  assert.match(css, /:root\[data-theme="light"\] \.confirm-dialog button\.danger:hover\{[^}]*background:#a8424c;[^}]*color:#fff/)
})

test('provider settings do not claim connectivity without a real probe', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])
  const start = app.indexOf('{tab === "providers" && <section>')
  const end = app.indexOf('{tab === "model"', start)
  const panel = app.slice(start, end)

  assert.doesNotMatch(panel, /Connected ·|Not connected|已连接 ·|未连接/)
  assert.doesNotMatch(app, /选择厂商即可|Shun fills in endpoints/)
  assert.doesNotMatch(app, /现有 Provider 不会被修改|existing Providers? (?:will not|won't) be modified/i)
  assert.doesNotMatch(app, /模型已自动配置|无需填写|Models configured automatically|No setup required/)
  assert.match(app, /More providers/)
  assert.match(app, /simpleCloudProviders[\s\S]*slice\(0, 8\)/)
  assert.match(app, /mainstreamProviderIds\.map/)
  assert.doesNotMatch(app, /class=\{models\.length \? "online"/)
  assert.doesNotMatch(panel, /\{models\.length\}/)
  assert.match(panel, /class="provider-editor-heading"/)
  assert.match(panel, /class="provider-models-columns"/)
  assert.match(panel, /!active \? providerSetup\(\) : <div class="provider-layout">/)
  assert.match(panel, /<div class="provider-editor">/)
  assert.match(app, /addingProvider && active && <div class="provider-dialog-veil"/)
  assert.match(app, /class="provider-dialog" role="dialog" aria-modal="true"/)
  assert.match(panel, /class=\{`test-deployment/)
  assert.match(app, /window\.shun\.testModel\(active\.endpoint, active\.apiKey, model\.id, active\.api\)/)
  assert.doesNotMatch(panel, /class=\{`test-deployment[^>]*\stitle=/)
  assert.match(panel, /t\("Testing", "测试中"\)/)
  assert.match(panel, /class="loading-spinner"/)
  assert.match(app, /Promise\.race\(\[\(active\.authMode === 'subscription' \? window\.shun\.subscriptionTest\(model\.id\) : window\.shun\.testModel[\s\S]*?, timeout\]\)/)
  assert.match(app, /catch \(error\)/)
  assert.match(css, /\.settings-modal \.test-deployment\{[^}]*width:62px;[^}]*display:flex/)
  assert.match(css, /Providers are edited as one connection followed by one flat deployment table\./)
  assert.match(css, /\.settings-modal \.provider-model-row\{[^}]*border-radius:0;[^}]*background:transparent/)
  assert.match(app, /function DeferredNumberInput/)
  assert.match(app, /onInput=\{\(event\) => setDraft\(event\.currentTarget\.value\)\}/)
  assert.match(app, /onBlur=\{\(event\) => commit\(event\.currentTarget\.value\)\}/)
  assert.doesNotMatch(panel, /onInput=\{\(event\) => editModel\(model\.id, "(?:contextWindow|maxOutputTokens)"/)
  assert.match(app, /class="deployment-select-control"[\s\S]*<ChevronDown aria-hidden="true"/)
  assert.match(css, /\.deployment-select-control select\{[^}]*appearance:none/)
  assert.match(await readFile(new URL('../conversation-display.ts', import.meta.url), 'utf8'), /compactProviderModelMenu\(providerModels/)
  assert.match(app, /class=\{`model-more/)
  assert.match(app, /class="model-picker-history"/)
  assert.match(app, /discoverLocalModels = active && \["ollama", "lmstudio", "vllm", "llamacpp"\]/)
  assert.doesNotMatch(app, /setInterval\(probe, 15000\)/)
  assert.match(app, /Date\.now\(\) - lastProbeAt >= 10 \* 60_000/)
  assert.match(app, /const metadata = new Map\(source\.models\.map/)
  assert.match(css, /--floating-panel-bg:rgba\(25,25,25,\.96\)/)
  assert.match(css, /--composer-popover-bg:var\(--floating-panel-bg\)/)
  assert.match(css, /\.picker\.model-picker\{width:284px;max-height:276px;padding:4px/)
  assert.match(app, /zh \? "模型设置" : "Model settings"/)
  assert.match(app, /compactCloudProviderDeployments\(normalizedModels, configured\.model\)/)
  assert.match(app, /class="provider-dialog deployment-library-dialog"/)
  // The search reads the provider's whole catalog: a model that is already
  // deployed still answers a query, marked as added.
  assert.match(app, /deploymentCandidates = normalizedDeploymentQuery[\s\S]*providerModelMatches\(model, normalizedDeploymentQuery\)\)\.slice\(0, 50\)/)
  assert.match(app, /const added = configuredModelIds\.has\(model\.id\)[\s\S]*disabled=\{added\}/)
  // A catalog entry that ships its own address is a hosted provider and asks for
  // its key; the one that asks for an address says so in its subtitle.
  assert.match(app, /advancedCloudProviders\.map[\s\S]*requiresEndpoint \? t\("Endpoint · credentials", "端点 · 凭证"\) : "API key"/)
  assert.match(panel, /class="provider-head-actions"/)
  // Provider names, variant labels, and placeholders follow the interface
  // language instead of showing both scripts at once.
  assert.match(app, /function localizedName\(value: \{ name: string; nameZh\?: string \} \| undefined, zh: boolean\)/)
  assert.match(app, /function configuredProviderName\(provider: Provider, catalog: ProviderCatalog \| null, zh: boolean\)/)
  assert.match(app, /candidate\.name === provider\.name \|\| candidate\.nameZh === provider\.name/)
  assert.match(app, /<b>\{localizedName\(provider, zh\)\}<\/b>/)
  assert.match(app, /provider\.variants\?\.map\(\(variant\) => localizedLabel\(variant, zh\)\)/)
  assert.match(app, /\{localizedLabel\(variant, zh\)\}/)
  assert.match(app, /let name = localizedName\(setupCatalogVariant, zh\) \|\| localizedName\(catalogProvider, zh\)/)
  assert.match(panel, /t\("Refresh models", "刷新模型"\)/)
  assert.match(app, /const refreshCatalog = async \(\) => \{[\s\S]*window\.shun\.providerCatalog\(true\)/)
  assert.match(app, /catalogRefreshing \? <LoaderCircle class="loading-spinner" \/> : <RotateCcw \/>/)
  assert.match(css, /\.settings-modal \.provider-head-actions\{flex:none;display:flex;align-items:center;gap:7px\}/)
  // A model ID field commits only while it still holds a value, so clearing it
  // to type a new ID no longer deletes the deployment row.
  assert.match(panel, /if \(next\.trim\(\)\) editModel\(model\.id, "id", next\)/)
  assert.match(app, /onBlur=\{\(\) => setModelIdDraft\(null\)\}/)
  assert.doesNotMatch(panel, /onInput=\{\(event\) => editModel\(model\.id, "id", event\.currentTarget\.value\)\}/)
})

test('execution strategy is explicit and defaults to balanced', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const settings = app.slice(app.indexOf('function SettingsPage'), app.indexOf('function PluginHub'))

  assert.match(app, /executionStrategy: "balanced"/)
  assert.match(settings, /Working style.*工作方式/)
  assert.match(settings, /\["fast", "balanced", "deliberate"\]/)
  assert.match(settings, /field\("executionStrategy", item\)/)
})

test('plugin hub exposes only implemented product capabilities', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/plugin-hub.css', import.meta.url), 'utf8'),
  ])
  const settings = app.slice(app.indexOf('function SettingsPage'), app.indexOf('function PluginHub'))

  assert.match(app, /mcpServers: Array\.isArray\(configured\.mcpServers\) \? configured\.mcpServers : \[\]/)
  assert.match(app, /plugins: Array\.isArray\(configured\.plugins\) \? configured\.plugins : \[\]/)
  assert.match(app, /skills: Array\.isArray\(configured\.skills\) \? configured\.skills : \[\]/)
  assert.match(app, /class=\{!showSchedules && showPlugins \? "active" : ""\}/)
  const sidebarNavStart = app.indexOf('<nav class="nav sidebar-utilities"')
  const sidebarNav = app.slice(sidebarNavStart, app.indexOf('</nav>', sidebarNavStart))
  assert.ok(sidebarNav.includes("zh ? '插件' : 'Plugins'"))
  assert.ok(!sidebarNav.includes('zh ? "已归档" : "Archived"'))
  assert.match(app, /showSchedules \? \([\s\S]*<ScheduledPage[\s\S]*: showPlugins \? \(\s*<PluginHub/)
  // One rail entry; Plugins and Skills are tabs inside the section, not rail entries.
  assert.doesNotMatch(sidebarNav, /zh \? "技能" : "Skills"/)
  assert.match(app, /plugin-hub-tabs[\s\S]*t\("Plugins", "插件"\)[\s\S]*t\("Skills", "Skill"\)/)
  // One page, two states of the same thing: what you have, then what you can add.
  assert.match(app, /installedPlugins = searchedPlugins\.filter\(\(plugin\) => plugin\.installed\)/)
  assert.match(app, /availablePlugins = searchedPlugins\.filter\(\(plugin\) => !plugin\.installed\)/)
  assert.doesNotMatch(app, /Plugins that ship with Shun|plugin-hub-filters/)
  // One grid for both sources keeps the two-per-line flow instead of each source
  // starting its own column.
  assert.match(app, /available = \[\s*\.\.\.availablePlugins\.map\(\(plugin\) => \(\{ kind: "plugin" as const, plugin \}\)\),\s*\.\.\.communityResults\.map\(\(entry\) => \(\{ kind: "community" as const, entry \}\)\),\s*\]/)
  assert.doesNotMatch(app.slice(app.indexOf('function PluginHub'), app.indexOf('function PluginLogo')), /plugin-publisher-row/)
  assert.match(app, /window\.shun\.skills\(value\)/)
  assert.doesNotMatch(app, /Available skills|可用 Skills/)
  assert.match(app, /skill-grid/)
  assert.match(app, /installedSkills\.map/)
  assert.match(app, /Agent Skills use the open SKILL\.md format and load progressively only when relevant/)
  assert.match(app, /Local Skill/)
  assert.match(app, /Project Skill/)
  assert.match(app, /Skill package/)
  assert.match(app, /From \$\{plugin\.name\} plugin/)
  assert.match(app, /editSkill\(skill, event\.currentTarget\.checked\)/)
  assert.match(app, /window\.shun\.createSkill/)
  assert.match(app, /window\.shun\.importSkills/)
  assert.match(app, /skillDialogDirty = skillDialog === "create"/)
  assert.match(app, /requestCloseSkillDialog = \(\) =>/)
  assert.match(app, /class="plugin-dialog-backdrop skill-editor-backdrop"/)
  // A plugin select is a Shun field rather than the browser's own control, and it
  // keeps the spacing and divider its sibling rows have.
  assert.match(app, /fastBrowserEnabled && <div class="plugin-connection-row plugin-enabled-row"><span><b>\{t\("Decision service", "决策服务"\)\}/)
  assert.match(app, /<span class="plugin-select-control"><select aria-label=\{t\("Decision service", "决策服务"\)\}/)
  assert.match(css, /\.plugin-select-control \{ position: relative; flex: 0 0 auto;/)
  assert.match(css, /\.plugin-select-control select \{ appearance: none;/)
  assert.match(css, /\.plugin-select-control > svg \{ position: absolute;/)
  assert.match(css, /\.plugin-connection-row small \{ max-width: min\(285px,100%\);/)
  assert.match(app, /skillDiscardOpen && <div class="skill-discard-backdrop"/)
  assert.match(app, /Discard unsaved changes\?/)
  assert.doesNotMatch(app, /skillDialog === "create" && <div class="plugin-dialog-backdrop" onPointerDown=/)
  assert.doesNotMatch(app, /skillDialog === "detail" && skillDocument && <div class="plugin-dialog-backdrop" onPointerDown=/)
  assert.match(app, /window\.shun\.installSkillPackage/)
  assert.match(app, /window\.shun\.updateSkill/)
  assert.match(app, /window\.shun\.removeSkill/)
  assert.match(app, /aria-label=\{toggleLabel\}/)
  assert.doesNotMatch(app, /skill\.enabled \? t\("On", "已开启"\)/)
  assert.doesNotMatch(app, /Skills are focused workflows supplied by installed plugins/)
  assert.match(app, /plugin-dialog/)
  // A catalog with no last page: the section says how much exists and the reader
  // asks for the next window instead of the app downloading everything.
  assert.match(app, /const STORE_PAGE_SIZE = 20;/)
  assert.match(app, /storeResults\.length < storeTotal[\s\S]*loadMoreStore\(\)/)
  assert.match(app, /searchPluginMarketplace\(storeQuery, \{ limit: STORE_PAGE_SIZE, offset: storeResults\.length \}\)/)
  assert.match(app, /window\.shun\.plugins\(value\)/)
  assert.match(app, /window\.shun\.pluginConnection\(plugin\.id\)/)
  assert.match(app, /window\.shun\.connectPlugin\(plugin\.id/)
  assert.match(app, /Personal Access Token/)
  assert.match(app, /authorizationExpanded && selected\.id === "figma"/)
  assert.match(app, /authorizationExpanded && selected\.id === "render"/)
  assert.match(app, /authorizationExpanded && selected\.id === "cloudflare"/)
  assert.match(app, /selected\.id === "godot"[\s\S]*local Godot 4 editor CLI/)
  assert.match(app, /icon === "gmail"\) return <GmailLogo \/>/)
  assert.match(app, /icon === "ios"\) return <IosSimulatorLogo \/>/)
  assert.match(app, /icon === "godot"\) return <GodotLogo \/>/)
  assert.doesNotMatch(app, /icon === "gmail"[^;]*<Mail/)
  assert.doesNotMatch(app, /icon === "ios"[^;]*<Smartphone/)
  assert.doesNotMatch(app, /icon === "godot"[^;]*<Gamepad2/)
  assert.match(app, /credentialPlugin = selected\.connector\.auth === "pat" \|\| selected\.connector\.auth === "oauth" \|\| selected\.connector\.auth === "api-key"/)
  assert.match(app, /selected\.id === "gmail"[\s\S]*OAuth desktop client JSON/)
  assert.match(app, /gmailOAuthClient\.trim\(\)/)
  // Gmail authorizes with the host's own client when the build ships one, and
  // falls back to the user's pasted desktop client when it does not.
  assert.match(app, /hostAuthorization = selected\.connector\.authorizeLabel/)
  assert.match(app, /hostAuthorization && !gmailOwnClient/)
  assert.match(app, /setGmailOwnClient\(true\)/)
  assert.match(app, /gmailOAuthClient\.trim\(\) \|\| undefined/)
  assert.match(app, /\(selected\.id === "gmail" && !gmailOAuthClient\.trim\(\) && !hostAuthorization\)/)
  assert.match(app, /\(!connectionState\?\.connected \|\| !credentialPlugin \|\| authorizationExpanded\) && <footer>/)
  assert.match(app, /setEditingAuthorization\(selected\.id\)/)
  assert.match(app, /GitHub CLI login/)
  assert.match(app, /connectionState\.status === "error" \|\| connectionState\.status === "unavailable"/)
  assert.doesNotMatch(app, /connectionState\?\.message && !connectionState\.connected/)
  assert.match(app, /removable = selected\.source !== "builtin"/)
  assert.match(app, /remove = \(plugin: PluginState\) => \{\s*if \(plugin\.source === "builtin"\) return;/)
  assert.match(app, /hasPluginActions = Boolean\(installation\) \|\| removable/)
  assert.doesNotMatch(app, /plugin-remove-package/)
  assert.doesNotMatch(app, /Open the plugin in the current task workspace/)
  assert.match(css, /\.plugin-dialog-menu button \{[^}]*white-space: nowrap;/)
  // The dialog keeps one footer: notes on the left, every action on the right, so no lone button
  // floats in a band of its own.
  assert.match(css, /\.plugin-dialog-footer-actions \{[^}]*justify-content: flex-end;/)
  assert.match(css, /\.plugin-dialog-footer-notes small \{[^}]*text-overflow: ellipsis;/)
  assert.match(app, /class="plugin-dialog-footer"[\s\S]*class="plugin-dialog-footer-actions"/)
  assert.doesNotMatch(app, /plugin-view-open-actions/)
  assert.match(app, /<footer>\{selected\.connector\.setupUrl[\s\S]*Setup guide/)
  assert.doesNotMatch(app, /<footer><span \/>\{selected\.connector\.setupUrl/)
  assert.match(css, /\.plugin-dialog > footer \{[^}]*grid-template-columns: 1fr auto;/)
  assert.match(css, /\.plugin-dialog > footer a \{[^}]*padding: 0 10px 0 0;/)
  assert.doesNotMatch(app, /<footer><button class="plugin-danger"/)
  assert.match(app, /t\("Authorizing…", "授权中…"\)/)
  assert.match(app, /t\("Testing connection…", "正在测试连接…"\)/)
  assert.match(app, /<KeyRound \/>[\s\S]*t\("Update authorization", "更新授权"\)/)
  assert.doesNotMatch(app, /<ExternalLink \/>\{connectionState\?\.connected/)
  assert.doesNotMatch(app, /t\("Reconnect", "重新连接"\)/)
  assert.doesNotMatch(app, /Figma 尚未批准 Shun|Official remote MCP server|github-mcp-server/)
  assert.doesNotMatch(app.slice(app.indexOf('function PluginHub'), app.indexOf('function PluginLogo')), />\{t\("Test", "测试"\)\}</)
  assert.doesNotMatch(settings, /setTab\("plugins"\)|<PluginHub/)
  assert.doesNotMatch(app.slice(app.indexOf('function PluginHub'), app.indexOf('function PluginLogo')), /Personal plugins|Local plugin|plugin-search|plugin-add|Connect GitHub and Figma|Small-model friendly|Local MCP URL|Executable/)
  assert.match(css, /\.plugin-catalog-grid\s*\{[^}]*grid-template-columns:\s*1fr 1fr/)
  assert.match(css, /\.plugin-catalog-grid\s*\{[^}]*column-gap:\s*12px/)
  assert.match(css, /\.plugin-catalog-grid\s*\{[^}]*row-gap:\s*8px/)
  assert.match(css, /\.skill-grid\s*\{[^}]*gap:\s*4px 12px/)
  assert.match(css, /\.installed-section \.plugin-catalog-grid \{ padding-top: 13px; \}/)
  assert.match(css, /\.plugin-dialog-buttons \{[^}]*justify-self:end;/)
  assert.match(css, /\.plugin-store-updates,\.plugin-withdrawn-row \{[^}]*margin: 12px 0 0;/)
  assert.match(app, /<footer><span \/><div class="plugin-dialog-buttons">/)
  assert.match(css, /\.plugin-catalog-row\s*\{[^}]*padding: 8px;[^}]*background: color-mix\(in srgb,var\(--surface-2\) 42%,transparent\);/)
  assert.doesNotMatch(css, /\.plugin-catalog-row\s*\{[^}]*margin: 0 -8px;/)
  assert.match(css, /\.chrome-glyph\s*\{[^}]*width: 22px;[^}]*conic-gradient\([^}]*#ea4335[^}]*#fbbc04[^}]*#34a853/)
  assert.match(css, /\.chrome-glyph:before\s*\{[^}]*inset: 5px;[^}]*border: 1\.5px solid #fff;[^}]*background: #4285f4/)
  assert.doesNotMatch(css, /\.chrome-glyph:after/)
  assert.match(css, /\.skill-row \{[^}]*padding: 8px;[^}]*background: color-mix\(in srgb,var\(--surface-2\) 42%,transparent\);/)
  assert.doesNotMatch(css, /\.skill-row \{[^}]*margin: 0 -8px;/)
  assert.match(css, /\.skill-discard-backdrop \{[^}]*z-index:190;/)
  assert.match(css, /\.skill-discard-dialog button\.danger \{[^}]*background:#a8424c;[^}]*color:#fff;/)
  assert.match(css, /\.plugin-dialog\s*\{[^}]*width:\s*min\(430px/)
  assert.match(css, /\.plugin-auth-state\s*\{[^}]*max-width:\s*176px/)
  assert.match(css, /\.plugin-auth-state > span\s*\{[^}]*text-overflow:\s*ellipsis/)
  // Tabs are destinations on the toolbar's own hairline, not buttons in a box.
  assert.match(css, /\.plugin-hub-tabs button\.active \{[^}]*color: var\(--text-1\);[^}]*font-weight: 560;/)
  assert.match(css, /\.plugin-hub-tabs button\.active:after \{[^}]*background: var\(--text-1\);/)
  assert.doesNotMatch(css, /\.plugin-hub-tabs \{[^}]*border: 1px solid/)
  assert.match(css, /\.plugin-hub-toolbar \{[^}]*height: 48px;[^}]*border-bottom: 1px solid var\(--border-1\);/)
  assert.match(css, /\.plugin-hub-actions \{[^}]*margin-left: auto;/)
  assert.match(css, /\.installed-section \.plugin-catalog-grid \{ padding-top: 13px; \}/)
  assert.match(css, /\.plugin-hub-search \{[^}]*height: 38px;[^}]*border-radius: 19px;/)
  assert.doesNotMatch(app, /mcpServers: \[\],\s*\n\s*\}\);/)
})

test('scheduled task controls stay bounded and use one polished product picker language', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/schedule-page.css', import.meta.url), 'utf8'),
  ])
  const editor = app.slice(app.indexOf('function ScheduleEditor'), app.indexOf('function scheduleStatus'))
  const taskPicker = app.slice(app.indexOf('function ScheduleTaskPicker'), app.indexOf('function scheduleTaskLocation'))

  assert.doesNotMatch(editor, /<select/)
  assert.match(editor, /<ScheduleTaskPicker/)
  assert.match(editor, /<ScheduleSelect label=/)
  assert.match(editor, /<ScheduleTimeControl mode="time"/)
  assert.match(taskPicker, /sort\(\(a, b\) => b\.updatedAt - a\.updatedAt\)/)
  assert.match(taskPicker, /searchLimit = 18, recentLimit = 6/)
  assert.match(taskPicker, /task\.title === 'New task' && !hasTaskMessages\(task\)/)
  assert.match(taskPicker, /Recent conversations/)
  assert.match(taskPicker, /visible = matching\.slice\(0, normalized \? searchLimit : recentLimit \+ 2\)/)
  assert.match(taskPicker, /Search tasks or projects/)
  assert.match(css, /\.schedule-task-results\{max-height:252px;/)
  assert.match(css, /\.schedule-task-section\{display:block;padding:8px 8px 4px;/)
  assert.match(css, /\.schedule-choice-trigger>svg,[^}]*width:14px;height:14px;/)
  assert.match(css, /input::-webkit-calendar-picker-indicator\{[^}]*opacity:0;/)
})

test('every loading circle uses the single global animated loading indicator', async () => {
  const [app, index, css, refine, updateCss] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/index.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/loading.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/app-update.css', import.meta.url), 'utf8'),
  ])
  const loaders = app.match(/<LoaderCircle\b[^>]*>/g) || []
  const directLoaders = loaders.filter((loader) => /class="[^"]*loading-spinner/.test(loader))

  assert.ok(loaders.length > 0)
  assert.equal(loaders.length - directLoaders.length, 1)
  assert.match(app, /<span class="task-spinner loading-spinner"[^>]*>\s*<LoaderCircle aria-hidden="true" \/>/)
  assert.match(index, /import '\.\/loading\.css'/)
  assert.match(css, /\.loading-spinner[\s\S]*animation:\s*shun-loading-spin[^;]*infinite\s*!important/)
  assert.match(css, /animation:\s*shun-loading-spin 1\.4s linear infinite !important/)
  assert.doesNotMatch(refine, /@keyframes task-spin\b|\.task-spinner svg\{[^}]*animation/)
  assert.doesNotMatch(updateCss, /@keyframes task-spin\b|animation:\s*task-spin\b/)
})

test('global toasts provide compact reusable feedback above modal surfaces', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])

  assert.match(app, /<ToastViewport items=\{toasts\} \/>/)
  assert.match(app, /notify=\{notify\}/)
  assert.match(app, /aria-live="polite"/)
  assert.match(css, /Global feedback is a solid inverted chip:[^\n]*/) 
  // Solid and monochrome: the reference toast's weight without leaving Shun's color family.
  assert.match(css, /\.app-toast\{--toast-surface:#efefef;--toast-ink:#161616;[^}]*height:38px;[^}]*border-radius:11px;[^}]*background:var\(--toast-surface\);color:var\(--toast-ink\);[^}]*display:flex;[^}]*animation:toast-arrive/)
  assert.doesNotMatch(css, /\.app-toast\{[^}]*backdrop-filter/)
  assert.doesNotMatch(css, /\.app-toast(?:\.success|\.error) \{color:#/)
  assert.match(css, /\.app-toast b\{flex:none;color:inherit;font-size:12px/)
  assert.match(css, /:root\[data-theme="light"\] \.app-toast\{--toast-surface:#1b1b1b;--toast-ink:#f5f5f5/)
  assert.match(css, /\.toast-viewport\{[^}]*position:fixed;[^}]*z-index:240;[^}]*top:60px;[^}]*left:264px;[^}]*right:0;[^}]*align-items:center/)
  assert.match(css, /\.shell\.sidebar-collapsed>\.toast-viewport\{left:0\}/)
  assert.match(css, /@media\(max-width:1000px\) and \(min-width:761px\)\{\.toast-viewport\{left:220px\}/)
  assert.match(css, /@media\(max-width:760px\)\{\.toast-viewport,\.shell\.sidebar-collapsed>\.toast-viewport\{left:0\}/)
  assert.doesNotMatch(css, /@media\(max-width:680px\)\{\.toast-viewport\{top:/)
  assert.doesNotMatch(app, /aria-label="Dismiss"/)
  assert.match(app, /class="toast-copy"/)
  assert.doesNotMatch(css, /\.app-toast\{[^}]*backdrop-filter/)
  assert.match(css, /\.app-toast \.toast-copy\{[^}]*white-space:nowrap/)
})

test('message copy actions report clipboard success and failure through global toasts', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')

  assert.match(app, /async function copyText\(value: string\)/)
  assert.match(app, /await navigator\.clipboard\.writeText\(value\)/)
  assert.match(app, /notify\(\{ tone: "success", title: zh \? "已复制" : "Copied" \}\)/)
  assert.match(app, /notify\(\{ tone: "error", title: zh \? "复制失败" : "Copy failed" \}\)/)
  assert.match(app, /<TaskHistory[\s\S]*copyText=\{copyText\}/)
  assert.match(app, /onClick=\{\(\) => void copyText\(turn\.content\)\}/)
  assert.match(app, /if \(last\) void copyText\(last\.content\)/)
})

test('model defaults select provider-owned deployments without duplicating their limits', async () => {
  const [app, runtime, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('./agent-runtime.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])
  const start = app.indexOf('{tab === "model" && active && <section>')
  const end = app.indexOf('{tab === "appearance"', start)
  const panel = app.slice(start, end)

  assert.ok(start > -1 && end > start)
  assert.match(app, /t\("Model defaults", "模型默认项"\)/)
  assert.match(panel, /Providers define deployments; this page only chooses which one to use\./)
  assert.match(panel, /Read-only here\. Context and output limits are edited under Providers\./)
  assert.doesNotMatch(panel, /editModel\(/)
  assert.doesNotMatch(panel, /type="checkbox"/)
  assert.match(panel, /class="always-on"/)
  assert.match(runtime, /setAutoCompactionEnabled\(true\)/)
  assert.match(css, /Provider pages define deployments; model defaults only select and consume them\./)
})

test('user messages share the composer surface', async () => {
  const [css, messageLayout, markdownCss] = await Promise.all([
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/message-layout.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/trace-polish.css', import.meta.url), 'utf8'),
  ])

  assert.match(css, /\.user \.body\{border-color:var\(--composer-border\);background:var\(--composer-bg\)/)
  assert.match(css, /\.feed article\.user\{margin-bottom:40px\}/)
  assert.match(messageLayout, /\.user \.copy img\{display:block;width:auto;height:auto;max-width:min\(100%,360px\)/)
  assert.match(messageLayout, /\.user \.copy ul,\.user \.copy ol\{--user-list-indent:/)
  assert.match(messageLayout, /li:has\(>input\[type="checkbox"\]:first-child\)\{list-style:none\}/)
  assert.match(messageLayout, /margin-inline:calc\(0px - var\(--user-list-indent\)\) calc\(var\(--user-list-indent\) - 13px\)/)
  assert.match(markdownCss, /\.copy \.code-shell pre\{margin:0;padding:11px 13px;/)
})

test('completed responses do not expose task forking', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  assert.doesNotMatch(app, /GitFork|Fork task here|从这里派生任务|name: "\/fork"/)
})

test('native fullscreen removes the macOS traffic-light inset from sidebar controls', async () => {
  const [main, preload, app, css, rendererEntry] = await Promise.all([
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('../preload/index.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/index.tsx', import.meta.url), 'utf8'),
  ])

  assert.match(main, /window\.on\('enter-full-screen', sendWindowState\)/)
  assert.match(main, /window\.on\('leave-full-screen', sendWindowState\)/)
  assert.match(preload, /windowState: \(\) => ipcRenderer\.invoke\('window:state'\)/)
  assert.match(app, /fullscreen \? "window-fullscreen" : ""/)
  // The macOS traffic-light gutter is a platform fact: Windows and Linux keep the
  // small inset, macOS reserves the control row unless it is fullscreen.
  assert.equal(rendererPlatform('MacIntel'), 'mac')
  assert.equal(rendererPlatform('Win32'), 'windows')
  assert.equal(rendererPlatform('Linux x86_64'), 'linux')
  assert.equal(rendererPlatform(undefined), 'linux')
  assert.match(rendererEntry, /document\.documentElement\.dataset\.platform = rendererPlatform\(navigator\.platform\)/)
  assert.match(css, /:root\{--sidebar-toggle-left:19px;--sidebar-title-gutter:60px\}/)
  assert.match(css, /:root\[data-platform="mac"\]\{--sidebar-toggle-left:84px;--sidebar-title-gutter:130px\}/)
  assert.match(css, /:root\[data-platform="mac"\] \.window-fullscreen\{--sidebar-toggle-left:19px\}/)
  assert.match(css, /\.sidebar-toggle\{position:absolute;z-index:3;top:10px;left:var\(--sidebar-toggle-left\)\}/)
  assert.match(css, /\.sidebar-reveal\{position:absolute;z-index:12;top:10px;left:var\(--sidebar-toggle-left\)\}/)
  assert.match(css, /\.sidebar-collapsed \.stage>header\{padding-left:var\(--sidebar-title-gutter\)\}/)
  assert.match(css, /\.window-fullscreen\.sidebar-collapsed \.stage>header\{padding-left:60px\}/)
  assert.doesNotMatch(css, /left:84px\}/)
})

test('a queued prompt waits only for its own task, not for another active tab', () => {
  const active = { 'task-a': 'run-a' }
  const queue = [
    { id: 'queued-a', taskId: 'task-a', text: 'follow up A' },
    { id: 'queued-b', taskId: 'task-b', text: 'start B' },
  ]
  assert.equal(nextRunnablePrompt(queue, active)?.id, 'queued-b')
})

test('successful conversational Skill mutations invalidate the slash-palette catalog immediately', async () => {
  for (const name of ['skill_create', 'skill_update', 'skill_install', 'skill_remove']) {
    assert.equal(toolChangesSkillCatalog({ name, state: 'done' }), true)
    assert.equal(toolChangesSkillCatalog({ name, state: 'running' }), false)
    assert.equal(toolChangesSkillCatalog({ name, state: 'error' }), false)
  }
  assert.equal(toolChangesSkillCatalog({ name: 'skill_search', state: 'done' }), false)

  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  assert.match(app, /toolChangesSkillCatalog\(event\.tool\)[\s\S]*setSkillCatalogRevision/)
  assert.match(app, /settings\.mcpServers, skillCatalogRevision\]/)
  assert.match(app, /onSkillsChanged=\{\(\) => setSkillCatalogRevision/)
  assert.match(app, /refreshSkills = async \(\) => \{[\s\S]*setSkills\(await window\.shun\.skills\(value\)\);[\s\S]*onSkillsChanged\(\)/)
})

test('queued prompt dispatch reserves a task before renderer state commits', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  assert.match(app, /queueReservations = useRef\(new Set<string>\(\)\)/)
  assert.match(app, /nextRunnablePrompt\(queued.filter\(item => !taskActions.current.has\(item.taskId\) && !tasks.find\(task => task.id === item.taskId\)\?\.assistantPaused\), \{ \.\.\.reserved, \.\.\.runningByTask \}\)/)
  assert.ok(app.indexOf('queueReservations.current.add(next.taskId)') < app.indexOf('runPrompt(next.text, target.turns', app.indexOf('queueReservations.current.add(next.taskId)')))
})

test('local paths in answers open through the system without attachment import', async () => {
  const [app, preload, main, capabilities, pluginHost] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../preload/index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./capabilities.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/plugin-view-host.tsx', import.meta.url), 'utf8'),
  ])
  assert.match(app, /async function openConversationLocalPath\(path: string\)/)
  const openLocal = app.slice(app.indexOf('  async function openConversationLocalPath('), app.indexOf('  async function openBrowserPreview('))
  assert.match(openLocal, /await window\.shun\.openLocalPath\(path\)/)
  assert.doesNotMatch(openLocal, /importAttachments|openAttachmentPreview|pluginViews/)
  assert.match(app, /localPathCandidate\(source\)/)
  assert.match(app, /markdownLocalPathCandidate\(anchor\.getAttribute\('href'\) \|\| '', workspace\)/)
  assert.match(app, /event\.preventDefault\(\)[\s\S]*event\.stopPropagation\(\)[\s\S]*openLocalPath\(path\)/)
  assert.match(app, /if \(part === '\.\.'\)[\s\S]*if \(!relative\.length\) return ''/)
  assert.match(preload, /openLocalPath: path => ipcRenderer\.invoke\('local-path:open', path\)/)
  assert.match(preload, /describeLocalPath: \(path, workspace\) => ipcRenderer\.invoke\('local-path:describe', path, workspace\)/)
  assert.match(main, /ipcMain\.handle\('local-path:open'/)
  assert.match(main, /ipcMain\.handle\('local-path:describe'/)
  assert.match(main, /target\.kind === 'file'[\s\S]*shell\.showItemInFolder\(target\.path\)/)
  assert.match(app, /className = "local-file-link"[\s\S]*localPathDisplayName\(localPath\)[\s\S]*pre\.replaceWith\(link\)/)
  assert.match(pluginHost, /event: 'file\.open'[\s\S]*payload: fileSelection/)
  assert.match(capabilities, /visible label is only the file or folder name/)
})

test('task plugin views stay task-scoped and a project keeps its rail on an empty task', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  // Searching is an overlay over the task surface, so it must not collapse the rail and view under it.
  assert.match(app, /const taskSurfaceVisible = !showPlugins && !showSchedules && !showArchived && !showRemote && !showSettings;/)
  assert.doesNotMatch(app, /const taskSurfaceVisible = [^\n]*!searching/)
  // What a project always has belongs to the project and not to the reply: asking
  // a task for a first message before its files and Git appeared was the rail
  // blinking into place on every new task.
  assert.doesNotMatch(app, /const taskSurfaceVisible = [^\n]*turns\.length > 0/)
  assert.match(app, /const activePluginView = taskSurfaceVisible \? boundPluginView : undefined/)
  assert.match(app, /const pluginViewRailVisible = Boolean\(pluginRailViews\.length && taskSurfaceVisible\)/)
  assert.match(app, /\{activePluginView && <PluginViewHost/)
  assert.match(app, /\{pluginViewRailVisible && <nav class="plugin-view-activity"/)
})

test('development plugin reloads replace every open view without a restart or digest gate', async () => {
  const [app, main, runtimeAssets, pluginHost] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./plugin-runtime-assets.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/plugin-view-host.tsx', import.meta.url), 'utf8'),
  ])
  const reloadHandler = main.slice(main.indexOf("ipcMain.handle('plugins:package-reload'"), main.indexOf("ipcMain.handle('plugins:package-remove'"))
  const refreshViews = app.slice(app.indexOf('async function refreshPluginViewsForPackage'), app.indexOf('async function openPluginView'))
  assert.match(reloadHandler, /pluginPackages\.reload[\s\S]*reason: 'reload'[\s\S]*plugin:package-changed/)
  assert.match(app, /onPluginPackage\([\s\S]*refreshPluginViewsForPackage\(pluginId, next\)/)
  assert.match(refreshViews, /Object\.entries\(pluginViewSessionsRef\.current\)[\s\S]*openPluginView\([\s\S]*closePluginView\(previous\.accessToken\)/)
  assert.match(refreshViews, /const replacement = await window\.shun\.openPluginView\([\s\S]*closePluginView\(previous\.accessToken\)/)
  assert.match(pluginHost, /<iframe key=\{view\.accessToken\}/)
  assert.match(runtimeAssets, /if \(asset\.developmentPath\)[\s\S]*return asset\.developmentPath[\s\S]*if \(await cached\(asset\)\)/)
})

test('running-task messages follow the immediate default and modifiers explicitly queue', async () => {
  const [app, main, preload] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('../preload/index.ts', import.meta.url), 'utf8'),
  ])

  assert.match(app, /if \(running\) \{\s*if \(immediate\)[\s\S]*setQueued/)
  assert.match(app, /submit\(!\(e\.metaKey \|\| e\.ctrlKey\) && settings\.sendWhileRunning !== 'queue'\)/)
  // The sidebar is one keystroke away in both directions, beside the other
  // window-level shortcuts rather than behind a control the person has to aim at.
  assert.match(app, /e\.key\.toLowerCase\(\) === "b"\s*\)\s*\{[\s\S]{0,120}setSidebarOpen\(\(open\) => !open\)/)
  assert.doesNotMatch(app, /Enter to queue|⌘\/Ctrl\+Enter 立即发送/)
  assert.match(app, /class="queue-send-now"[\s\S]{0,400}onClick=\{\(\) => sendNow\(item\)\}/)
  assert.match(app, /class="queue-edit"[\s\S]{0,400}onClick=\{\(\) => edit\(item\)\}/)
  // The row belongs to whoever is looking at it: this window's own queue hands it
  // this window's own handlers.
  assert.match(app, /sendNow=\{sendQueuedNow\}/)
  assert.match(app, /edit=\{editQueuedPrompt\}/)
  assert.match(app, /function editQueuedPrompt[\s\S]*hasDraft[\s\S]*setText\(item\.text\)/)
  assert.match(app, /window\.shun\.interrupt\(request\)/)
  assert.match(app, /window\.shun\.activeRuns\(\)/)
  assert.match(app, /window\.shun\.onRunState/)
  assert.match(app, /setRunningByTask\(\(active\) => applyAgentRunState\(active, state\)\)/)
  assert.doesNotMatch(app, /event\.type === "done"[\s\S]{0,900}setRunningByTask/)
  assert.match(app, /submission\.then\(\(result\) => \{[\s\S]*if \(result\.accepted\) return;[\s\S]*setQueued/)
  assert.match(preload, /activeRuns: \(\) => ipcRenderer\.invoke\('agent:active-runs'\)/)
  assert.match(preload, /run: \(req: AgentRequest\) => ipcRenderer\.invoke\('agent:run', req\)/)
  assert.match(preload, /ipcRenderer\.on\('agent:run-state'/)
  assert.match(main, /ipcMain\.handle\('agent:active-runs', \(\) => taskRuns\.snapshot\(\)\)/)
  assert.match(main, /publishAgentRunState\(\{ taskId: sessionId, runId: req\.id, active: true \}\)/)
  assert.match(main, /taskRuns\.release\(sessionId, req\.id\)[\s\S]*publishAgentRunState\(\{ taskId: sessionId, runId: req\.id, active: false \}\)/)
  assert.doesNotMatch(main, /This task is already running/)
  assert.match(preload, /interrupt: req => ipcRenderer\.invoke\('agent:interrupt', req\)/)
  const handler = main.slice(main.indexOf("ipcMain.handle('agent:interrupt'"), main.indexOf("ipcMain.handle('agent:revise'"))
  assert.ok(handler.indexOf('await stopActiveTaskRun(req.taskId)') < handler.indexOf('startAgentRun(req, event.sender)'))
})

test('queued status stays below composer and context popovers', async () => {
  const [css, interaction] = await Promise.all([
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/interaction-fix.css', import.meta.url), 'utf8'),
  ])

  assert.match(css, /\.queue\{position:absolute;z-index:0;/)
  assert.match(interaction, /\.context-strip\{position:relative;z-index:1;/)
  assert.match(interaction, /\.composer\{position:relative;z-index:2\}/)
})

test('editing a user message confirms workspace rewind and starts a conversation revision', async () => {
  const [app, main, runtime] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./agent-runtime.ts', import.meta.url), 'utf8'),
  ])

  assert.match(app, /revisionPreview\(task\.id, messageId, task\.workspace\)/)
  assert.match(app, /turns\.slice\(0, index\)/)
  assert.match(app, /kind: "revision", targetMessageId: messageId/)
  assert.match(app, /外部副作用[\s\S]*External side effects/)
  assert.match(app, /<FilePenLine \/>[\s\S]*zh \? "编辑" : "Edit"/)
  assert.match(main, /conversationCheckpoints\.restore\(sessionId, req\.revision\.targetMessageId, cwd\)/)
  assert.match(runtime, /if \(options\.branchFrom\)[\s\S]*sessionManager\.branch[\s\S]*sessionManager\.resetLeaf/)
})

test('finishing one run preserves every other task run', () => {
  const active = { 'task-a': 'run-a', 'task-b': 'run-b' }
  assert.deepEqual(finishTaskRun(active, 'run-a'), { 'task-b': 'run-b' })
  assert.strictEqual(finishTaskRun(active, 'unknown'), active)
  assert.deepEqual(applyAgentRunState(active, { taskId: 'task-c', runId: 'run-c', active: true }), {
    ...active,
    'task-c': 'run-c',
  })
  assert.deepEqual(applyAgentRunState(active, { taskId: 'task-a', runId: 'run-a', active: false }), { 'task-b': 'run-b' })
  assert.strictEqual(applyAgentRunState(active, { taskId: 'task-a', runId: 'stale', active: false }), active)
})

test('background processes never keep the model-run spinner alive', () => {
  const background = {
    id: 'server-1', sessionId: 'task-a', createdByRunId: 'run-a', workspace: '/project', command: 'pnpm dev', label: 'dev server', state: 'running' as const,
    createdAt: 1, outputSeq: 0, outputBytes: 0, endpoints: ['http://localhost:5174'],
  }

  assert.equal(taskRunIsActive({}, 'task-a'), false)
  assert.equal(taskHasActiveBackground([background]), true)
  assert.equal(taskRunIsActive({ 'task-a': 'run-a' }, 'task-a'), true)
})

test('the environment popover follows the current task instead of aggregating other conversations', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/background-processes.css', import.meta.url), 'utf8'),
  ])

  assert.match(app, /backgrounds = backgroundByTask\[currentId\] \|\| \[\]/)
  assert.match(app, /activeBackgroundCount = backgrounds\.filter/)
  assert.match(app, /<EnvironmentPanel[\s\S]*items=\{backgrounds\}/)
  assert.match(app, /ref=\{environmentTrigger\}[\s\S]*trigger=\{environmentTrigger\.current\}/)
  assert.match(app, /environmentPopoverPosition\(trigger\)[\s\S]*rect\.right - width[\s\S]*viewportPadding/)
  assert.match(app, /repository=\{repository\}[\s\S]*changeCount=\{repository\?\.files\.length \?\? changeCount\}[\s\S]*attachments=\{task\?\.attachments \|\| \[\]\}/)
  assert.match(app, /Current task environment/)
  assert.doesNotMatch(app, /allBackgrounds/)
  assert.doesNotMatch(app, /sources=\{environmentSources\}/)
  assert.match(app, /\{attachments\.length > 0 && <>/)
  assert.match(app, /class="environment-source"[\s\S]*<AttachmentThumbnail item=\{attachment\} className="environment-source-thumb"/)
  assert.match(app, /environment-source-copy[\s\S]*attachmentLabel\(attachment\)[\s\S]*formatAttachmentSize\(attachment\.size\)/)
  assert.match(app, /function AttachmentThumbnail[\s\S]*previewAttachment\(item\.taskId, item\.id, 1, 'model'\)/)
  assert.match(app, /environment-context\$\{activeItems\.length > 0 \? ' has-processes' : ''\}/)
  assert.doesNotMatch(app, /browserByTask|Chrome sessions|Chrome 会话|browser-session/)
  assert.match(css, /\.environment-context/)
  assert.match(css, /\.background-manager \{[\s\S]*grid-template-rows: 40px minmax\(0, 1fr\);/)
  assert.match(css, /\.background-manager \{[\s\S]*position: fixed;/)
  assert.doesNotMatch(css, /\.background-manager \{[^}]*right:\s*(?:18|8)px/)
  assert.match(css, /\.background-manager > header \{[\s\S]*height: 40px;/)
  assert.match(css, /\.background-manager-list \{[\s\S]*padding: 2px 7px 7px;/)
  assert.match(css, /\.environment-context \{\s*padding: 0;/)
  assert.match(css, /\.environment-context\.has-processes[\s\S]*border-bottom:/)
  assert.doesNotMatch(css, /\.environment-context \{[^}]*border-bottom:/)
  assert.match(css, /\.environment-sources/)
  assert.match(css, /\.environment-sources \.environment-source-thumb \{[\s\S]*width: 40px;[\s\S]*height: 36px;/)
  assert.match(css, /\.environment-sources \.environment-source-thumb img \{[\s\S]*object-fit: cover;/)
  assert.match(css, /\.environment-context > button:hover,[\s\S]*background: var\(--sidebar-hover-bg\)/)
  assert.match(css, /\.background-process:hover,[\s\S]*background: var\(--sidebar-hover-bg\)/)
  assert.doesNotMatch(css, /\.browser-session/)
  assert.doesNotMatch(css, /background: var\(--hover-bg\)/)
  assert.doesNotMatch(css, /var\(--hover-bg,\s*#[0-9a-f]+\)/i)
})

test('workspace change counts never leak into standalone drafts', () => {
  assert.equal(visibleWorkspaceChangeCount(undefined, 22, 8), 0)
  assert.equal(visibleWorkspaceChangeCount('', 22, 8), 0)
  assert.equal(visibleWorkspaceChangeCount('/project', 22, 8), 22)
  assert.equal(visibleWorkspaceChangeCount('/project', undefined, 8), 8)
})

test('streaming follows without fighting user scrolling and resumes near the latest content', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])

  assert.equal(feedScrollModeAfterScroll('follow-bottom', { programmatic: true, direction: 'forward', nearEnd: true, streaming: false }), 'follow-bottom')
  assert.equal(feedScrollModeAfterScroll('follow-stream', { programmatic: true, direction: 'backward', nearEnd: false, streaming: true }), 'follow-stream')
  assert.equal(feedScrollModeAfterScroll('follow-stream', { programmatic: false, direction: 'backward', nearEnd: true, streaming: true }), 'free')
  assert.equal(feedScrollModeAfterScroll('follow-stream', { programmatic: false, direction: 'forward', nearEnd: false, streaming: true }), 'follow-stream')
  assert.equal(feedScrollModeAfterScroll('free', { programmatic: false, direction: 'forward', nearEnd: false, streaming: true }), 'free')
  assert.equal(feedScrollModeAfterScroll('free', { programmatic: false, direction: 'forward', nearEnd: true, streaming: true }), 'follow-stream')
  assert.equal(feedScrollModeAfterScroll('free', { programmatic: false, direction: 'forward', nearEnd: true, streaming: false }), 'follow-bottom')
  assert.equal(feedScrollModeAfterScroll('free', { programmatic: false, direction: 'none', nearEnd: true, streaming: true }), 'free')
  assert.equal(feedIsNearEnd({ scrollTop: 952, scrollHeight: 2_000, clientHeight: 1_000, threshold: 48 }), true)
  assert.equal(feedIsNearEnd({ scrollTop: 951, scrollHeight: 2_000, clientHeight: 1_000, threshold: 48 }), false)
  // A feed following an end keeps following it when the composer grows, whichever
  // of the two following modes it is in; only a feed that is neither following nor
  // resting at the end is left alone.
  assert.equal(feedFollowsDockGrowth({ mode: 'follow-bottom', atEnd: false }), true)
  assert.equal(feedFollowsDockGrowth({ mode: 'follow-stream', atEnd: false }), true)
  assert.equal(feedFollowsDockGrowth({ mode: 'free', atEnd: true }), true)
  assert.equal(feedFollowsDockGrowth({ mode: 'free', atEnd: false }), false)
  // And the verdict is read *before* the space the box clears changes: the padding
  // a taller box buys is itself the gap the near-end test reads, so asked
  // afterwards the composer covers the line it has just pushed under itself.
  const following = app.indexOf('const following = Boolean(feedNode) && Boolean(previous) && feedFollowsDockGrowth({')
  assert.ok(following > 0 && following < app.indexOf('style.setProperty("--dock-height"'), 'the following verdict is read before the space it clears changes')
  assert.equal(streamedFeedIsCaughtUp({ latestBottom: 784, composerTop: 760, revealGap: 24, threshold: 48 }), true)
  assert.equal(streamedFeedIsCaughtUp({ latestBottom: 785, composerTop: 760, revealGap: 24, threshold: 48 }), false)
  assert.equal(streamedFeedScrollTop({ scrollTop: 200, latestBottom: 700, composerTop: 760, revealGap: 24, maxScrollTop: 1_000 }), 200)
  assert.equal(streamedFeedScrollTop({ scrollTop: 200, latestBottom: 750, composerTop: 760, revealGap: 24, maxScrollTop: 1_000 }), 214)
  assert.equal(streamedFeedScrollTop({ scrollTop: 980, latestBottom: 800, composerTop: 760, revealGap: 24, maxScrollTop: 1_000 }), 1_000)
  const turns = [
    { id: 'user-1', role: 'user' as const, content: 'prompt' },
    { id: 'run-1', role: 'assistant' as const, content: '', phase: 'Thinking' },
  ]
  assert.equal(runningTurnAnchorId(turns, 'run-1'), 'user-1')
  assert.equal(runningTurnAnchorId(turns, 'missing'), 'missing')
  assert.match(app, /const feedAnchorGap = 35/)
  assert.match(app, /feedStreamRevealGap = 24/)
  assert.match(app, /feedScrollResumeThreshold = 48/)
  assert.match(app, /pendingScrollTurn\.current = userId \|\| runId/)
  assert.match(app, /feedScrollMode\.current = 'follow-stream'/)
  assert.match(app, /runLayoutTask\.current = target\.id/)
  assert.match(app, /runLayoutTask\.current === feedKey \? "run-anchored"/)
  assert.match(app, /runningTurnAnchorId\(next\.turns, activeRun\)/)
  assert.match(app, /anchorTop - feedTop - feedAnchorGap/)
  assert.match(app, /Math\.abs\(node\.scrollTop - target\) < 2/)
  assert.match(app, /streamedFeedScrollTop\(\{/)
  assert.match(app, /latest\.getBoundingClientRect\(\)\.bottom/)
  assert.match(app, /composerEdge\.getBoundingClientRect\(\)\.top/)
  assert.match(app, /settlingScrollTurn\.current = event\.id/)
  assert.match(app, /new ResizeObserver\(follow\)/)
  assert.doesNotMatch(app, /onWheel=\{[\s\S]*feedScrollMode\.current = 'free'/)
  assert.doesNotMatch(app, /onTouchStart=\{[\s\S]*feedScrollMode\.current = 'free'/)
  assert.match(app, /streamedFeedIsCaughtUp\(\{/)
  assert.match(app, /direction,[\s\S]*nearEnd,[\s\S]*streaming: Boolean\(feedRunning\)/)
  assert.match(app, /\}, \[turns, running\]\)/)
  assert.match(css, /\.feed article\{scroll-margin-top:35px\}/)
  assert.match(css, /\.feed\.run-anchored\{overflow-anchor:none\}/)
  assert.match(css, /\.feed\.run-anchored \.conversation-turn:last-child\{min-height:max\(0px,calc\(100vh - 48px - 190px\)\)\}/)
  assert.doesNotMatch(css, /\.feed\.run-anchored\{[^}]*padding-bottom:/)
  assert.match(app, /groupConversationTurns\(visible\)/)
  assert.doesNotMatch(css, /\.feed\.run-active/)
  assert.doesNotMatch(app, /lockedFeedScrollTop|anchored-turn|atBottom/)
})

test('group summaries disclose failures only when every action failed', () => {
  assert.equal(summarizedFailureCount(2, 3), 0)
  assert.equal(summarizedFailureCount(2, 2), 2)
  assert.equal(summarizedFailureCount(0, 0), 0)
})

test('activity summaries remove repeated workspace prefixes and surface verification results', () => {
  const workspace = '/Users/example/Desktop/playground/task/repo'
  assert.equal(compactActivityTarget(`${workspace}/src/rules.js`, workspace), 'src/rules.js')
  assert.equal(compactActivityTarget(`${workspace}/packages/alpha-component/beta-component/gamma-component/delta-component/nested/src/rules.js`, workspace), '…/nested/src/rules.js')
  assert.equal(
    compactShellActivity(`cd ${workspace} && .venv/bin/python -m pytest tests/test_rules.py -q 2>&1 | tail -20`, workspace),
    'pytest tests/test_rules.py -q',
  )
  assert.equal(
    compactShellActivity(`cd ${workspace} && cat > debug.mjs <<'EOF'\nwork\nEOF\nnode debug.mjs; rm -f debug.mjs`, workspace),
    'node debug.mjs',
  )
  assert.equal(verificationActivityResult(['79 passed, 1 xfailed in 2.31s'], 'en'), '79 passed · 1 xfailed')
  assert.equal(verificationActivityResult(['1601 specs, 0 failures'], 'en'), '1601 specs · 0 failures')
  assert.equal(verificationActivityResult(['Ran 608 tests in 5.1s\n\nOK'], 'zh'), '608 项测试通过')
})

test('web research summaries name the action and keep the concrete query visible', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8') +
    await readFile(new URL('../renderer/src/activity-display.ts', import.meta.url), 'utf8')
  assert.match(app, /reading \? "正在读取网页" : "正在搜索网页"/)
  assert.match(app, /reading \? "Reading web page" : "Searching web"/)
  assert.match(app, /: "已搜索网页"[\s\S]*: "Searched web"[\s\S]*detail,/)
  assert.doesNotMatch(app, /`搜索 \$\{searches\.size\} 次`|`\$\{searches\.size\} \$\{searches\.size === 1 \? "search" : "searches"\}`/)
  assert.match(app, /Read \$\{opened\.size\} web \$\{opened\.size === 1 \? "page" : "pages"\}/)
  assert.doesNotMatch(app, /已打开 \$\{opened\.size\} 个来源|Opened \$\{opened\.size\} sources/)
})

test('a research fan-out reports its lines while it runs, instead of one blurred question', async () => {
  const [app, css, remote] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/research-fanout.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/remote-conversation.ts', import.meta.url), 'utf8'),
  ])
  // A fan-out runs for minutes and the person is waiting on it: the card counts what is done,
  // keeps a clock that moves, and lists the lines from the first moment rather than the last.
  assert.match(app, /\$\{fanout\.done\}\/\$\{total\} lines done/)
  assert.match(app, /\$\{fanout\.done\}\/\$\{total\} 条线已完成/)
  assert.match(app, /const now = useElapsedClock\(Boolean\(fanout\.running\)\)/)
  assert.match(app, /fanout\.lines\.map\(\(line, index\) =>/)
  // What a line brought back is drawn as the result it is: a landed finding is rendered (the
  // explorer may answer in markdown or in HTML), never printed as its own markup, and it sits
  // inset behind the fan-out's rule so it reads as evidence rather than as the conversation.
  assert.match(app, /<FanoutFinding text=\{line\.finding\} language=\{language\} \/>/)
  assert.match(app, /class="fanout-finding-body" dangerouslySetInnerHTML=\{\{ __html: html \}\}/)
  assert.match(css, /\.fanout-finding\{[^}]*border-left:2px solid color-mix/)
  // The card's greys are its own tokens, so light mode is a resolution of them rather than a
  // dark palette left on light paper: a question that reads on dark is invisible on light.
  assert.match(css, /--fanout-question:#c2c2c2/)
  assert.match(css, /:root\[data-theme="light"\]\{[^}]*--fanout-question:#242424[^}]*--fanout-finding:#3d3d3d/)
  assert.doesNotMatch(css, /\.fanout-finding\{[^}]*color:#9a9a9a/)
  // The lines the fan-out opened are what it did; repeating the same findings under a tool row
  // is the card telling the person the same thing twice.
  assert.match(app, /fanout && tool\.fanout \? null :/)
  // The controller is where the wait is longest, so it is told the same thing.
  assert.match(remote, /fanout\?: FanoutProgress/)
  assert.match(app, /const fanout = fanoutForDisplay\(tool\.fanout, running\)/)
  assert.match(app, /<FanoutSummary fanout=\{fanout\} language=\{zh \? "zh" : "en"\}/)
  assert.match(app, /\{fanout \? <FanoutLines fanout=\{fanout\} language=\{zh \? "zh" : "en"\}/)
  // Motion, and none of it when the person has asked the system not to animate.
  assert.match(css, /\.fanout-line\.state-running \.fanout-dot\{[^}]*animation:fanout-pulse/)
  assert.match(css, /\.fanout-bar::after\{[^}]*animation:fanout-sweep/)
  assert.match(css, /@media \(prefers-reduced-motion:reduce\)\{\.fanout-pulse/)
})

test('plugin discovery and Cloudflare groups use product language without raw discovery fallbacks', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8') +
    await readFile(new URL('../renderer/src/activity-display.ts', import.meta.url), 'utf8')
  assert.match(app, /pluginDiscoveryOnly[\s\S]*已准备插件工具[\s\S]*Prepared plugin tools/)
  assert.match(app, /cloudflareOnly[\s\S]*已查询 Cloudflare[\s\S]*Queried Cloudflare/)
  assert.match(app, /tool\.name === "plugin_tool_search"[\s\S]*\? ""/)
})

test('closed Mermaid blocks render before the rest of a response finishes streaming', () => {
  assert.equal(completedMermaidBlockCount('```mermaid\ngraph TD\n  A-->B\n```\nMore text is streaming'), 1)
  assert.equal(completedMermaidBlockCount('```mermaid\ngraph TD\n  A-->B'), 0)
  assert.equal(completedMermaidBlockCount('~~~mermaid\nsequenceDiagram\n  A->>B: Hi\n~~~'), 1)
  assert.equal(completedMermaidBlockCount('```ts\nconst value = 1\n```\n```mermaid\ngraph LR\n  A-->B\n```'), 1)
})

test('expanded diagrams omit the redundant title and use quiet light-theme actions', async () => {
  const [app, mermaidCss, finalCss] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/mermaid.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
  ])
  assert.doesNotMatch(app, /title = document\.createElement\("strong"\)|title\.textContent = "Diagram"|modalHead\.append\(title/)
  assert.match(app, /modalHead\.append\(actions\)/)
  for (const css of [mermaidCss, finalCss]) {
    assert.match(css, /\.diagram-modal-actions button\.active\{background:#f0f0f0;color:#3c3c3c\}/)
    assert.match(css, /\.diagram-modal-actions \.diagram-modal-close\{background:transparent;color:#8f8f8f\}/)
    assert.match(css, /\.diagram-modal-actions \.diagram-modal-close:hover\{background:#f6f6f6;color:#636363\}/)
  }
})

test('renderer surfaces use neutral grays instead of cool gray literals', async () => {
  const directory = new URL('../renderer/src/', import.meta.url)
  const names = (await import('node:fs/promises')).readdir(directory)
  const offenders: string[] = []
  for (const name of (await names).filter(name => /\.(?:css|tsx)$/.test(name))) {
    const source = await readFile(new URL(name, directory), 'utf8')
    for (const match of source.matchAll(/#([0-9a-fA-F]{6})(?:[0-9a-fA-F]{2})?\b/g)) {
      const red = Number.parseInt(match[1].slice(0, 2), 16), green = Number.parseInt(match[1].slice(2, 4), 16), blue = Number.parseInt(match[1].slice(4, 6), 16)
      if (blue > red && blue >= green && green >= red && blue - red <= 32) offenders.push(`${name}:${match[0]}`)
    }
    for (const match of source.matchAll(/rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})/g)) {
      const red = Number(match[1]), green = Number(match[2]), blue = Number(match[3])
      if (blue > red && blue >= green && green >= red && blue - red <= 32) offenders.push(`${name}:${match[0]}`)
    }
  }
  assert.deepEqual(offenders, [])
})

test('message markdown renders inline and display formulas through KaTeX', () => {
  const engine = new Marked(markedMathExtension)
  const html = engine.parse('Inline $E = mc^2$.\n\n$$\\hbar \\frac{\\partial}{\\partial t} \\Psi = \\hat{H} \\Psi$$\n\n`$literal$`') as string

  assert.match(html, /class="math-source" data-katex="E%20%3D%20mc%5E2" data-display="false"/)
  assert.match(html, /data-display="true"/)
  assert.match(html, /<code>\$literal\$<\/code>/)
  assert.doesNotMatch(engine.parse('It costs $5 and $10 after tax.') as string, /class="math-source"/)
})

test('flowcharts become stable native Excalidraw elements', () => {
  const palette = { bg: '#fff', fg: '#222', line: '#555', surface: '#fff', border: '#777', muted: '#666' }
  const elements = buildExcalidrawFlowSkeleton('flowchart TD\n  A[Start] --> B{Ready?}\n  B --> C[Ship]', palette)
  assert.ok(elements)
  assert.equal(elements.filter((element) => element.type === 'rectangle').length, 2)
  assert.equal(elements.filter((element) => element.type === 'diamond').length, 1)
  assert.equal(elements.filter((element) => element.type === 'arrow').length, 2)
  const arrow = elements.find((element) => element.type === 'arrow') as { roughness?: number; label?: { fontFamily?: number } }
  const node = elements.find((element) => element.type === 'rectangle') as { label?: { fontFamily?: number; fontSize?: number } }
  assert.equal(arrow.roughness, 2)
  assert.equal(node.label?.fontFamily, 5)
  assert.equal(node.label?.fontSize, 16)
  assert.equal(stableExcalidrawSeed('node:A'), stableExcalidrawSeed('node:A'))
  assert.notEqual(stableExcalidrawSeed('node:A'), stableExcalidrawSeed('node:B'))
})

test('remote catch-up reads the events a controller missed in bounded steps', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const handler = app.slice(app.indexOf("if (request.kind === 'task.events')"), app.indexOf("if (request.kind === 'task.rename')"))

  assert.match(handler, /window\.shun\.taskEvents\(target\.id, afterSeq\)/)
  assert.match(handler, /bytes \+ size > 256 \* 1024/)
  assert.match(handler, /hasMore: events\.length < stored\.length/)
})

test('remote task lifecycle commands enforce Desktop model, rename, archive, and delete invariants', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  assert.match(app, /request\.kind === 'task\.model'/)
  assert.match(app, /selectModelSettings\(settingsRef\.current, \{ workspace: settingsRef\.current\.workspace, model \}\)/)
  // A model change is durable before the command that changed it is acknowledged.
  assert.match(app, /if \(request\.kind === 'task\.model'\)[\s\S]*await saveState\(\{ tasks: nextTasks \}\)/)
  assert.match(app, /request\.kind === 'task\.rename'/)
  assert.match(app, /request\.kind === 'task\.archive'/)
  assert.match(app, /request\.kind === 'task\.delete'/)
  assert.match(app, /await archiveLocalTask\(taskId, archived\)/)
  assert.match(app, /await removeLocalTask\(taskId\)/)
  assert.match(app, /window\.shun\.deleteTaskData\(id\)/)
})

test('Desktop keeps one owner for the shared remote connection', async () => {
  const main = await readFile(new URL('index.ts', import.meta.url), 'utf8')
  assert.match(main, /app\.requestSingleInstanceLock\(\)/)
  assert.match(main, /app\.on\('second-instance'/)
  assert.match(main, /if \(!primaryInstance\) return/)
})

test('remote task creation starts the first message atomically and keeps create-only requests durable', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const create = app.slice(app.indexOf('if (request.kind === "task.create")'), app.indexOf('if (request.kind === "task.snapshot")'))
  const send = app.slice(app.indexOf('if (request.kind === "task.message.send")'), app.indexOf('if (request.kind === "task.message.enqueue")'))

  assert.match(create, /const persisted = stateForStorage\(settings, initialRunId \? tasksRef\.current : nextTasks, created\.id\)/)
  assert.match(create, /typeof payload\.workspace === "string"[\s\S]*\? payload\.workspace[\s\S]*: \(settings\.workspace \|\| ""\)/)
  assert.doesNotMatch(create, /payload\.workspace \|\| settings\.workspace/)
  assert.match(create, /initialMessage[\s\S]*runPrompt\(initialText, created\.turns, created[\s\S]*if \(initialRunId\) void saveState\(\{[\s\S]*keepId: created\.id, currentId: persisted\.currentId \}\)\.catch/)
  assert.match(create, /else await saveState\(\{ tasks: nextTasks, keepId: created\.id, currentId: persisted\.currentId \}\)[\s\S]*return remoteTaskList/)
  assert.doesNotMatch(create, /payload\.taskId/)
  // The durable per-message acceptance precedes ACK; full snapshots do not block it.
  assert.match(send, /runPrompt\([\s\S]*await submission[\s\S]*void saveState\([\s\S]*return \{ accepted: true \}/)
})

test('remote task creation can browse Desktop folders and retain its selected model', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')

  assert.match(app, /request\.kind === "workspaces\.browse"[\s\S]*window\.shun\.browseWorkspaces/)
  assert.match(app, /request\.kind === "workspace\.mkdir"[\s\S]*window\.shun\.createWorkspaceFolder\(parent, name\)/)
  assert.match(app, /request\.kind === "models\.list"[\s\S]*current\.providers\.find[\s\S]*providers: remoteProviders\(current\)/)
  assert.match(app, /const requestedSettings = selectModelSettings\(settingsRef\.current, \{[\s\S]*model: typeof payload\.model === "string" \? payload\.model : undefined/)
  assert.match(app, /model: requestedModel \|\| undefined/)
  assert.match(app, /settingsForTask\(target\)/)
})

test('a controller is offered the Skills it may name, and never their contents', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const list = app.slice(app.indexOf('if (request.kind === "skills.list")'), app.indexOf('if (request.kind === "workspaces.browse")'))

  // A Skill is invoked by naming it in the message, so the names are the whole
  // answer — and a draft with no task yet is answered about the place it would
  // run in, which is the workspace it is being written for.
  assert.match(list, /const target = payload\.taskId \? currentTasks\.find\(task => task\.id === String\(payload\.taskId\)\) : undefined;/)
  assert.match(list, /place = target \|\| \{ workspace: typeof payload\.workspace === "string" \? payload\.workspace : "" \};/)
  assert.match(list, /name: skill\.name/)
  // A Skill's body is this machine's to read, not to hand out.
  assert.doesNotMatch(list, /instructions/)
  assert.doesNotMatch(list, /filePath/)

  // Listing and resolving are one rule: a name that was offered is one this
  // machine accepts, and one it never offered is refused rather than run.
  const offered = app.slice(app.indexOf('const offeredSkills = async'), app.indexOf('if (request.kind === "tasks.list")'))
  assert.match(offered, /place\?\.capabilities\?\.skillIds/)
  assert.match(offered, /skill\.installed && skill\.enabled/)
  assert.match(offered, /allowed\.has\(`skill:\$\{skill\.name\.toLowerCase\(\)\}`\)/)
  assert.match(offered, /const skill = \(await offeredSkills\(place\)\)\.find\(candidate => candidate\.id === id\)/)
  assert.match(offered, /if \(!skill\) throw Error\("That Skill is not available for this task\."\)/)
})

test('a run started from a link takes the Skill the message named, through the same door', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const send = app.slice(app.indexOf('if (request.kind === "task.message.send")'), app.indexOf('if (request.kind === "task.message.enqueue")'))
  const enqueue = app.slice(app.indexOf('if (request.kind === "task.message.enqueue")'), app.indexOf('if (request.kind === "task.message.interrupt")'))
  const interrupt = app.slice(app.indexOf('if (request.kind === "task.message.interrupt")'), app.indexOf('if (request.kind === "task.run.cancel")'))

  // The agent is handed a resolved Skill, not a name it would have to interpret:
  // the text prefix and the run's capabilities come out of the one place that
  // knows both, so a message from a phone runs exactly like one written here.
  assert.match(send, /const skill = await requestedSkill\(payload\.skillId, target\)/)
  assert.match(send, /runPrompt\(text, target\.turns, target, undefined, await commandAttachments\(\), skill, undefined, hasIdentity/)
  assert.match(interrupt, /runPrompt\(text, target\.turns, target, undefined, await commandAttachments\(\), skill, \{ kind: "interrupt" \}, hasIdentity/)
  // A queued message keeps what it will run with: its turn comes later.
  assert.match(enqueue, /const skill = await requestedSkill\(payload\.skillId, target\)[\s\S]*\.\.\.\(skill \? \{ skill \} : \{\}\)/)
})

test('a name a caller gives is checked for what it is, not for what it is not', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const identity = app.slice(app.indexOf('const runId = String(payload.runId'), app.indexOf('if (request.kind === "task.message.send")'))
  const send = app.slice(app.indexOf('if (request.kind === "task.message.send")'), app.indexOf('if (request.kind === "task.message.enqueue")'))

  // A message waiting its turn has a name and no run yet. Demanding a run for it
  // refused the whole command — a phone that queued a message was told its
  // identity was invalid and nothing was queued at all.
  assert.match(identity, /if \(runId && !validId\.test\(runId\)\) throw Error\('Remote message identity is invalid\.'\)/)
  assert.match(identity, /if \(messageId && !validId\.test\(messageId\)\) throw Error\('Remote message identity is invalid\.'\)/)
  assert.doesNotMatch(identity, /!validId\.test\(runId\) \|\| !validId\.test\(messageId\)/)
  // A message that runs is a run and its message together, and that is required
  // where a turn is written.
  assert.match(send, /if \(Boolean\(runId\) !== Boolean\(messageId\)\) throw Error\('Remote message identity is invalid\.'\)/)
})

test('a task created over a link runs its first message with the Skill it named', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const create = app.slice(app.indexOf('if (request.kind === "task.create")'), app.indexOf('if (request.kind === "task.snapshot")'))

  // The task is the place the run happens, so the Skill is resolved against the
  // task that was just created rather than against the phone's idea of a place.
  assert.match(create, /const skill = await requestedSkill\(payload\.skillId, created\);/)
  assert.match(create, /runPrompt\(initialText, created\.turns, created, undefined, \[\], skill, undefined, \{ runId: initialRunId, messageId: initialMessageId \}\)/)
})

test('remote Desktop files use task-scoped metadata and bounded chunk commands', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')

  assert.match(app, /request\.kind === 'file\.download\.info'/)
  assert.match(app, /request\.kind === 'file\.download\.chunk'/)
  assert.match(app, /This file is not part of the task conversation or workspace/)
  assert.match(app, /window\.shun\.readRemoteFileChunk\(info\.path/)
})

test('the sidebar resizes without breaking the conversation and plugin grid', async () => {
  const [app, css, pluginCss, pluginHost] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/plugin-view-host.css', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/plugin-view-host.tsx', import.meta.url), 'utf8'),
  ])

  assert.match(app, /data-sidebar-resizer/)
  assert.match(app, /onPointerDown=\{beginSidebarResize\}/)
  assert.match(app, /onKeyDown=\{resizeSidebarWithKeyboard\}/)
  assert.match(app, /onDblClick=\{\(\) => setSidebarWidth\(defaultSidebarWidth\(\)\)\}/)
  assert.match(app, /style=\{`--sidebar-width:\$\{sidebarWidth\}px`\}/)
  assert.match(css, /grid-template-columns:var\(--sidebar-width\) minmax\(0,1fr\)/)
  assert.match(css, /\.shell\.sidebar-resizing \.stage,\.shell\.sidebar-resizing \.plugin-view-host\{pointer-events:none\}/)
  assert.match(pluginCss, /\.shell\.plugin-view-open\s*\{\s*grid-template-columns:\s*var\(--sidebar-width, 264px\) minmax\(360px, 1fr\) auto/)
  assert.match(pluginCss, /\.shell\.sidebar-collapsed\.plugin-view-open\s*\{\s*grid-template-columns:\s*0 minmax\(360px, 1fr\) auto/)
  assert.match(css, /--workspace-header-height:48px/)
  assert.match(css, /--workspace-header-control-size:30px/)
  assert.match(css, /\.stage\{[^}]*grid-template-rows:var\(--workspace-header-height\)/)
  assert.match(css, /\.stage>header\{height:var\(--workspace-header-height\)\}/)
  assert.match(css, /\.header-actions\{height:100%;align-items:center;justify-content:flex-end\}/)
  assert.match(pluginCss, /\.plugin-view-host \{[^}]*grid-template-rows: var\(--workspace-header-height, 48px\)/)
  assert.match(pluginCss, /\.plugin-view-host-header \{[^}]*height: var\(--workspace-header-height, 48px\)/)
  assert.match(pluginCss, /\.plugin-view-activity \{[^}]*padding:0 4px 7px/)
  assert.match(pluginCss, /\.plugin-view-activity>div \{[^}]*padding-top:calc\(\(var\(--workspace-header-height, 48px\) - var\(--workspace-header-control-size, 30px\)\)\/2\)/)
  assert.doesNotMatch(pluginCss, /plugin-main-open|plugin-view-main/)
  assert.match(app, /activePluginView \|\| remotePluginViewOpen \? "plugin-view-open"/)
  assert.doesNotMatch(app, /activePluginView\?\.location === "workspace\.main"/)
  assert.match(app, /views=\{pluginViews\}/)
  assert.match(app, /openView=\{\(view\) => \{ void openPluginView\(view\)/)
  assert.match(app, /selectedViews\.map\(\(view\) => <button class="plugin-primary" onClick=\{\(\) => openView\(view\)\}/)
  // Installed and available rows use the same origin vocabulary.
  assert.match(app, /pluginOriginLabel\(pluginOrigin\(plugin\), language === "zh"\)/)
  assert.match(app, /plugin-view-activity/)
  assert.match(app, /pluginRailViews\.map/)
  assert.match(app, /view\.pluginId === "file-manager" \? <Folder \/> : <PluginLogoGlyph/)
  assert.match(app, /pluginRailViewsForWorkspace\(pluginViews, task\?\.workspace \|\| "", pluginViewRecents\)/)
  assert.match(app, /rememberPluginView\(recents, target\.workspace \|\| "", view\)/)
  assert.match(app, /prunePluginViewRecents\(recents, views\)/)
  assert.match(app, /active \? closePluginView\(currentId\) : void openPluginView\(view\)/)
  assert.match(app, /window\.shun\.openPluginView\([\s\S]*setPluginViewSessions/)
  assert.match(app, /function PluginViewCards\([\s\S]*tool\.pluginView[\s\S]*open\(request\)/)
  assert.match(app, /plugin-view-card-open[\s\S]*<Eye \/>[\s\S]*"查看"/)
  assert.match(pluginCss, /\.plugin-view-cards \{ margin: 7px 0 9px;[^}]*justify-content: flex-start/)
  assert.match(pluginCss, /\.plugin-view-card \{[^}]*width: fit-content;[^}]*max-width: min\(430px/)
  assert.match(app, /was removed, disabled, or lost permission\. Reinstall or enable the plugin/)
  // The view is told the directory it will actually be served from, not the
  // string the grant was written against: a view told the latter concludes it
  // cannot work, which is a panel that refuses for no reason.
  assert.match(pluginHost, /workspace: view\.workspaceRoot \|\| workspace \|\| null/)
})

test('workspace review opens Git Workbench and modal veils cover shell chrome', async () => {
  const [app, css, main, store] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/final-refine.css', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./state-store.ts', import.meta.url), 'utf8'),
  ])

  assert.match(app, /plugins: applyDefaultPluginInstallations\(\{ plugins: \[\] \}\)\.plugins/)
  // Settings are brought up to date on the way in and on the way out, once each, by the one
  // normalizer the store was built with.
  assert.match(main, /settings => withBundledPluginInstalls\(applyDefaultPluginInstallations\(migratePluginSettings\(settings\)\)\)/)
  assert.match(store, /parsed\.settings = this\.normalizeSettings\(parsed\.settings\)/)
  assert.match(store, /state\.settings = this\.normalizeSettings\(state\.settings\)/)
  assert.match(app, /function openGitWorkbench\(\)[\s\S]*window\.shun\.pluginViews\(nextSettings\)[\s\S]*openPluginView\(view, task, nextSettings\)/)
  assert.match(app, /function review\(\) \{[\s\S]*openGitWorkbench\(\)/)
  assert.doesNotMatch(app, /<DiffView text=/)
  assert.doesNotMatch(app, /function DiffView\(/)
  assert.match(css, /\.veil\{z-index:70;background:var\(--overlay-bg\)\}/)
  assert.match(css, /\.sidebar-resizer\{[^}]*z-index:31/)
})

test('missing workspaces stop active runs and can be explicitly relocated without changing the agent kernel', async () => {
  const [app, preload, main, lifecycle, css] = await Promise.all([
    readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8'),
    readFile(new URL('../preload/index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
    readFile(new URL('./workspace-lifecycle.ts', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/workspace-lifecycle.css', import.meta.url), 'utf8'),
  ])

  assert.match(main, /monitorWorkspace\(cwd, error => controller\.abort\(error\)\)/)
  assert.match(main, /publishWorkspaceUnavailable\(sessionId, unavailable\.workspace\)/)
  assert.match(main, /ipcMain\.handle\('workspace:relocate'/)
  assert.match(preload, /onWorkspaceUnavailable:/)
  assert.match(app, /Workspace moved or deleted/)
  assert.match(app, /relocateWorkspace\(members\.map\(\(item\) => item\.id\)\)/)
  assert.match(app, /disabled=\{workspaceUnavailable \|\|/)
  assert.match(lifecycle, /status\.resolvedPath !== initial\.resolvedPath/)
  assert.match(css, /\.workspace-unavailable/)
})

test('Git Workbench clears stale repository data and falls back to task-scoped workspace changes', async () => {
  const [app, css] = await Promise.all([
    readFile(new URL('../../resources/plugins/git-workbench/ui/app.js', import.meta.url), 'utf8'),
    readFile(new URL('../../resources/plugins/git-workbench/ui/styles.css', import.meta.url), 'utf8'),
  ])

  assert.match(app, /if \(changed\) \{\s*resetWorkspaceState\(\)/)
  assert.match(app, /state\.overview = null; state\.review = null; state\.unavailable = ''/)
  assert.match(app, /result\?\.unavailable === 'not-repository'/)
  assert.match(app, /request\('workspace\.review\.overview'\)/)
  assert.match(app, /request\('workspace\.review\.diff', \{ path \}\)/)
  assert.match(app, /class="workbench snapshot-workbench"/)
  assert.match(app, /data-snapshot-file=/)
  assert.match(app, /data-empty-action="init"/)
  assert.match(app, /data-reveal="\."/)
  assert.match(css, /\.snapshot-body \{[^}]*grid-template-columns:/)
  assert.match(css, /\.snapshot-file-row \{[^}]*display: grid/)
})

test('Git Workbench keeps SourceTree-style actions, file rows, and remote hierarchy functional', async () => {
  const [app, css, html, manifest, icon, host, repository, main] = await Promise.all([
    readFile(new URL('../../resources/plugins/git-workbench/ui/app.js', import.meta.url), 'utf8'),
    readFile(new URL('../../resources/plugins/git-workbench/ui/styles.css', import.meta.url), 'utf8'),
    readFile(new URL('../../resources/plugins/git-workbench/ui/index.html', import.meta.url), 'utf8'),
    readFile(new URL('../../resources/plugins/git-workbench/manifest.json', import.meta.url), 'utf8'),
    readFile(new URL('../../resources/plugins/git-workbench/assets/icon.svg', import.meta.url), 'utf8'),
    readFile(new URL('../renderer/src/plugin-view-host.tsx', import.meta.url), 'utf8'),
    readFile(new URL('./repository.ts', import.meta.url), 'utf8'),
    readFile(new URL('./index.ts', import.meta.url), 'utf8'),
  ])

  for (const action of ['commit', 'pull', 'push', 'fetch', 'create-branch', 'merge', 'stash']) assert.match(app, new RegExp(`\\['${action}',`))
  assert.match(app, /data-stage-file/)
  assert.match(app, /function renderWorkingRow[\s\S]*if \(!files\.length\) return ''/)
  assert.match(app, /data-file-menu/)
  assert.match(app, /executeGit\(button\.dataset\.staged === 'true' \? 'unstage' : 'stage'/)
  assert.match(app, /class="remote-root" data-remote-toggle/)
  assert.match(app, /class="ref-item remote-branch/)
  assert.doesNotMatch(app, /class="remote-url"/)
  assert.match(app, /if \(!inHunk \|\| line === '\\\\ No newline at end of file'\) return ''/)
  assert.match(css, /\.file-row \{[^}]*height: 29px/)
  assert.doesNotMatch(css, /\.operations span \{[^}]*display: none/)
  assert.match(app, /正在获取远程更新/)
  assert.match(app, /class="notice progress" role="status"/)
  assert.match(app, /if \(kind === 'error'\) \{ noticeDismissTimer = 0; return \}/)
  assert.match(app, /noticeDismissTimer = setTimeout\(\(\) => \{[\s\S]*if \(state\.notice !== notice\) return[\s\S]*\}, 2600\)/)
  assert.match(app, /addEventListener\('click', dismissNotice\)/)
  assert.match(app, /document\.execCommand\('copy'\)/)
  assert.match(app, /busyPath: ''/)
  assert.match(app, /fileActionPending \? loadingRing\('file-spinner'\)/)
  assert.match(app, /action === 'reset-file' \? optimisticallyDiscardFiles/)
  assert.match(app, /state\.busy = ''; state\.busyPath = ''; showNotice\(message, 'success'\)[\s\S]*void loadOverview/)
  assert.match(app, /class="refresh \$\{state\.refreshing \? 'is-pending'/)
  assert.match(app, /running \? loadingRing\('operation-spinner'\) : gitIcon\(icon\)/)
  assert.doesNotMatch(app, /running \? gitIcon\('busy'\)/)
  assert.match(app, /data-menu-action="\$\{action\}"/)
  assert.match(app, /reset-to-commit/)
  assert.match(app, /action === 'reset-file'/)
  assert.match(app, /function positionContextMenu\(\)/)
  assert.match(app, /document\.documentElement\.clientWidth/)
  assert.match(app, /element\.style\.visibility = 'visible'/)
  assert.match(css, /\.operations button\.running/)
  assert.match(css, /\.operations button \{[^}]*width: 43px;[^}]*min-width: 43px/)
  assert.doesNotMatch(css, /\.operations button\.running \{[^}]*min-width/)
  assert.match(app, /<span>\$\{label\}<\/span>/)
  assert.doesNotMatch(app, /<span>\$\{running \? actionProgressLabel\(action, zh\) : label\}<\/span>/)
  assert.match(css, /\.spinner \{[^}]*border-top-color: transparent;[^}]*border-radius: 50%;[^}]*animation: spin/)
  assert.match(css, /\.file-spinner \{[^}]*width: 13px;[^}]*border-width: 1\.5px/)
  assert.doesNotMatch(css, /button\.is-pending > \.icon/)
  assert.doesNotMatch(css, /\.file-row\.is-pending \.status \{ animation: spin/)
  assert.match(app, /class="file-directory"/)
  assert.match(app, /class="file-name"/)
  assert.match(app, /refsCollapsed: true/)
  assert.match(app, /data-action="toggle-refs" aria-expanded=/)
  assert.match(app, /loadOverview\('HEAD', true\)/)
  assert.match(app, /data-dialog-submit/)
  assert.match(app, /querySelector\('\[data-dialog-submit\]'\)\?\.addEventListener\('click'/)
  assert.match(app, /class="git-dialog" role="dialog" aria-modal="true"/)
  assert.doesNotMatch(app, /<form class="git-dialog"/)
  assert.match(css, /\.body\.refs-collapsed \{[^}]*grid-template-columns: minmax\(0, 1fr\)/)
  assert.doesNotMatch(host, /Experimental plugin/)
  assert.match(css, /\.file-directory \{[^}]*direction: rtl;[^}]*text-overflow: ellipsis/)
  assert.match(css, /\.file-name \{[^}]*flex: 0 0 auto;[^}]*max-width: 100%/)
  assert.match(css, /\.context-menu \{[^}]*max-height: calc\(100vh - 12px\)/)
  assert.match(host, /frameAllow = browserPreview \? 'clipboard-read; clipboard-write' : 'clipboard-write'/)
  assert.match(repository, /GIT_TERMINAL_PROMPT: '0'/)
  assert.match(repository, /GCM_INTERACTIVE: 'Never'/)
  assert.match(icon, /stroke="#96999E"[\s\S]*fill="#D0D1D3"/)
  assert.match(html, /styles\.css\?v=0\.2\.14/)
  assert.match(html, /app\.js\?v=0\.2\.14/)
  assert.equal(JSON.parse(manifest).version, '0.2.14')
  assert.equal(JSON.parse(manifest).icon, 'assets/icon.svg')
  assert.match(main, /headers\.set\('Cache-Control', runtime \? 'public, max-age=31536000, immutable' : 'no-store, max-age=0'\)/)
})

test('the composer leaves Enter to a composing input method', async () => {
  const { compositionGraceMs, isComposingEnter } = await import('../renderer/src/ime.ts')

  // Committing a candidate with Enter must never send the message.
  assert.equal(isComposingEnter({ key: 'Enter', isComposing: true }, 0), true)
  assert.equal(isComposingEnter({ key: 'Enter', keyCode: 229 }, 0), true)
  assert.equal(isComposingEnter({ key: 'Enter', nativeEvent: { isComposing: true } }, 0), true)
  // Some input methods close the composition just before the commit arrives.
  assert.equal(isComposingEnter({ key: 'Enter' }, Date.now() - 10), true)
  assert.equal(isComposingEnter({ key: 'Enter' }, Date.now() - compositionGraceMs - 1), false)
  // Ordinary typing still submits, and other keys are never swallowed.
  assert.equal(isComposingEnter({ key: 'Enter' }, 0), false)
  assert.equal(isComposingEnter({ key: 'ArrowDown', isComposing: true }, 0), false)

  // The composer tracks composition and consults the guard before anything else.
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  assert.match(app, /onCompositionEnd=\{\(\) => \{ compositionEndedAt\.current = Date\.now\(\); \}\}/)
  assert.match(app, /if \(isComposingEnter\(e, compositionEndedAt\.current\)\) return;/)
})

test('retry can replace a failed or hidden run but does not replace a newer visible reply', async () => {
  const app = await readFile(new URL('../renderer/src/app.tsx', import.meta.url), 'utf8')
  const retry = app.slice(app.indexOf('  function retry(id:'), app.indexOf('  async function exportTask'))
  assert.match(retry, /activeRun !== id && turns\.some\(turn => turn\.id === activeRun\)/)
  assert.match(retry, /activeRun \? \{ kind: "interrupt" \} : undefined/)
  const remote = app.slice(app.indexOf('if (request.kind === "task.run.retry")'), app.indexOf('if (request.kind === "task.queue.sendNow")'))
  assert.match(remote, /activeRun !== assistantMessageId && target\.turns\.some/)
  assert.match(remote, /activeRun \? \{ kind: "interrupt" \} : undefined/)
})


test('cancelled compaction removes pending indicators without rewriting completed history', () => {
  const ready = { state: 'ready' as const, usedCharacters: 100, budgetCharacters: 1000 }
  const timeline: TimelineEntry[] = [
    { type: 'context', context: { ...ready, state: 'compacted' } },
    { type: 'context', context: { ...ready, state: 'compacting' } },
    { type: 'text', text: 'Answer' },
    { type: 'context', context: { ...ready, state: 'compacting' } },
  ]
  assert.deepEqual(upsertContext(timeline, ready), [timeline[0], timeline[2]])
})
