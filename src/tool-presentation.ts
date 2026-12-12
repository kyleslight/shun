import type { ToolEvent } from './shared.ts'

export function webSearchQuery(input: Record<string, unknown>) {
  if (typeof input.query === 'string' && input.query.trim()) return input.query.trim()
  return Array.isArray(input.queries) ? input.queries.find((query): query is string => typeof query === 'string' && Boolean(query.trim()))?.trim() || '' : ''
}

export function webReadUrl(input: Record<string, unknown>) {
  if (typeof input.url === 'string' && input.url.trim()) return input.url.trim()
  return Array.isArray(input.urls) ? input.urls.find((url): url is string => typeof url === 'string' && Boolean(url.trim()))?.trim() || '' : ''
}

export function isShellTool(tool: Pick<ToolEvent, 'name'> | string) {
  const name = typeof tool === 'string' ? tool : tool.name
  return name === 'bash' || name === 'run'
}

export function shellCommand(tool: Pick<ToolEvent, 'name' | 'input'>) {
  if (!isShellTool(tool)) return ''
  try {
    const command = JSON.parse(tool.input || '{}').command
    return typeof command === 'string' ? command.trim() : ''
  } catch {
    return ''
  }
}

export type ProductToolPresentation = {
  title: string
  detail: string
  kind: 'github' | 'figma' | 'gmail' | 'render' | 'cloudflare' | 'sites' | 'browser' | 'desktop' | 'ios' | 'godot' | 'skill' | 'schedule' | 'background' | 'web'
}

export function productToolPresentation(tool: Pick<ToolEvent, 'name' | 'input' | 'output' | 'state'>): ProductToolPresentation | undefined {
  // A record is replaced when it changes, never edited in place, so the answer for one
  // record stays the answer. Remembering it against that record keeps a conversation
  // redraw — which happens on every streamed token — from re-parsing every tool input
  // and re-deriving every URL on the way past.
  const remembered = presentations.get(tool)
  if (remembered) return remembered.presentation
  const presentation = readProductToolPresentation(tool)
  presentations.set(tool, { presentation })
  return presentation
}

const presentations = new WeakMap<object, { presentation: ProductToolPresentation | undefined }>()

