// Keep the native UI on the same authenticated transport and event projection as the CLI.
import { createInterface } from 'node:readline'
import { createHostClient, verifyHost } from '../../src/host/client.ts'
import { applyHostEvent, hostToolLabel, attachmentLabel } from '../../src/host/protocol.ts'

process.stdout.on('error', error => {
  if (error.code === 'EPIPE') process.exit(0)
  throw error
})
import { configuredProviderLogoId } from '../../src/renderer/src/provider-logo.ts'
import { accentPalette } from '../../src/renderer/src/accent.ts'
import { turnAwaitsModelOutput, turnIsCompacting } from '../../src/renderer/src/task-runtime.ts'
import { activityBlocks, meter } from './display.mjs'
import { existsSync } from 'node:fs'
import { readFile, stat } from 'node:fs/promises'
import { TimelineStore } from '../../src/main/timeline-store.ts'
import { desktopStatePath } from '../../src/host/provider-settings.ts'
import { basename,dirname,join } from 'node:path'
import { hostPaths } from '../../src/host/paths.ts'
import { scheduleDraft, scheduleTriggerFromDraft, sortSchedules, scheduleSummary } from '../../src/schedule-editor.ts'
import { pairingImageOptions } from '../../src/desktop-pairing.ts'
import { conversationModels, normalizeProviderModels, turnTools } from '../../src/conversation-display.ts'
import { taskGroups, sortTasksForSidebar, sidebarTaskPageSize } from '../../src/renderer/src/sidebar-task-order.ts'
import { clearTaskSearchIndex, searchStartedTasks } from '../../src/renderer/src/task-search.ts'
const stateFile = desktopStatePath()
const timelines = stateFile && new TimelineStore(join(dirname(stateFile),'timelines'))
import {nativeClient} from './native-client.mjs'
const fixture = process.env.SHUN_HOME && process.env.SHUN_TEST_TRANSPORT==='1'
const call = fixture ? createHostClient() : nativeClient()
let devices
function mobile(){
  if (!devices) {
    if (!stateFile || !process.execPath.endsWith('/shun-bridge')) throw Error('Open the installed desktop app to pair.')
    devices=import('./mobile.mjs').then(m=>m.startMobile(call,dirname(stateFile),join(dirname(process.execPath),'ShunPairing')))
    devices.catch(()=>{devices=undefined})
  }
  return devices
}
if (!fixture && process.argv.includes('--phone-host')) void mobile().catch(()=>{})
// Only the installed desktop owns the extension socket. Keep the two hosts
// independent so a pairing failure cannot prevent Chrome from reconnecting.
const browserHost = !fixture && stateFile && process.argv.includes('--browser-host')
  ? import('../../src/main/chrome-browser.ts').then(async ({ChromeBrowserService}) => {
      const service = new ChromeBrowserService(join(dirname(stateFile),'browser-use','sessions.json'))
      await service.start()
      return service
    }).catch(error => { console.error('[browser-host]', error) })
  : undefined
const desktop = fixture ? createHostClient(join(hostPaths().root,'desktop-capabilities')) : async (method,input)=>{
  if(method.startsWith('conversation.device.'))return (await mobile()).device(method.slice('conversation.device.'.length),input)
  return call(method.slice('conversation.'.length),input)
}
let view, config, tasks = [], includeArchived = false
let stopWatchingViews, viewRevision=0
async function syncModel(id) {
  const task = tasks.find(t => t.id === id)
  if (typeof task?.sequence !== 'number' || !config?.providerId || !config.model) return
  const {provider} = conversationModels(config,task)
  if (!provider || (task.model === config.model && task.providerId === provider.id)) return
  await call('model.select',{taskId:id,providerId:provider.id,model:config.model})
  task.model = config.model
  task.providerId = provider.id
}
function usage() {
  return meter(config, view.task, view.turns.findLast(t => t.contextUsage)?.contextUsage)
}
// Only resolve task-owned media, never arbitrary paths from transcript text.
function attachment(item) {
  const task = view.task.id
  const safe = /^[A-Za-z0-9_-]{1,100}$/
  if (item.kind === 'image' && item.taskId === task && safe.test(task) && safe.test(item.id)) {
    for (const root of [join(hostPaths().root,"native"),stateFile && dirname(stateFile),hostPaths().serviceRoot]) {
      if (!root) continue
      const path = join(root,'attachments',task,item.id,'content')
      if (existsSync(path)) return {path,width:item.width,height:item.height}
    }
  }
  return attachmentLabel(item)
}
function message(turn) {
  const updateTask=turn.backgroundUpdate?.taskId
  if (updateTask) turn={...turn,content:turn.backgroundUpdate.text,timeline:undefined}
  const blocks = activityBlocks(turn, view.task.workspace || '', view.activeRun === turn.id)
  for (const block of blocks ?? []) {
    if (block.attachments) block.attachments = block.attachments.map(attachment)
  }
  const active = view.activeRun === turn.id && turn.role === 'assistant'
  const waiting = active && !turnIsCompacting(turn) && !turnTools(turn).some(t=>t.state==='running')
  return {id:turn.id,updateTask, role:turn.role, content:turn.content, blocks, startedAt:turn.startedAt,
    waiting:waiting && (turn.phase || !turn.content) ? (turnAwaitsModelOutput(turn) ? 'now' : 'quiet') : undefined,
    attachments:turn.attachments?.map(attachment), phase:(active ? turn.phase : undefined) || (turn.error ? "Request failed" : "")}
}

