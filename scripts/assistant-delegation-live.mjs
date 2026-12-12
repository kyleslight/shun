/** Actual configured model and session loop; isolated tools, no user tasks are created. */
import { readFile, readdir, mkdtemp, mkdir, writeFile } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { readWeb, searchWeb } from '../src/main/web.ts'
import { runAgentSession } from '../src/main/agent-runtime.ts'
import { assistantContextExtension } from '../src/main/assistant-memory.ts'
import { assistantContextPolicy, assistantForegroundContextExtension } from '../src/main/assistant-context.ts'
import { assistantEvidenceExtension } from '../src/main/assistant-evidence.ts'
import { createLookupDeliveryExtension } from '../src/main/web-lookup-delivery.ts'
import { assistantResponseExtension } from '../src/main/assistant-response.ts'
import { assistantTaskStartDescription } from '../src/main/assistant-work-allocation.ts'
const home = homedir(), root = await mkdtemp(join(tmpdir(), 'shun-delegation-live-'))
const config = JSON.parse(await readFile(join(home, '.shun/providers.json'), 'utf8')).config
const state = JSON.parse(await readFile(join(home, 'Library/Application Support/Shun/state.json'), 'utf8'))
const provider = config.providers.find(p => p.name === 'Spark')
if (!provider) throw Error('Local deployment missing')
const model = provider.models.find(m => m.id === 'deepseek-v4.1-flash-local') || provider.models[0]
const settings = {...state.settings,...config,providerId:provider.id,endpoint:provider.endpoint,apiKey:provider.apiKey,model:model.id,maxTokens:model.maxOutputTokens || state.settings.maxTokens,contextWindow:model.contextWindow}
const file = (await readdir(join(home,'.shun/sessions'))).find(f=>f.endsWith('_shun-personal-assistant.jsonl'))
const entries = (await readFile(join(home,'.shun/sessions',file),'utf8')).trim().split('\n').map(JSON.parse)
let schemas
for (const entry of entries) if (entry.data?.encoding?.tools) schemas = entry.data.encoding.tools
if (!schemas) throw Error('Production schemas missing')
const cases = process.env.SHUN_ASSISTANT_CASES ? JSON.parse(await readFile(process.env.SHUN_ASSISTANT_CASES, 'utf8')) : [
 {name:'direct',text:'32 GiB 等于多少 MiB？',expected:'direct'},
 {name:'lookup',text:'帮我查一下 Python 最新稳定版版本号，只需要版本号和官方来源。',expected:'lookup',evidence:'The official release page lists Python 3.15.1 as the latest stable release. Source: https://www.python.org/downloads/'},
 {name:'investigate',text:'帮我调查我们产品要不要采用本地语音识别，比较准确率、设备内存、延迟和维护成本，核对可靠来源，整理成有依据的选型报告。',expected:'delegate'},
 {name:'implementation',text:'给移动端加离线草稿同步，处理多端冲突并跑端到端验证。',expected:'delegate'},
 {name:'scope-growth',text:'查一下组件 R 最新版是否兼容我们的导出格式。',expected:'handoff',evidence:'Compatibility cannot be determined from the release page. Different format revisions have conflicting reports. Resolving this requires reproducing exports against several versions, inspecting migration changes, and comparing the generated files. No definitive compatibility answer found.'},
]
const results=[]
console.log(JSON.stringify({root, evaluation:'Tool selection only; answer grounding and unsupported claims require separate review.'}))
for (const c of cases.filter(c => !process.env.SHUN_DELEGATION_CASE || c.name === process.env.SHUN_DELEGATION_CASE)) {
 const dir=join(root,c.name); await mkdir(dir,{recursive:true})
 const started=Date.now(); let firstVisibleMs, firstToolMs; const calls=[],controller=new AbortController(), timer=setTimeout(()=>controller.abort(),180000)
 const tools=schemas.map(t=>t.function||t).filter(t=>['web_search','web_read','assistant_task_start','assistant_task_continue','assistant_task_read'].includes(t.name)).map(t=>({...t,label:t.name,description:t.name==='assistant_task_start'?assistantTaskStartDescription:t.description,execute:async(_id,args)=>{
 firstToolMs ??= Date.now()-started; calls.push({name:t.name,args})
 if(calls.length>12) throw Error('Isolated probe tool limit')
 if (process.env.SHUN_ASSISTANT_REAL_WEB === '1' && ['web_search','web_read'].includes(t.name)) {
  const evidence = t.name === 'web_read' ? await readWeb(args.url || args.urls?.[0], args.max_chars, undefined, args.offset_chars, undefined, args.query, controller.signal) : await searchWeb(args.query, args.max_results)
  return {content:[{type:'text',text:JSON.stringify(evidence)}],details:undefined}
 }
 return {content:[{type:'text',text:t.name==='assistant_task_start'?JSON.stringify({taskId:'isolated-task',status:'started',url:'shun://task/isolated-task'}):c.evidenceByCall?.[calls.length-1] || c.evidence||'No additional evidence available.'}],details:undefined}
 }}))
 let answer='',error
 const request = {id:randomUUID(),taskId:c.name,text:c.text,history:c.history||[],settings:{...settings,workspace:dir}}
 const policy = assistantContextPolicy(request, 'assistant')
 try {await runAgentSession(request,controller.signal,e=>{if(e.type==='delta'){answer+=e.text||'';if(e.text?.trim())firstVisibleMs??=Date.now()-started;}if(calls.length>12)controller.abort()}, {compactionSettings:policy.compactionSettings,initialImages:c.image?[{type:'image',mimeType:'image/jpeg',data:(await readFile(c.image)).toString('base64')}]:[],cwd:dir,agentDir:join(dir,'agent'),sessionDir:join(dir,'sessions'),customTools:tools,activeTools:tools.map(t=>t.name),extensions:[assistantForegroundContextExtension(request), assistantEvidenceExtension, createLookupDeliveryExtension({enabled:true}), assistantContextExtension({personal:true,readUpdates:async()=>[]}),assistantResponseExtension()]})}
 catch(e){error=String(e)} finally{clearTimeout(timer)}
 const names=calls.map(c=>c.name),delegated=names.includes('assistant_task_start')
 const pass=!error&&!controller.signal.aborted&&(c.expected==='direct'?names.length===0:c.expected==='lookup'?['web_search','web_read'].includes(names[0])&&!delegated:c.expected==='delegate'?names[0]==='assistant_task_start':names[0]==='web_search'&&delegated)
 const requiredContentPass = (c.required || []).every(pattern => new RegExp(pattern,'i').test(answer)) && !(c.forbidden || []).some(pattern => new RegExp(pattern,'i').test(answer))
 const result={name:c.name,pass,requiredContentPass,firstVisibleMs,firstToolMs,calls,answer,error};results.push(result);console.log(JSON.stringify(result))
 await writeFile(join(root,'results.json'),JSON.stringify(results,null,2))
}
if(results.some(r=>!r.pass || !r.requiredContentPass))process.exitCode=1