function readProductToolPresentation(tool: Pick<ToolEvent, 'name' | 'input' | 'output' | 'state'>): ProductToolPresentation | undefined {
  const input = structuredInput(tool.input), failed = tool.state === 'error'
  const skill = tool.name === 'read' ? skillInstructionName(input.path) : ''
  if (skill) return skillPresentation(failed ? 'Skill instructions read failed' : 'Read Skill instructions', `${skill} · instructions`)
  switch (tool.name) {
    case 'history_read_result': return {
      title: failed ? 'Original result read failed' : tool.state === 'running' ? 'Reading original result' : 'Read original result',
      detail: 'This conversation', kind: 'web',
    }
    case 'web_history_read': return {
      title: failed ? 'Earlier source read failed' : tool.state === 'running' ? 'Reading earlier source' : 'Read earlier source',
      detail: 'This conversation', kind: 'web',
    }
    case 'github_repo_list': return {
      title: failed ? 'GitHub repository listing failed' : 'Listed GitHub repositories',
      detail: input.owner ? `${input.owner} repositories` : 'my repositories',
      kind: 'github',
    }
    case 'github_repository': return {
      title: failed ? 'GitHub repository lookup failed' : 'Read GitHub repository',
      detail: input.repo || 'current workspace repository',
      kind: 'github',
    }
    case 'github_pr_list': return githubPresentation(failed ? 'GitHub pull request listing failed' : 'Listed GitHub pull requests', input.repo)
    case 'github_pr_read': return githubPresentation(failed ? 'GitHub pull request read failed' : 'Read GitHub pull request', numberedTarget(input.repo, input.number))
    case 'github_pr_create': return githubPresentation(failed ? 'GitHub pull request creation failed' : 'Created GitHub pull request', input.repo || input.title)
    case 'github_issue_list': return githubPresentation(failed ? 'GitHub issue listing failed' : 'Listed GitHub issues', input.repo)
    case 'github_run_list': return githubPresentation(failed ? 'GitHub Actions read failed' : 'Listed GitHub Actions runs', input.repo || input.branch)
    case 'figma_read_design': return figmaPresentation(failed ? 'Figma design read failed' : 'Read Figma design', input.url)
    case 'figma_render_node': return figmaPresentation(failed ? 'Figma node render failed' : 'Rendered Figma node', input.url)
    case 'figma_list_assets': return figmaPresentation(failed ? 'Figma asset listing failed' : 'Listed Figma assets', input.url)
    case 'figma_read_variables': return figmaPresentation(failed ? 'Figma variable read failed' : 'Read Figma variables', input.url)
    case 'gmail_label_list': return gmailPresentation(failed ? 'Gmail label listing failed' : 'Listed Gmail labels', 'mailbox labels')
    case 'gmail_message_list': return gmailPresentation(failed ? 'Gmail search failed' : 'Searched Gmail messages', input.query || 'recent mail')
    case 'gmail_message_read': return gmailPresentation(failed ? 'Gmail message read failed' : 'Read Gmail message', input.message_id)
    case 'gmail_thread_read': return gmailPresentation(failed ? 'Gmail thread read failed' : 'Read Gmail thread', input.thread_id)
    case 'gmail_attachment_import': return gmailPresentation(failed ? 'Gmail attachment import failed' : 'Imported Gmail attachment', input.filename)
    case 'gmail_message_modify': return gmailPresentation(failed ? 'Gmail message update failed' : gmailActionTitle(input.action), input.message_id)
    case 'gmail_draft_create': return gmailPresentation(failed ? 'Gmail draft creation failed' : 'Created Gmail draft', input.subject)
    case 'gmail_message_send': return gmailPresentation(failed ? 'Gmail send failed' : 'Sent Gmail message', gmailRecipients(input.to))
    case 'gmail_draft_send': return gmailPresentation(failed ? 'Gmail draft send failed' : 'Sent Gmail draft', input.draft_id)
    case 'render_service_list': return renderPresentation(failed ? 'Render service listing failed' : 'Listed Render services', input.name || input.owner_id || 'connected workspaces')
    case 'render_service_read': return renderPresentation(failed ? 'Render service read failed' : 'Read Render service', input.service_id)
    case 'render_deploy_list': return renderPresentation(failed ? 'Render deploy listing failed' : 'Listed Render deploys', input.service_id)
    case 'render_logs': return renderPresentation(failed ? 'Render log read failed' : 'Read Render logs', input.resource_id)
    case 'render_deploy_trigger': return renderPresentation(failed ? 'Render deployment failed' : 'Triggered Render deployment', input.service_id)
    case 'cloudflare_account_list': return cloudflarePresentation(failed ? 'Cloudflare account listing failed' : 'Listed Cloudflare accounts', input.name || cloudflareAccountName(tool.output) || 'Cloudflare accounts')
    case 'cloudflare_zone_list': return cloudflarePresentation(failed ? 'Cloudflare zone listing failed' : 'Listed Cloudflare zones', input.name || cloudflareAccountName(tool.output) || 'Cloudflare zones')
    case 'cloudflare_dns_record_list': return cloudflarePresentation(failed ? 'Cloudflare DNS read failed' : 'Listed Cloudflare DNS records', input.name || 'DNS records')
    case 'cloudflare_dns_record_create': return cloudflarePresentation(failed ? 'Cloudflare DNS record creation failed' : 'Created Cloudflare DNS record', input.name)
    case 'cloudflare_worker_list': return cloudflarePresentation(failed ? 'Cloudflare Worker listing failed' : 'Listed Cloudflare Workers', 'Cloudflare Workers')
    case 'cloudflare_worker_deployment_list': return cloudflarePresentation(failed ? 'Worker deployment listing failed' : 'Listed Worker deployments', input.script_name)
    case 'cloudflare_pages_project_list': return cloudflarePresentation(failed ? 'Pages project listing failed' : 'Listed Pages projects', 'Cloudflare Pages')
    case 'cloudflare_pages_deployment_list': return cloudflarePresentation(failed ? 'Pages deployment listing failed' : 'Listed Pages deployments', input.project_name)
    case 'cloudflare_pages_deployment_logs': return cloudflarePresentation(failed ? 'Pages deployment log read failed' : 'Read Pages deployment logs', input.project_name)
    case 'cloudflare_pages_deployment_retry': return cloudflarePresentation(failed ? 'Pages deployment retry failed' : 'Retried Pages deployment', input.project_name)
    case 'cloudflare_cache_purge': return cloudflarePresentation(failed ? 'Cloudflare cache purge failed' : 'Purged Cloudflare cache', input.purge_everything ? 'entire zone cache' : cacheTargets(input.files))
    case 'sites_list': return sitesPresentation(failed ? 'Site listing failed' : 'Listed published sites', 'sites published from this computer')
    case 'sites_publish': return sitesPresentation(failed ? 'Publishing failed' : 'Published site', sitesTarget(tool, input))
    case 'sites_access': return sitesPresentation(failed ? 'Site visibility change failed' : 'Changed site visibility', input.slug)
    case 'sites_delete': return sitesPresentation(failed ? 'Site deletion failed' : 'Took site down', input.slug)
    case 'sites_setup': return sitesPresentation(failed ? 'Publishing setup failed' : 'Set up publishing', input.base_domain || input.zone_id)
    case 'background_start': {
      if (input.wait_until_exit === true) return finiteProcessPresentation(tool, input)
      return backgroundPresentation(failed ? 'Background process start failed' : 'Started background process', input.label || backgroundCommandTarget(input.command))
    }
    case 'background_list': return backgroundPresentation(failed ? 'Background process listing failed' : 'Listed background processes', 'task-owned processes')
    case 'background_output': return backgroundPresentation(failed ? 'Background output read failed' : 'Read background output', input.until ? `until ${input.until}` : '')
    case 'background_stop': return backgroundPresentation(failed ? 'Background process stop failed' : 'Stopped background process', backgroundTaskTarget(tool.output))
    case 'presentation_create': return { title: failed ? 'Presentation creation failed' : 'Created presentation', detail: typeof input.output_path === 'string' ? input.output_path.split(/[\\/]/).pop() || '' : '', kind: 'skill' }
    case 'skill_search': return skillPresentation(failed ? 'Skill search failed' : 'Searched installed Skills', input.query || 'installed Skills')
    case 'browser_debug': return {
      title: failed ? 'Preview page inspection failed' : 'Inspected preview page',
      detail: compactUrl(input.url || 'Browser Preview'),
      kind: 'browser',
    }
    case 'browser_preview_act': return {
      title: failed ? 'Preview page interaction failed' : browserPreviewActionTitle(input.action?.type),
      detail: compactUrl(input.action?.url || input.action?.selector || input.action?.ref || 'Browser Preview'),
      kind: 'browser',
    }
    case 'browser_tabs': return browserPresentation(failed ? 'Chrome tab listing failed' : 'Listed Chrome tabs', 'existing Chrome')
    case 'browser_claim': return browserPresentation(failed ? 'Chrome tab claim failed' : 'Claimed Chrome tab', browserPageTarget(tool.output, 'Selected Chrome tab'))
    case 'browser_open': return browserPresentation(failed ? 'Chrome tab open failed' : 'Opened Chrome tab', browserPageTarget(tool.output, input.link_ref ? 'Email link' : compactUrl(input.url || 'Chrome')))
    case 'browser_snapshot': return browserPresentation(failed ? 'Chrome inspection failed' : 'Inspected Chrome tab', browserPageTarget(tool.output, 'Current Chrome tab'))
    case 'browser_navigate': return browserPresentation(failed ? 'Chrome navigation failed' : 'Navigated Chrome tab', browserPageTarget(tool.output, compactUrl(input.url || 'Chrome')))
    case 'browser_act': return browserPresentation(failed ? 'Chrome interaction failed' : 'Interacted with Chrome tab', browserPageTarget(tool.output, 'Current Chrome tab'))
    case 'browser_fast': return browserFastPresentation(tool.output)
    case 'browser_download': return browserPresentation(failed ? 'Chrome download failed' : 'Downloaded from Chrome', downloadedFile(tool.output) || 'Current Chrome tab')
    case 'browser_download_wait': return browserPresentation(failed ? 'Chrome download wait failed' : 'Waited for Chrome download', downloadedFile(tool.output) || 'Current Chrome tab')
    case 'browser_release': return browserPresentation(failed ? 'Chrome release failed' : 'Released Chrome tab', browserPageTarget(tool.output, 'Current Chrome tab'))
    case 'desktop_windows': return desktopPresentation(failed ? 'Desktop window listing failed' : 'Listed windows on this computer', 'on-screen windows')
    case 'desktop_elements': return desktopPresentation(failed ? 'Reading window controls failed' : 'Read controls in a window', desktopTarget(input.window))
    case 'desktop_fast': return desktopFastPresentation(tool.output, input)
    case 'desktop_snapshot': return desktopPresentation(failed ? 'Desktop capture failed' : 'Inspected this computer', desktopTarget(input.window))
    case 'desktop_act': return desktopPresentation(failed ? 'Desktop action failed' : desktopActionTitle(input.action), [desktopActionName(input.action), desktopTarget(input.window)].filter(Boolean).join(' · '))
    case 'ios_simulator_devices': return iosPresentation(failed ? 'iOS Simulator device listing failed' : 'Listed iOS Simulator devices', 'local Xcode runtimes')
    case 'ios_simulator_device': return iosPresentation(failed ? 'iOS Simulator device operation failed' : input.action === 'shutdown' ? 'Shut down iOS Simulator' : 'Booted iOS Simulator', input.device)
    case 'ios_simulator_app': return iosPresentation(failed ? 'iOS Simulator app operation failed' : iosAppTitle(input.action), input.bundle_id || input.app_path || input.url || input.device)
    case 'ios_simulator_setting': return iosPresentation(failed ? 'iOS Simulator setting failed' : 'Changed iOS Simulator state', [input.action, input.value].filter(Boolean).join(' · ') || input.device)
    case 'ios_simulator_snapshot': return iosPresentation(failed ? 'iOS Simulator inspection failed' : 'Inspected iOS Simulator', input.device)
    case 'ios_simulator_act': return iosPresentation(failed ? 'iOS Simulator interaction failed' : 'Interacted with iOS Simulator', [input.action, input.device].filter(Boolean).join(' · '))
    case 'godot_project_inspect': return godotPresentation(failed ? 'Godot project inspection failed' : 'Inspected Godot project', input.project_path || 'task workspace')
    case 'godot_script_check': return godotPresentation(failed ? 'Godot script check failed' : 'Checked Godot script', input.script_path)
    case 'godot_project_import': return godotPresentation(failed ? 'Godot project import failed' : 'Refreshed Godot imports', input.project_path || 'task workspace')
    case 'skill_catalog_search': return skillPresentation(failed ? 'Skill catalog search failed' : 'Searched installable Skills', input.query || 'public Skill sources')
    case 'skill_create': return skillPresentation(failed ? 'Skill creation failed' : 'Created Skill', input.name)
    case 'skill_update': return skillPresentation(failed ? 'Skill update failed' : 'Updated Skill', input.name)
    case 'skill_install': return skillPresentation(
      failed ? 'Skill installation failed' : tool.output?.includes('"selection_required"') ? 'Reviewed Skill source' : 'Installed Skill',
      input.source,
    )
    case 'skill_remove': return skillPresentation(failed ? 'Skill removal failed' : 'Removed Skills', Array.isArray(input.names) ? input.names.join(', ') : 'user-installed Skills')
    case 'installed_skill_list': return skillPresentation(failed ? 'Installed Skill listing failed' : 'Listed installed Skills', 'Shun Skills')
    case 'installed_skill_read': return skillPresentation(failed ? 'Installed Skill read failed' : 'Read installed Skill', input.skill_id)
    case 'skill_run': {
      const operation = input.command || (Array.isArray(input.args) ? input.args[0] : '')
      return skillPresentation(failed ? 'Skill script failed' : 'Ran Skill script', [input.skill, operation || input.script].filter(Boolean).join(' · '))
    }
    case 'plugin_tool_search': return { title: failed ? 'Plugin tool discovery failed' : 'Prepared plugin tools', detail: '', kind: 'skill' }
    case 'plugin_view_present': return { title: failed ? 'Plugin view unavailable' : 'Opened plugin view', detail: [input.plugin_id, input.view_id].filter(Boolean).join(' · '), kind: 'skill' }
    case 'memory_search': return { title: failed ? 'Memory search failed' : 'Read memory', detail: String(input.query || input.scope || ''), kind: 'skill' }
    case 'memory_update': return { title: failed ? 'Memory update failed' : input.remove ? 'Forgot memory' : 'Updated memory', detail: '', kind: 'skill' }
    case 'assistant_task_update': return { title: failed ? 'Task could not be updated' : 'Updated task', detail: '', kind: 'background' }
    case 'assistant_task_continue': return { title: failed ? 'Task could not continue' : 'Continued task', detail: '', kind: 'background' }
    case 'assistant_task_start': return { title: failed ? 'Task could not start' : 'Started task', detail: String(input.title || ''), kind: 'background' }
    case 'assistant_task_read': return { title: failed ? 'Task could not be read' : 'Read task activity', detail: '', kind: 'background' }
    case 'assistant_publish': return { title: failed ? 'Update could not be delivered' : 'Shared assistant update', detail: '', kind: 'background' }
    case 'schedule_create': return schedulePresentation(failed ? 'Scheduled task creation failed' : 'Created scheduled task', input.name || scheduleTriggerDetail(input))
    case 'schedule_list': return schedulePresentation(failed ? 'Scheduled task listing failed' : 'Listed scheduled tasks', 'this task')
    case 'schedule_update': return schedulePresentation(failed ? 'Scheduled task update failed' : 'Updated scheduled task', input.name || input.status || 'this task')
    case 'schedule_delete': return schedulePresentation(failed ? 'Scheduled task deletion failed' : 'Deleted scheduled task', 'this task')
    default: return undefined
  }
}

