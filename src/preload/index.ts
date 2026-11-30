import { contextBridge, ipcRenderer, webUtils } from 'electron'
import type { AgentEvent, AgentRequest, AgentRunState, BackgroundEvent, BrowserPreviewCommand, LocalPathApi, LocalScheduleEvent, PluginPackageEvent, PluginStoreProgress, PluginViewProgress, PluginWorkspaceChange, ProviderApi, RemoteBridgeRequest, RemoteDesktopConnectionEvent, RemoteDesktopEventBatch, RemoteFileApi, RemotePreviewOpenInput, RemoteTerminalFrame, RemoteTaskStateEvent, RemoteWorkspaceApi, ShunApi, TaskEventEnvelope, TerminalSessionEvent, UpdateState, WindowState, WorkspaceFileApi, WorkspaceLifecycleApi, WorkspaceUnavailableEvent } from '../shared'

let remoteRequestHandler: ((request: RemoteBridgeRequest) => Promise<unknown>) | undefined
const queuedRemoteRequests = new Map<string, RemoteBridgeRequest>()
let drainingRemoteRequests = false
/**
 * A pairing this machine could not read is reported while the app is starting,
 * before the renderer exists, so the notice waits here instead of being dropped:
 * it is the only thing that explains why the pairings look gone.
 */
type RemoteNotice = { service: 'host' | 'client'; title: string; message: string; detail?: string }
let remoteNoticeHandler: ((notice: RemoteNotice) => void) | undefined
const queuedRemoteNotices: RemoteNotice[] = []
ipcRenderer.on('ui:remote-notice', (_event, notice: RemoteNotice) => {
  if (remoteNoticeHandler) remoteNoticeHandler(notice)
  else queuedRemoteNotices.push(notice)
})
const agentEventListeners = new Set<(event: AgentEvent) => void>()
const runStateListeners = new Set<(event: AgentRunState) => void>()
const taskEventListeners = new Set<(event: TaskEventEnvelope) => void>()
const pendingAgentEvents: AgentEvent[] = []
const pendingRunStates: AgentRunState[] = []
const pendingTaskEvents: TaskEventEnvelope[] = []

ipcRenderer.on('agent:event', (_event, event: AgentEvent) => {
  if (agentEventListeners.size && taskEventListeners.size) for (const listener of agentEventListeners) listener(event)
  else pendingAgentEvents.push(event)
  if (pendingAgentEvents.length > 1_000) pendingAgentEvents.splice(0, pendingAgentEvents.length - 1_000)
})
ipcRenderer.on('task:event', (_event, event: TaskEventEnvelope) => {
  if (taskEventListeners.size) for (const listener of taskEventListeners) listener(event)
  else pendingTaskEvents.push(event)
  if (pendingTaskEvents.length > 1_000) pendingTaskEvents.splice(0, pendingTaskEvents.length - 1_000)
})
ipcRenderer.on('agent:run-state', (_event, state: AgentRunState) => {
  if (runStateListeners.size) for (const listener of runStateListeners) listener(state)
  else pendingRunStates.push(state)
  if (pendingRunStates.length > 1_000) pendingRunStates.splice(0, pendingRunStates.length - 1_000)
})

async function dispatchRemoteRequest(request: RemoteBridgeRequest) {
  const handler = remoteRequestHandler
  if (!handler) {
    // Relay links are brought up by the main process before React has restored
    // the task store. A Mobile command received in that short window is valid;
    // keep it pending instead of reporting a false offline/loading failure.
    queuedRemoteRequests.set(request.id, request)
    return
  }
  try { ipcRenderer.send('remote:response', request.id, { ok: true, data: await handler(request) }) }
  catch (error) { ipcRenderer.send('remote:response', request.id, { ok: false, error: error instanceof Error ? error.message : String(error) }) }
}