// Return title hits immediately. Search older transcripts in sidebar order,
// holding only the current snapshot and the nine excerpts on screen.
let search
function stopSearch() {
  search?.controller.abort()
  search = undefined
  clearTaskSearchIndex()
}
function searchRow({task,snippet}) {
  return {id:task.id,title:task.title,workspace:task.workspace,updatedAt:task.updatedAt,excerpt:snippet && snippet.before+snippet.match+snippet.after}
}
async function scanBodies(state,candidates) {
  const {signal} = state.controller
  const read = fixture ? createHostClient(undefined,signal) : nativeClient(signal)
  await new Promise(resolve=>setTimeout(resolve,180))
  const matched = new Set(state.titles.map(t=>t.id))
  const bodies = []
  for (const task of candidates) {
    if (signal.aborted || state.titles.length + bodies.length >= 9) break
    if (task.archivedAt || matched.has(task.id)) continue
    try {
      const snapshot = task.id === view?.task.id ? view : await read('task.snapshot',{taskId:task.id})
      if (signal.aborted) return
      const hit = searchStartedTasks([{...task,turns:snapshot.turns}],state.text,{})[0]
      if (hit) bodies.push(searchRow(hit))
      state.rows = [...state.titles,...bodies,...state.initial.filter(t=>!bodies.some(b=>b.id===t.id))].slice(0,9)
    } catch {
      if (!signal.aborted) state.incomplete = true
    } finally { clearTaskSearchIndex() }
  }
  state.pending = false
}
function searchTasks(text) {
  if (search?.text !== text) {
    stopSearch()
    const ordered = sortTasksForSidebar(tasks,{})
    const candidates = ordered.map(t=> t.id === view?.task.id ? {...t,turns:view.turns} : t)
    const rows = searchStartedTasks(candidates,text,{}).map(searchRow)
    clearTaskSearchIndex()
    const titles = rows.filter(r=>!r.excerpt)
    const initial = rows.filter(r=>r.excerpt)
    const pending = Boolean(text.trim()) && titles.length < 9 && candidates.length > rows.length
    search = {text,rows,titles,initial,pending,controller:new AbortController()}
    if (pending) void scanBodies(search,ordered)
  }
  return { rows:search.rows, pending:search.pending, incomplete:search.incomplete }
}