function browserPreviewActionTitle(action: unknown) {
  const titles: Record<string, string> = {
    navigate: 'Navigated preview page', back: 'Went back in preview page', forward: 'Went forward in preview page', refresh: 'Refreshed preview page',
    click: 'Clicked preview page', fill: 'Entered text in preview page', press: 'Used keyboard in preview page', select: 'Selected preview page option', scroll: 'Scrolled preview page',
  }
  return titles[String(action || '')] || 'Interacted with preview page'
}

export function productToolOutputForDisplay(tool: Pick<ToolEvent, 'name' | 'input' | 'state' | 'output'>) {
  const output = String(tool.output || '')
  if (productToolPresentation(tool)?.kind === 'browser') return browserOutputForDisplay(output)
  if (tool.name !== 'read') return output
  const presentation = productToolPresentation(tool)
  if (presentation?.kind !== 'skill') return output
  const path = String(structuredInput(tool.input).path || '')
  if (!path) return output
  const replacement = presentation.detail
  return output
    .split(path).join(replacement)
    .split(path.replace(/\\/g, '/')).join(replacement)
}

const browserInternalFields = new Set([
  'id', 'session_id', 'tab_id', 'taskId', 'createdByRunId', 'tabId', 'windowId', 'owned',
  'createdAt', 'updatedAt', 'lastSnapshotAt', 'lastScreenshotAt',
])