async function drainRemoteRequests() {
  if (drainingRemoteRequests) return
  drainingRemoteRequests = true
  try {
    while (remoteRequestHandler && queuedRemoteRequests.size) {
      const next = queuedRemoteRequests.entries().next().value as [string, RemoteBridgeRequest] | undefined
      if (!next) break
      queuedRemoteRequests.delete(next[0])
      await dispatchRemoteRequest(next[1])
    }
  } finally {
    drainingRemoteRequests = false
    if (remoteRequestHandler && queuedRemoteRequests.size) void drainRemoteRequests()
  }
}

ipcRenderer.on('remote:request', (_event, request: RemoteBridgeRequest) => {
  void dispatchRemoteRequest(request)
})

const api: ShunApi & LocalPathApi & RemoteWorkspaceApi & RemoteFileApi & WorkspaceFileApi & WorkspaceLifecycleApi = {
  chooseWorkspace: () => ipcRenderer.invoke('workspace:choose'),
  relocateWorkspace: taskIds => ipcRenderer.invoke('workspace:relocate', taskIds),
  workspaceStatus: path => ipcRenderer.invoke('workspace:status', path),
  browseWorkspaces: path => ipcRenderer.invoke('workspace:browse', path),
  createWorkspaceFolder: (path, name) => ipcRenderer.invoke('workspace:mkdir', path, name),
  offerLanDownload: (path, version) => ipcRenderer.invoke('remote-file:lan', path, version),
  describeRemoteFile: path => ipcRenderer.invoke('remote-file:describe', path),
  readRemoteFileChunk: (path, offset, length, version) => ipcRenderer.invoke('remote-file:chunk', path, offset, length, version),
  openWorkspace: path => ipcRenderer.invoke('workspace:open', path),
  openExternal: url => ipcRenderer.invoke('shell:open-external', url),
  openLocalPath: path => ipcRenderer.invoke('local-path:open', path),
  describeLocalPath: (path, workspace) => ipcRenderer.invoke('local-path:describe', path, workspace),
  onBrowserPreviewCommand: fn => {
    const listener = (_event: Electron.IpcRendererEvent, command: BrowserPreviewCommand) => fn(command)
    ipcRenderer.on('browser-preview:command', listener)
    return () => ipcRenderer.removeListener('browser-preview:command', listener)
  },
  chooseAttachments: taskId => ipcRenderer.invoke('attachment:choose', taskId),
  importAttachments: (taskId, paths) => ipcRenderer.invoke('attachment:import', taskId, paths),
  importAttachmentData: (taskId, files) => ipcRenderer.invoke('attachment:import-data', taskId, files),
  listAttachments: taskId => ipcRenderer.invoke('attachment:list', taskId),
  previewAttachment: (taskId, attachmentId, page, purpose) => ipcRenderer.invoke('attachment:preview', taskId, attachmentId, page, purpose),
  copyAttachmentImage: (taskId, attachmentId) => ipcRenderer.invoke('attachment:image-copy', taskId, attachmentId),
  saveAttachmentImage: (taskId, attachmentId) => ipcRenderer.invoke('attachment:image-save', taskId, attachmentId),
  showAttachmentImageMenu: (taskId, attachmentId) => ipcRenderer.send('attachment:image-menu', taskId, attachmentId),
  removeAttachment: (taskId, attachmentId) => ipcRenderer.invoke('attachment:remove', taskId, attachmentId),
  deleteTaskData: taskId => ipcRenderer.invoke('task:delete-data', taskId),
  stopTask: taskId => ipcRenderer.invoke('task:stop', taskId),
  pathForFile: file => webUtils.getPathForFile(file),
  models: (endpoint: string, apiKey?: string, providerApi?: ProviderApi) => ipcRenderer.invoke('models:list', endpoint, apiKey, providerApi),
  modelsDetailed: (endpoint: string, apiKey?: string, providerApi?: ProviderApi) => ipcRenderer.invoke('models:details', endpoint, apiKey, providerApi),
  subscriptionModels: () => ipcRenderer.invoke('subscription:models'),
  subscriptionStatus: () => ipcRenderer.invoke('subscription:status'),
  subscriptionLogin: () => ipcRenderer.invoke('subscription:login'),
  subscriptionLogout: () => ipcRenderer.invoke('subscription:logout'),
  subscriptionTest: model => ipcRenderer.invoke('subscription:test', model),
  providerCatalog: (force?: boolean) => ipcRenderer.invoke('models:catalog', force),
  testModel: (endpoint, apiKey, model, api) => ipcRenderer.invoke('models:test', endpoint, apiKey, model, api),
  load: () => ipcRenderer.invoke('state:load'),
  taskTimeline: (taskId: string) => ipcRenderer.invoke('task:timeline', taskId),
  onAssistantTask: fn => { const listener = (_: unknown, task: Parameters<Parameters<ShunApi['onAssistantTask']>[0]>[0]) => fn(task); ipcRenderer.on('assistant:task', listener); return () => ipcRenderer.removeListener('assistant:task', listener) },
  assistantReply: input => ipcRenderer.invoke('assistant:reply', input),
  assistantOverview: input => ipcRenderer.invoke('assistant:overview', input),
  assistantMemoryUpdate: input => ipcRenderer.invoke('assistant:memory', input),
  assistantOpen: () => ipcRenderer.invoke('assistant:open'),
  providerConfiguration: () => ipcRenderer.invoke('providers:configuration'),
  save: (state, providerBase) => ipcRenderer.invoke('state:save', state, providerBase),
  selectTask: id => ipcRenderer.send('state:select', id),
  exportTask: task => ipcRenderer.invoke('task:export', task),
  importTask: () => ipcRenderer.invoke('task:import'),
  diff: (taskId, workspace, files, patches) => ipcRenderer.invoke('workspace:diff', taskId, workspace, files, patches),
  repository: workspace => ipcRenderer.invoke('workspace:repository', workspace),
  pluginViews: settings => ipcRenderer.invoke('plugins:views', settings),
  openPluginView: (settings, pluginId, viewId, workspace, taskId) => ipcRenderer.invoke('plugins:view-open', settings, pluginId, viewId, workspace, taskId),
  closePluginView: accessToken => ipcRenderer.invoke('plugins:view-close', accessToken),
  pluginViewInvoke: (pluginId, viewId, accessToken, method, payload, workspace, taskId) => ipcRenderer.invoke('plugins:view-invoke', pluginId, viewId, accessToken, method, payload, workspace, taskId),
  watchPluginWorkspace: (pluginId, viewId, accessToken, workspace, taskId) => ipcRenderer.invoke('plugins:workspace-watch', pluginId, viewId, accessToken, workspace, taskId),
  unwatchPluginWorkspace: subscriptionId => ipcRenderer.invoke('plugins:workspace-unwatch', subscriptionId),
  importPluginPackage: settings => ipcRenderer.invoke('plugins:package-import', settings),
  searchPluginMarketplace: (query, options) => ipcRenderer.invoke('plugins:store-search', query, options),
  pluginMarketplaceDetail: pluginId => ipcRenderer.invoke('plugins:store-detail', pluginId),
  installPluginFromMarketplace: (pluginId, version) => ipcRenderer.invoke('plugins:store-install', pluginId, version),
  restorePluginFromMarketplace: pluginId => ipcRenderer.invoke('plugins:store-restore', pluginId),
  pluginPreviousVersion: pluginId => ipcRenderer.invoke('plugins:store-previous', pluginId),
  pluginWithdrawals: () => ipcRenderer.invoke('plugins:withdrawals'),
  publisherIdentity: () => ipcRenderer.invoke('publisher:status'),
  requestPublisherCode: (email, handle) => ipcRenderer.invoke('publisher:request-code', email, handle),
  verifyPublisherCode: input => ipcRenderer.invoke('publisher:verify', input),
  unbindPublisher: () => ipcRenderer.invoke('publisher:unbind'),
  onPluginStoreProgress: fn => { const listener = (_: unknown, progress: PluginStoreProgress) => fn(progress); ipcRenderer.on('plugin:store-progress', listener); return () => ipcRenderer.removeListener('plugin:store-progress', listener) },
  consumePluginDeepLink: () => ipcRenderer.invoke('plugin:deep-link-consumed'),
  onPluginDeepLink: fn => { const listener = (_: unknown, url: string) => fn(url); ipcRenderer.on('plugin:deep-link', listener); return () => ipcRenderer.removeListener('plugin:deep-link', listener) },
  reloadPluginPackage: pluginId => ipcRenderer.invoke('plugins:package-reload', pluginId),
  removePluginPackage: pluginId => ipcRenderer.invoke('plugins:package-remove', pluginId),
  taskEvents: (taskId, afterSeq) => ipcRenderer.invoke('task:events', taskId, afterSeq),
  taskEventSequence: taskId => ipcRenderer.invoke('task:event-sequence', taskId),
  publishRemoteTaskState: (taskId: string, event: RemoteTaskStateEvent) => ipcRenderer.invoke('remote:task-state', taskId, event),
  schedules: taskId => ipcRenderer.invoke('schedule:list', taskId),
  createSchedule: input => ipcRenderer.invoke('schedule:create', input),
  updateSchedule: (id, patch) => ipcRenderer.invoke('schedule:update', id, patch),
  removeSchedule: id => ipcRenderer.invoke('schedule:remove', id),
  runSchedule: id => ipcRenderer.invoke('schedule:run', id),
  plugins: settings => ipcRenderer.invoke('plugins:list', settings),
  skills: settings => ipcRenderer.invoke('skills:list', settings),
  createSkill: request => ipcRenderer.invoke('skills:create', request),
  importSkills: settings => ipcRenderer.invoke('skills:import', settings),
  readSkill: (id, settings) => ipcRenderer.invoke('skills:read', id, settings),
  updateSkill: (id, content, settings) => ipcRenderer.invoke('skills:update', id, content, settings),
  removeSkill: (id, settings) => ipcRenderer.invoke('skills:remove', id, settings),
  installSkillPackage: (source, settings) => ipcRenderer.invoke('skills:package-install', source, settings),
  updateSkillPackage: (source, settings) => ipcRenderer.invoke('skills:package-update', source, settings),
  removeSkillPackage: (source, settings) => ipcRenderer.invoke('skills:package-remove', source, settings),
  pluginConnection: pluginId => ipcRenderer.invoke('plugins:connection-state', pluginId),
  connectPlugin: (pluginId, credential) => ipcRenderer.invoke('plugins:connect', pluginId, credential),
  disconnectPlugin: pluginId => ipcRenderer.invoke('plugins:disconnect', pluginId),
  compact: (req, instructions) => ipcRenderer.invoke('agent:compact', req, instructions),
  activeRuns: () => ipcRenderer.invoke('agent:active-runs'),
  run: (req: AgentRequest) => ipcRenderer.invoke('agent:run', req),
  interrupt: req => ipcRenderer.invoke('agent:interrupt', req),
  revisionPreview: (taskId, messageId, workspace) => ipcRenderer.invoke('agent:revision-preview', taskId, messageId, workspace),
  revise: req => ipcRenderer.invoke('agent:revise', req),
  cancel: (id: string) => ipcRenderer.send('agent:cancel', id),
  backgroundList: sessionId => ipcRenderer.invoke('background:list', sessionId),
  backgroundListAll: () => ipcRenderer.invoke('background:list-all'),
  backgroundOwnsEndpoint: (sessionId, url) => ipcRenderer.invoke('background:owns-endpoint', sessionId, url),
  backgroundOutput: (sessionId, taskId, afterSeq) => ipcRenderer.invoke('background:output', sessionId, taskId, afterSeq),
  backgroundStop: (sessionId, taskId) => ipcRenderer.invoke('background:stop', sessionId, taskId),
  updateState: () => ipcRenderer.invoke('updater:state'),
  checkForUpdate: () => ipcRenderer.invoke('updater:check'),
  downloadUpdate: () => ipcRenderer.invoke('updater:download'),
  installUpdate: () => ipcRenderer.invoke('updater:install'),
  windowState: () => ipcRenderer.invoke('window:state'),
  beginRemotePairing: () => ipcRenderer.invoke('remote:pair'),
  remoteDevices: () => ipcRenderer.invoke('remote:devices'),
  forgetRemoteDevice: (id: string) => ipcRenderer.invoke('remote:forget', id),
  pairRemoteDesktop: (pairingCode: string) => ipcRenderer.invoke('remote-client:pair', pairingCode),
  remoteDesktops: () => ipcRenderer.invoke('remote-client:desktops'),
  unpairRemoteDesktop: (id: string) => ipcRenderer.invoke('remote-client:unpair', id),
  requestRemoteDesktop: (id: string, kind: string, payload?: Record<string, unknown>) => ipcRenderer.invoke('remote-client:request', id, kind, payload),
  remotePreviewOpen: (input: RemotePreviewOpenInput) => ipcRenderer.invoke('remote-preview:open', input),
  remotePreviewClose: (sessionId: string) => ipcRenderer.invoke('remote-preview:close', sessionId),
  watchRemoteDesktopTasks: (desktopId: string, taskIds: string[]) => ipcRenderer.invoke('remote-client:watch', desktopId, taskIds),
  wakeRemoteDesktops: () => ipcRenderer.invoke('remote-client:wake'),
  saveRemoteFile: (desktopId: string, taskId: string, path: string) => ipcRenderer.invoke('remote-client:save', desktopId, taskId, path),
  // The same two actions on a picture the other machine holds, offered from the
  // picture itself: the file comes over the link and is copied or saved here.
  showRemoteAttachmentImageMenu: (desktopId: string, taskId: string, attachmentId: string) => ipcRenderer.send('remote-client:attachment-menu', desktopId, taskId, attachmentId),
  chooseRemoteFiles: () => ipcRenderer.invoke('remote-client:attach'),
  attachRemoteFilePaths: (desktopId: string, taskId: string, paths: string[]) => ipcRenderer.invoke('remote-client:attach-paths', desktopId, taskId, paths),
  attachRemoteFileData: (desktopId: string, taskId: string, files: Array<{ name: string; data: ArrayBuffer }>) => ipcRenderer.invoke('remote-client:attach-data', desktopId, taskId, files),
  listWorkspaceFiles: (root: string, path?: string, includeHidden?: boolean) => ipcRenderer.invoke('workspace:files', root, path, includeHidden),
  onRemoteDesktopEvent: fn => { const listener = (_: unknown, batch: RemoteDesktopEventBatch) => fn(batch); ipcRenderer.on('remote-client:event', listener); return () => ipcRenderer.removeListener('remote-client:event', listener) },
  onRemoteDesktopConnection: fn => { const listener = (_: unknown, event: RemoteDesktopConnectionEvent) => fn(event); ipcRenderer.on('remote-client:state', listener); return () => ipcRenderer.removeListener('remote-client:state', listener) },
  onRemoteDesktopTerminal: fn => { const listener = (_: unknown, frame: RemoteTerminalFrame) => fn(frame); ipcRenderer.on('remote-client:terminal', listener); return () => ipcRenderer.removeListener('remote-client:terminal', listener) },
  onRemoteRequest: fn => {
    remoteRequestHandler = fn
    void drainRemoteRequests()
    return () => {
      queueMicrotask(() => {
        if (remoteRequestHandler === fn) remoteRequestHandler = undefined
      })
    }
  },
  onRemoteNotice: fn => {
    remoteNoticeHandler = fn
    for (const notice of queuedRemoteNotices.splice(0)) fn(notice)
    return () => {
      if (remoteNoticeHandler === fn) remoteNoticeHandler = undefined
    }
  },
  onPairDevice: fn => { const listener = () => fn(); ipcRenderer.on('ui:pair-device', listener); return () => ipcRenderer.removeListener('ui:pair-device', listener) },
  onSettings: fn => { const listener = () => fn(); ipcRenderer.on('ui:settings', listener); return () => ipcRenderer.removeListener('ui:settings', listener) },
  onPluginPackage: fn => { const listener = (_: unknown, event: PluginPackageEvent) => fn(event); ipcRenderer.on('plugin:package-changed', listener); return () => ipcRenderer.removeListener('plugin:package-changed', listener) },
  onPluginWorkspace: fn => { const listener = (_: unknown, event: PluginWorkspaceChange) => fn(event); ipcRenderer.on('plugin:workspace-changed', listener); return () => ipcRenderer.removeListener('plugin:workspace-changed', listener) },
  onWorkspaceUnavailable: fn => { const listener = (_: unknown, event: WorkspaceUnavailableEvent) => fn(event); ipcRenderer.on('workspace:unavailable', listener); return () => ipcRenderer.removeListener('workspace:unavailable', listener) },
  onPluginViewProgress: fn => { const listener = (_: unknown, event: PluginViewProgress) => fn(event); ipcRenderer.on('plugin:view-progress', listener); return () => ipcRenderer.removeListener('plugin:view-progress', listener) },
  onTerminalEvent: (fn: (event: TerminalSessionEvent) => void) => { const listener = (_: unknown, event: TerminalSessionEvent) => fn(event); ipcRenderer.on('terminal:event', listener); return () => ipcRenderer.removeListener('terminal:event', listener) },
  onEvent: fn => {
    agentEventListeners.add(fn)
    if (taskEventListeners.size) for (const event of pendingAgentEvents.splice(0)) fn(event)
    return () => agentEventListeners.delete(fn)
  },
  onRunState: fn => {
    runStateListeners.add(fn)
    for (const state of pendingRunStates.splice(0)) fn(state)
    return () => runStateListeners.delete(fn)
  },
  onTaskEvent: fn => {
    taskEventListeners.add(fn)
    for (const event of pendingTaskEvents.splice(0)) fn(event)
    if (agentEventListeners.size) for (const event of pendingAgentEvents.splice(0)) for (const listener of agentEventListeners) listener(event)
    return () => taskEventListeners.delete(fn)
  },
  onScheduleEvent: fn => { const listener = (_: unknown, event: LocalScheduleEvent) => fn(event); ipcRenderer.on('schedule:event', listener); return () => ipcRenderer.removeListener('schedule:event', listener) },
  onBackgroundEvent: fn => { const listener = (_: unknown, event: BackgroundEvent) => fn(event); ipcRenderer.on('background:event', listener); return () => ipcRenderer.removeListener('background:event', listener) },
  onUpdate: fn => { const listener = (_: unknown, state: UpdateState) => fn(state); ipcRenderer.on('updater:state', listener); return () => ipcRenderer.removeListener('updater:state', listener) },
  onWindowState: fn => { const listener = (_: unknown, state: WindowState) => fn(state); ipcRenderer.on('window:state', listener); return () => ipcRenderer.removeListener('window:state', listener) }
}
contextBridge.exposeInMainWorld('shun', api)

contextBridge.exposeInMainWorld('shunHost', {
  call: (method: string, input: Record<string, unknown> = {}) => ipcRenderer.invoke('host:call', method, input),
  onSelect: (listener: (taskId: string) => void) => {
    const handler = (_event: unknown, taskId: string) => listener(taskId)
    ipcRenderer.on('host:select', handler)
    return () => ipcRenderer.removeListener('host:select', handler)
  },
})