async function execute({ op, mode, skill, confirmed, id, text, workspace = '', files = [], providerId, model, target, enabled, remove, runsOffset, memoriesOffset }) {
  if (['workspace','review','patch','browse'].includes(op)) {
    if (!id || view?.task.id!==id) return null
    if (!view.task.workspace) return {}
    stopWatchingViews ??= (await import('./packages.mjs')).watchPackages(()=>{viewRevision++})
    return (await import('./workspace.mjs')).workspaceInfo(view.task,stateFile,op,target)
  }
  if (op === 'list') {
    await verifyHost(call)
    if (typeof enabled === 'boolean') includeArchived = enabled
    // Older local services discard archived entries when combining both owners.
    // Read each owner directly for the archive, in parallel.
    let rows
    if (fixture && includeArchived) {
      const [local, shared] = await Promise.all([
        call('task.list',{includeSequence:true,includeArchived:true,localOnly:true}),
        desktop('conversation.task.list',{includeArchived:true}).catch(()=>[]),
      ])
      const ids = new Set(local.map(t => t.id))
      rows = local.concat(shared.filter(t => !ids.has(t.id)))
    } else rows = await call('task.list', {includeSequence:true,includeArchived})
    tasks = rows.map(t => ({...t, workspace:t.workspace || "", turns: t.turns ?? []}))
    const ordered = sortTasksForSidebar(tasks, {})
    const groups = [false,true].flatMap(archived => taskGroups(ordered.filter(t => !!t.archivedAt === archived), {}))
    return [...groups.flatMap(g => g.tasks), ...ordered.filter(t => t.purpose)]
      .map(({id,title,model,activeRun,sequence,updatedAt,workspace,purpose,archivedAt}) =>
        ({id,title,model,activeRun,sequence,updatedAt,workspace,purpose,archivedAt,viewRevision:workspace?viewRevision:undefined,pageSize:sidebarTaskPageSize(workspace)}))
  }
  if (op === 'end-search') { stopSearch(); return true }
  if (op === 'search') return searchTasks(text)
  if (op === 'plugins') return (await import('./hub.mjs')).readHub(target)
  if (op === 'hub-close') { (await import('./hub.mjs')).closeHub(); return true }
  if (op === 'install-skill') {
    await call('skill.install',{source:text})
    return call('skill.list')
  }
  if (op === 'preferences') {
    const values = await desktop('conversation.preferences.'+text,target || {})
    return {...values,accentPalette,systemChinese:Intl.DateTimeFormat().resolvedOptions().locale.startsWith('zh')}
  }
  if (op === 'publisher') return desktop('conversation.publisher.'+text,target || {})
  if (op === 'probe-model') {
    const {ok,latencyMs}=await call('provider.test',{id:providerId,model})
    return {ok,latencyMs}
  }
  if (op === 'discover') return call('provider.models',{id:providerId})
  if (op === 'catalog') {
    const {providers}=fixture ? await call('provider.catalog') : (await import('../../src/main/provider-catalog.ts')).normalizeModelsDevCatalog({})
    return providers.flatMap(p=>(p.variants?.length?p.variants:[p]).map(v=>({
      name:v.name||p.name,logo:p.id,endpoint:v.endpoint||p.endpoint,api:p.api,
      model:v.models?.[0]?.id||p.models?.[0]?.id||'',group:p.topLevel?'cloud':'more'
    })))
  }
  if (op === 'add-connection') {
    const {name,endpoint,apiKey}=target
    if (!model?.trim()) throw Error("Model required")
    const before=await call('configuration')
    const after=await call('provider.save',{name,endpoint,apiKey,api:target.api||undefined})
    const provider=after.providers.find(p=>!before.providers.some(old=>old.id===p.id))
    if (!provider) throw Error('Connection unavailable')
    return execute({op:'choose',model,providerId:provider.id})
  }
  if (op === 'remove-connection') {
    await call('provider.remove',{id:providerId})
    return execute({op:'model'})
  }
  if (op === 'model' || op === 'choose') {
    if (op === 'choose') await call('model.select',{providerId,model})
    config = await call('configuration')
    if (op === 'choose' && id) await syncModel(id)
    const {provider, composerModels:{primary,older}} = conversationModels(config,view?.task)
    const models = [...primary,...older].map(m => ({name:provider.name,label:m.name||m.id,older:older.includes(m),providerId:provider.id,model:m.id}))
    const connections=config.providers.map(p=>{
      const deployments=normalizeProviderModels(p,config.contextWindow||32768).filter(m=>m.enabled!==false)
      if (config.providerId===p.id && config.model && !deployments.some(m=>m.id===config.model)) {
        deployments.unshift({id:config.model,contextWindow:p.contextWindow||config.contextWindow||32768,maxOutputTokens:config.maxTokens||8192})
      }
      let address=''
      try { const u=new URL(p.endpoint); address=u.origin+u.pathname } catch {}
      return {id:p.id,logo:configuredProviderLogoId(p),name:p.name,address,subscription:p.authMode==="subscription",deployments:deployments.map(({id,name,contextWindow,maxOutputTokens})=>({id,name,contextWindow,maxOutputTokens}))}
    })
    return {model:config.model,providerId:provider?.id,models,connections,meter:meter(config)}
  }
  if (op === 'pair') {
    const {default:QRCode}=await import('qrcode')
    const {qr,expiresAt}=await desktop('conversation.device.pair')
    const svg=await QRCode.toString(qr,{...pairingImageOptions,type:'svg'})
    return {qr,expiresAt,svg}
  }
  if (op === 'connect') await desktop('conversation.device.connect',{code:text})
  if (op === 'disconnect' || op === 'forget') await desktop('conversation.device.'+op,{id:target})
  if (['devices','connect','disconnect','forget'].includes(op)) return desktop('conversation.device.list')
  if (op === 'schedule-create' || op === 'schedule-edit') {
    const trigger=scheduleTriggerFromDraft(target)
    const patch={name:target.name,prompt:target.prompt,trigger,missedPolicy:target.missedPolicy}
    if(op==='schedule-create') await desktop('conversation.schedule.create',{schedule:{...patch,taskId:id}})
    else await desktop('conversation.schedule.update',{id:target.id,patch})
  }
  if (op === 'schedule-state') await desktop('conversation.schedule.update',{id:target,patch:{status:enabled?'active':'paused'}})
  if (op === 'schedule-remove' || op === 'schedule-run') await desktop('conversation.schedule.'+op.slice(9),{id:target})
  if (op === 'schedules' || op.startsWith('schedule-')) {
    const schedules=await desktop('conversation.schedule.list')
    return {draft:scheduleDraft(undefined,id),schedules:sortSchedules(schedules).map(s=>({...s,draft:scheduleDraft(s,id),summary:scheduleSummary(s,'en'),next:s.nextRunAt?new Date(s.nextRunAt).toLocaleString():''}))}
  }
  if (['project-review','project-archive','project-restore','project-delete'].includes(op)) {
    if (!target) throw Error('Missing project')
    const [local,shared] = await Promise.all([
      call('task.list',{includeSequence:true,includeArchived:true,localOnly:true}),
      desktop('conversation.task.list',{includeArchived:true}),
    ])
    const members = [...new Map([...shared,...local].map(t=>[t.id,t])).values()].filter(t=>t.workspace===target && !t.purpose)
    if (!members.length || members.some(t=>t.activeRun)) throw Error('Project busy')
    const ids=members.map(t=>t.id).sort()
    if (op==='project-review') return ids
    if (op==='project-delete') {
      const processes = await call('background.list')
      if (JSON.stringify(confirmed)!==JSON.stringify(ids) || processes.some(p=>members.some(t=>t.id===p.taskId) && ['starting','running','stopping'].includes(p.state))) throw Error('Project changed or busy')
    }
    for (const t of members) {
      if (op!=='project-delete' && !!t.archivedAt===(op==='project-archive')) continue
      await call('task.'+op.slice(8), {taskId:t.id})
    }
    return members.map(t=>t.id)
  }
  if (op === 'archive' || op === 'restore') return call('task.'+op,{taskId:target})
  if (op === 'overview') {
    const data=await call('assistant.overview',{limit:25,runsOffset,memoriesOffset})
    const withTime=(item,stamp)=>{
      const date=new Date(stamp)
      if (!stamp || !Number.isFinite(date.getTime())) return item
      const format=locale=>date.toLocaleString(locale,{month:'short',day:'numeric',hour:'numeric',minute:'2-digit'})
      return {...item,timeEn:format('en-US'),timeZh:format('zh-CN')}
    }
    return {...data,runs:data.runs?.map(r=>withTime(r,r.updatedAt)),schedules:data.schedules?.map(r=>withTime(r,r.status==='paused'||r.lastStatus==='failed'?null:r.nextRunAt))}
  }
  if (op === 'edit-memory') {
    await call('assistant.memory.update',{id:target,text,remove})
    return call('assistant.overview',{limit:25})
  }
  if (op === 'rename') return call('task.rename',{taskId:target,title:text})
  if (op === 'delete') return call('task.delete',{taskId:target})
  if (op === 'toggle-skill') {
    await call('skill.toggle',{id:target,enabled})
    return call('skill.list')
  }
  if (op === 'tool') {
    if (view?.task.id !== id) throw Error('Task changed')
    const turn = view.turns.find(t=>t.id===text && t.role==='assistant')
    const tool = turn?.timeline?.find(e=>e.type==='tool' && e.tool.id===target)?.tool ?? (turn && turnTools(turn).find(item=>item.id===target))
    if (!tool) throw Error('Activity unavailable')
    return { label:hostToolLabel(tool), state:tool.state, input:tool.input, output:tool.output }
  }
  if (op === 'logs') return call('background.read',{taskId:id,id:target})
  if (op === 'stop-process') {
    await call('background.stop',{taskId:id,id:target})
    return call('background.list')
  }
  if (op === 'assistant') return (await call('assistant.open')).id
  if (op === 'background') return call('background.list')
  if (op === 'palette') return (await call('skill.list',{taskId:id || undefined})).filter(s=>s.enabled).map(({id,name,description,origin,enabled})=>({id,name,description,origin,enabled}))
  if (op === 'skills') return call('skill.list')
  if (op === 'stop') return call('task.stop', {taskId:id})
  if (op === 'create') return (await call('task.create', {workspace})).id
  if (op === 'send') {
    if (skill) {
      const match=(await call('skill.list',{taskId:id})).find(s=>s.enabled && s.id===skill.id)
      if (!match) throw Error('Skill unavailable')
      text=('/skill:'+(match.origin==='plugin'?match.id:match.name)+' '+text.trim()).trim()
    }
    config = await call('configuration')
    if (!mode) await syncModel(id)
    const attachments = []
    for (const path of files) {
      const info = await stat(path)
      if (!info.isFile() || info.size > 20000000) throw Error('Invalid attachment')
      const data = (await readFile(path)).toString('base64')
      attachments.push((await call('attachment.add',{taskId:id,name:basename(path),data})).id)
    }
    const send = content => call(mode ? 'task.input' : 'task.send', {taskId:id,text:content,attachments,mode})
    try { return await send(text) }
    catch (error) {
      // Older conversation owners reject empty text before creating a run.
      // Reuse the uploaded IDs only on that specific validation failure.
      if (text.trim() || !files.length || error.message !== 'Enter a message (maximum 200000 characters).') throw error
      return send(files.map(path => basename(path)).join(', '))
    }
  }
  if (op === 'open') {
    view = undefined
    const [snapshot, history] = await Promise.all([call('task.snapshot', {taskId:id}), timelines?.read(id)])
    for (const turn of snapshot.turns) {
      if (!turn.timeline?.length && history?.[turn.id]?.length) turn.timeline = history[turn.id]
    }
    config ??= await call('configuration')
    view = snapshot
    return {meter:usage(),from:0, turns:view.turns.map(message), sequence:view.sequence, activeRun:view.activeRun}
  }
  if (op === 'update') {
    if (view?.task.id !== id) return execute({op:'open',id})
    const {events,activeRun} = await call('task.events', {taskId:id,after:view.sequence})
    const changedRun = view.activeRun !== activeRun && (view.activeRun || activeRun)
    view.activeRun = activeRun
    let from = changedRun ? view.turns.findIndex(t=>t.id===changedRun) : -1
    if (from < 0) from = view.turns.length
    for (const event of events) {
      if (event.seq !== view.sequence + 1) return execute({op:'open',id})
      const index = view.turns.findIndex(t => t.id === event.payload.runId)
      if (index >= 0) from = Math.min(from,index)
      applyHostEvent(view.turns, event)
      view.sequence = event.seq
    }
    return {meter:usage(),from,turns:view.turns.slice(from).map(message), sequence:view.sequence,activeRun}
  }
  if (op === 'close') { view = undefined; return true }
  throw Error('Unsupported operation')
}

for await (const line of createInterface({input:process.stdin})) {
  try {
    const result = await execute(JSON.parse(line))
    process.stdout.write(JSON.stringify({result})+'\n')
  } catch {
    process.stdout.write('{"error":true}\n')
  }
}

if (search) stopSearch()
stopWatchingViews?.()

if(devices) (await devices.catch(()=>null))?.stop()
await (await browserHost)?.stop()