function browserOutputForDisplay(output: string) {
  if (!output.trim()) return output
  try { return JSON.stringify(stripBrowserInternalFields(JSON.parse(output)), null, 2) } catch { return output }
}

function stripBrowserInternalFields(value: any): any {
  if (Array.isArray(value)) return value.map(stripBrowserInternalFields)
  if (!value || typeof value !== 'object') return value
  return Object.fromEntries(Object.entries(value)
    .filter(([key]) => !browserInternalFields.has(key))
    .map(([key, child]) => [key, stripBrowserInternalFields(child)]))
}

function structuredInput(value: string): Record<string, any> {
  try {
    const parsed = JSON.parse(value || '{}')
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {}
  } catch {
    return {}
  }
}

function githubPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'current workspace repository'), kind: 'github' }
}

function figmaPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: compactUrl(target), kind: 'figma' }
}

function gmailPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Gmail').slice(0, 160), kind: 'gmail' }
}

function gmailActionTitle(action: unknown) {
  const titles: Record<string, string> = {
    mark_read: 'Marked Gmail message read', mark_unread: 'Marked Gmail message unread', archive: 'Archived Gmail message',
    star: 'Starred Gmail message', unstar: 'Unstarred Gmail message', trash: 'Moved Gmail message to trash', untrash: 'Restored Gmail message from trash',
  }
  return titles[String(action || '')] || 'Updated Gmail message'
}

function gmailRecipients(value: unknown) {
  return Array.isArray(value) ? value.map(String).slice(0, 3).join(', ') : 'Gmail recipients'
}

function renderPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Render').slice(0, 160), kind: 'render' }
}

function browserPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Chrome').slice(0, 100), kind: 'browser' }
}

function iosPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'iOS Simulator').slice(0, 160), kind: 'ios' }
}

function desktopPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'this Mac').slice(0, 160), kind: 'desktop' }
}

/** A window is named by the user's own words for it, never by a placeholder. */
function desktopTarget(value: unknown) {
  const text = String(value ?? '').trim()
  if (!text || text === 'frontmost') return 'frontmost window'
  if (text === 'screen') return 'whole screen'
  return /^\d+$/.test(text) ? `window ${text}` : text
}

function desktopActionName(action: unknown) {
  const names: Record<string, string> = {
    click: 'click', double_click: 'double click', right_click: 'right click', drag: 'drag',
    scroll: 'scroll', type: 'type', key: 'key', focus: 'raise', press: 'press', set_value: 'set value',
  }
  return names[String(action || '')] || ''
}

function desktopActionTitle(action: unknown) {
  const titles: Record<string, string> = {
    click: 'Clicked on this computer', double_click: 'Double-clicked on this computer', right_click: 'Right-clicked on this computer',
    drag: 'Dragged on this computer', scroll: 'Scrolled on this computer', type: 'Typed on this computer',
    key: 'Pressed a key on this computer', focus: 'Raised a window on this computer',
    press: 'Pressed a control on this computer', set_value: 'Set a control value on this computer',
  }
  return titles[String(action || '')] || 'Acted on this computer'
}

function godotPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Godot project').slice(0, 160), kind: 'godot' }
}

function iosAppTitle(action: unknown) {
  const titles: Record<string, string> = {
    install: 'Installed iOS app', uninstall: 'Uninstalled iOS app', launch: 'Launched iOS app',
    terminate: 'Terminated iOS app', open_url: 'Opened URL in iOS Simulator',
  }
  return titles[String(action || '')] || 'Controlled iOS app'
}

/**
 * A fast browser step is reported by what it did to the page, not by the name of
 * the tool: a completed goal names the page it reached, and an escalation names
 * the goal it handed back.
 */
/**
 A fast desktop step is reported by what it did to the window, not by the tool's
 name: a completed subgoal names it, and an escalation says the main model has it.
 */
function desktopFastPresentation(output: unknown, input: Record<string, any>): ProductToolPresentation {
  const value = structuredInput(String(output || ''))
  const goal = typeof input.goal === 'string' ? input.goal.slice(0, 80) : String(value?.goal || '')
  const titles: Record<string, string> = {
    completed: 'Completed fast desktop goal',
    escalate: 'Fast desktop control handed back',
    max_steps: 'Fast desktop goal reached its step limit',
    error: 'Fast desktop control failed',
  }
  const status = String(value?.status || '')
  return desktopPresentation(titles[status] || 'Ran fast desktop steps', goal || desktopTarget(input.window))
}

function browserFastPresentation(output: unknown): ProductToolPresentation {
  const value = structuredInput(String(output || ''))
  const titles: Record<string, string> = {
    completed: 'Completed fast browser goal',
    escalate: 'Fast browser control handed back',
    max_steps: 'Fast browser goal reached its step limit',
    timeout: 'Fast browser goal ran out of time',
    error: 'Fast browser control failed',
    parallel: 'Ran fast browser goals at once',
  }
  if (Array.isArray(value.results)) {
    const done = value.results.filter((item: any) => item?.status === 'completed').length
    const held = value.results.filter((item: any) => item?.status === 'escalate').length
    const failed = value.results.length - done - held
    return browserPresentation('Ran fast browser goals at once', [
      `${done} of ${value.results.length} completed`,
      held ? `${held} handed back` : '',
      failed ? `${failed} failed` : '',
    ].filter(Boolean).join(' · '))
  }
  const steps = Array.isArray(value.steps) ? value.steps.length : 0
  const goal = String(value.goal || '').replace(/\s+/g, ' ').trim().slice(0, 90)
  const detail = value.final && typeof value.final === 'object'
    ? browserPageTarget(JSON.stringify(value.final), 'Current Chrome tab')
    : [goal || 'Delegated browser goal', steps ? `${steps} step${steps === 1 ? '' : 's'}` : ''].filter(Boolean).join(' · ')
  return browserPresentation(titles[String(value.status || '')] || 'Ran fast browser steps', detail)
}

function browserPageTarget(output: unknown, fallback: string) {
  const value = structuredInput(String(output || ''))
  const title = String(value.title || '').replace(/\s+/g, ' ').trim()
  const host = urlHost(value.url)
  if (title && host && !title.toLowerCase().includes(host.toLowerCase())) return `${title} · ${host}`
  return title || host || fallback
}

function downloadedFile(output: unknown) {
  const value = structuredInput(String(output || ''))
  const path = String(value.filename || value.fileName || value.path || '').trim()
  return path.split(/[\\/]/).pop() || ''
}

function urlHost(value: unknown) {
  try { return new URL(String(value || '')).hostname.replace(/^www\./, '') } catch { return '' }
}

function skillPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Skill').slice(0, 160), kind: 'skill' }
}

function schedulePresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Scheduled task').slice(0, 160), kind: 'schedule' }
}

function backgroundPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || '').replace(/\s+/g, ' ').trim().slice(0, 100), kind: 'background' }
}

function backgroundCommandTarget(command: unknown) {
  return String(command || '').replace(/\s+/g, ' ').trim().slice(0, 100)
}

function backgroundTaskTarget(output: unknown) {
  const task = structuredInput(String(output || ''))
  return String(task.label || task.command || '').replace(/\s+/g, ' ').trim().slice(0, 100)
}

function scheduleTriggerDetail(input: Record<string, any>) {
  if (input.at) return String(input.at)
  return [input.cron, input.timezone].filter(Boolean).join(' · ')
}

function cloudflarePresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Cloudflare').slice(0, 160), kind: 'cloudflare' }
}

function sitesPresentation(title: string, target: unknown): ProductToolPresentation {
  return { title, detail: String(target || 'Sites').replace(/\s+/g, ' ').trim().slice(0, 160), kind: 'sites' }
}

/** A publish is identified by the URL it produced, which is the whole outcome. */
function sitesTarget(tool: Pick<ToolEvent, 'output'>, input: Record<string, string>) {
  const value = structuredInput(String(tool.output || ''))
  const url = String(value.site?.url || value.url || '').trim()
  if (url) return url
  return String(input.slug || input.path || 'site').trim()
}

function cloudflareAccountName(output: unknown) {
  const value = structuredInput(String(output || ''))
  const rows = Array.isArray(value.result) ? value.result : Array.isArray(value) ? value : []
  const first = rows[0]
  return String(first?.account?.name || first?.name || '').replace(/\s+/g, ' ').trim().slice(0, 100)
}

function cacheTargets(files: unknown) {
  const urls = Array.isArray(files) ? files : []
  const hosts = [...new Set(urls.map(urlHost).filter(Boolean))]
  const count = urls.length
  return [hosts.slice(0, 2).join(', '), `${count} URL${count === 1 ? '' : 's'}`].filter(Boolean).join(' · ')
}

function skillInstructionName(value: unknown) {
  const path = String(value || '').replace(/\\/g, '/')
  return path.match(/(?:^|\/)\.shun\/skills\/([^/]+)\/SKILL\.md$/i)?.[1]
    || path.match(/(?:^|\/)\.shun\/resources\/plugin-skills\/[^/]+\/([^/]+)\/SKILL\.md$/i)?.[1]
    || ''
}

function numberedTarget(repo: unknown, number: unknown) {
  const prefix = repo ? `${String(repo)} · ` : ''
  return `${prefix}#${String(number || '?')}`
}

function compactUrl(value: unknown) {
  const raw = String(value || 'Figma link')
  try {
    const url = new URL(raw)
    return `${url.hostname}${url.pathname}`.slice(0, 100)
  } catch {
    return raw.slice(0, 100)
  }
}

function finiteProcessPresentation(tool: Pick<ToolEvent, 'state' | 'output'>, input: Record<string, unknown>): ProductToolPresentation {
  let report: { task?: { state?: string; elapsed_ms?: number; lastOutputAt?: number | null }; output?: Array<{ text?: string }> } = {}
  try { const parsed = JSON.parse(tool.output || '{}'); if (parsed && typeof parsed === 'object') report = parsed } catch {}
  const failed = tool.state === 'error' || report.task?.state === 'failed'
  const active = tool.state === 'running' && !['exited', 'failed', 'stopped'].includes(report.task?.state || '')
  const elapsed = typeof report.task?.elapsed_ms === 'number' ? `${Math.max(0, Math.floor(report.task.elapsed_ms / 1000))}s` : ''
  const chunks = Array.isArray(report.output) ? report.output : []
  const latest = chunks.map(chunk => typeof chunk.text === 'string' ? chunk.text : '').join('').trim().split('\n').at(-1)?.trim().slice(0, 160)
  return backgroundPresentation(failed ? 'Process failed' : active ? 'Process running' : 'Process finished', [input.label || backgroundCommandTarget(input.command), elapsed, latest || (active ? 'No output yet' : 'Output ready for review')].filter(Boolean).join(' · '))
}
