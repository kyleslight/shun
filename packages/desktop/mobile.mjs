import {existsSync} from 'node:fs'
import {hostname} from 'node:os'
import {randomUUID} from 'node:crypto'
import {execFileSync, execFile} from 'node:child_process'
import {promisify} from 'node:util'
import {join} from 'node:path'
import {TaskEventStore} from '../../src/main/task-events.ts'
import {hostPaths} from '../../src/host/paths.ts'
import {RemoteRelayService} from '../../src/main/remote-service.ts'
import {RemoteClientService} from '../../src/main/remote-client.ts'
import {remoteTaskList,remoteTaskHistory,remoteTaskSnapshot,remoteTaskImages,remoteToolRecord,remoteTaskEvent} from '../../src/remote-projection.ts'
import {remoteProviders,selectRemoteProvider} from '../../src/remote-provider.ts'
import {browseRemoteWorkspaces,createRemoteWorkspaceFolder} from '../../src/main/remote-workspaces.ts'

const supported = new Set(['agent','request','remote','checkpoint'])
function projected(row){
  if(supported.has(row.payload.type))return row
  return {...row,payload:{type:'agent',runId:'',event:{type:'refresh'}}}
}

// Phones retain the last applied sequence across desktop upgrades. The native
// log starts at one, after the history imported from the previous stores.
export function mobileTimeline(call,profile){
  const sources=[new TaskEventStore(join(profile,'task-events')),new TaskEventStore(join(hostPaths().serviceRoot,'events'))]
  const offsets=new Map()
  async function offset(id){
    if(!offsets.has(id)){
      const tails=await Promise.all(sources.map(store=>store.lastSequence(id)))
      offsets.set(id,Math.max(...tails))
    }
    return offsets.get(id)
  }
  async function read(method,input){
    if(method!=='task.snapshot'&&method!=='task.events')return call(method,input)
    const base=await offset(input.taskId)
    if(method==='task.snapshot'){
      const v=await call(method,input)
      return {...v,sequence:base+v.sequence}
    }
    const v=await call(method,{...input,after:Math.max(0,input.after-base)})
    return {...v,sequence:base+v.sequence,events:v.events.map(row=>({...row,seq:base+row.seq}))}
  }
  return {request:mobileRequests(read),sync:host=>mobileSync(call,host,offset)}
}

export function mobileRequests(call){
  const uploads=new Map()
  async function send(kind,p){
    const mode=kind==='task.message.enqueue'?'followUp':kind==='task.message.interrupt'?'interrupt':undefined
    const result=await call(mode?'task.input':'task.send',{
      taskId:p.taskId,text:p.text,mode,runId:p.runId,messageId:p.messageId,
      attachments:(p.attachments||[]).map(a=>a.id)
    })
    return {accepted:true,runId:result.runId,duplicate:result.duplicate,queueItemId:result.messageId}
  }
  return async function request({kind,payload:p},linkId){
    const {taskId}=p
    const target={taskId}
    switch(kind){
      case 'tasks.list':{
        const tasks=await call('task.list')
        const running=Object.fromEntries(tasks.map(t=>[t.id,t.activeRun]))
        return remoteTaskList(tasks.map(t=>({...t,workspace:t.workspace||'',turns:t.hasMessages?[{id:t.activeRun||'',role:'assistant',content:''}]:[]})),running)
      }
      case 'assistant.open':return {id:(await call(kind)).id}
      case "vault.resolve":return call(kind,{id:p.id,account:p.account,sealed:p.sealed})
      case 'assistant.overview':{
        const v=await call(kind,p)
        return {...v,schedules:v.schedules.map(({id,name,status,nextRunAt,lastRunAt,lastStatus})=>({id,name,status,nextRunAt,lastRunAt,lastStatus}))}
      }
      case 'assistant.memory.update':await call(kind,p);return {accepted:true}
      case 'workspaces.browse':return browseRemoteWorkspaces(p.path)
      case 'workspace.mkdir':return createRemoteWorkspaceFolder(p.path,p.name)
      case 'skills.list':return (await call('skill.list',target)).filter(s=>s.enabled).map(({id,name,description,origin})=>({id,name,description,origin}))
      case 'models.list':{
        const c=await call('configuration'),providers=remoteProviders(c)
        return {selected:c.model,selectedProvider:c.providerId,models:providers.find(x=>x.id===c.providerId)?.models||[],providers}
      }
      case 'providers.select':{
        const next=selectRemoteProvider(await call('configuration'),p.providerId)
        if(!next)throw Error('Choose a model.')
        await call('model.select',{providerId:next.providerId,model:next.model})
        return {accepted:true}
      }
      case 'task.model':{
        const config=await call('configuration')
        const provider=remoteProviders(config).find(x=>x.id===config.providerId)
        if(!provider?.models.some(m=>m.id===p.model))throw Error('Model unavailable.')
        await call('model.select',{taskId,providerId:provider.id,model:p.model})
        return {accepted:true}
      }
      case 'task.create':{
        const task=await call(kind,{workspace:p.workspace||''})
        let runId
        if(p.initialMessage?.text)runId=(await send('task.message.send',{...p.initialMessage,taskId:task.id})).runId
        return remoteTaskList([{...task,turns:[]}],{[task.id]:runId})[0]
      }
      case 'task.snapshot':case 'task.history':case 'task.images':case 'task.tool':{
        const v=await call('task.snapshot',target)
        const task={...v.task,workspace:v.task.workspace||'',turns:v.turns}
        if(kind==='task.history')return remoteTaskHistory(task,String(p.beforeTurnId||''),Number(p.turnLimit)||undefined)
        if(kind==='task.images')return remoteTaskImages(task)
        if(kind==='task.tool'){
          const tool=v.turns.flatMap(t=>t.tools||[]).find(x=>x.id===p.toolId)
          if(!tool)throw Error('Tool unavailable.')
          return remoteToolRecord(tool)
        }
        return remoteTaskSnapshot(task,v.activeRun,v.sequence,[],[],{turnLimit:Number(p.turnLimit)||undefined})
      }
      case 'task.events':{
        const afterSeq=Math.max(0,Number(p.afterSeq)||0)
        const v=await call(kind,{taskId,after:afterSeq})
        const events=[]
        let bytes=0
        for(const row of v.events){
          const e=remoteTaskEvent(projected(row))
          bytes+=Buffer.byteLength(JSON.stringify(e))
          if(events.length&&bytes>512*1024)break
          events.push(e)
        }
        return {taskId,afterSeq,events,hasMore:events.length<v.events.length}
      }
      case 'task.rename':case 'task.archive':case 'task.restore':case 'task.delete':
        await call(kind,{taskId,title:String(p.title||'').trim().slice(0,120)});return {accepted:true}
      case 'task.run.cancel':await call('task.stop',target);return {accepted:true}
      case 'task.message.send':case 'task.message.enqueue':case 'task.message.interrupt':return send(kind,p)
      case 'attachment.upload.begin':{
        for(const [id,f] of uploads)if(Date.now()-f.at>600000)uploads.delete(id)
        if(uploads.size>=8||!Number.isSafeInteger(p.size)||p.size<1||p.size>20000000)throw Error('Invalid file size.')
        const uploadId=randomUUID()
        uploads.set(uploadId,{linkId,taskId,name:String(p.name||'file'),size:p.size,at:Date.now(),chunks:[],received:0})
        return {uploadId,chunkSize:192*1024}
      }
      case 'attachment.upload.abort':case 'attachment.upload.chunk':case 'attachment.upload.complete':{
        const f=uploads.get(p.uploadId)
        if(!f||f.linkId!==linkId)throw Error('Unknown upload.')
        if(kind==='attachment.upload.abort'){uploads.delete(p.uploadId);return {aborted:true}}
        if(kind==='attachment.upload.chunk'){
          const b=Buffer.from(p.data,'base64url')
          if(!Number.isSafeInteger(p.index)||p.index<0||p.index>f.chunks.length||!b.length||b.length>192*1024)throw Error('Invalid chunk.')
          if(p.index===f.chunks.length){
            if(f.received+b.length>f.size)throw Error('File too large.')
            f.chunks.push(b);f.received+=b.length
          }else if(!f.chunks[p.index].equals(b))throw Error('Mismatched chunk.')
          return {received:f.received}
        }
        if(f.received!==f.size)throw Error('Incomplete upload.')
        const item=await call('attachment.add',{taskId:f.taskId,name:f.name,data:Buffer.concat(f.chunks).toString('base64')})
        uploads.delete(p.uploadId)
        return item
      }
      default:throw Error('This action is unavailable on this desktop.')
    }
  }
}

async function mobileSync(call,host,offset){
  // Poll with native cursors. Only the outbound rows use phone sequences.
  const seq=new Map((await call('task.list')).map(t=>[t.id,t.sequence]))
  return async function sync(){
    const tasks=await call('task.list')
    const connected=host.pairedDevices().some(x=>x.connected)
    for(const task of tasks){
      const last=seq.get(task.id)||0
      if(last!==task.sequence&&connected){
        const base=await offset(task.id)
        const v=await call('task.events',{taskId:task.id,after:last})
        for(const row of v.events){
          await host.pushTaskEvent(projected({...row,seq:base+row.seq}))
          seq.set(task.id,row.seq)
        }
      }else seq.set(task.id,task.sequence)
    }
  }
}

export async function startMobile(call,profile,helper){
  const crypt=(op,input)=>execFileSync(helper,[op],{input,encoding:'utf8',maxBuffer:4000000,timeout:30000})
  const storage={protect:value=>crypt('--seal',value),unprotect:value=>crypt('--open',value)}
  if(!process.env.SHUN_HOME && !process.env.SHUN_USER_DATA && !existsSync(join(profile,'native-links.bin')) && existsSync(join(profile,'remote-links.json'))){
    await promisify(execFile)(helper,['--migrate'],{timeout:60000}).catch(()=>{})
  }
  const timeline=mobileTimeline(call,profile)
  const host=new RemoteRelayService({...storage,stateFile:join(profile,'native-links.bin'),
    request:(frame,id)=>frame.kind==='task.watch'?host.setWatchedTasks(id,frame.payload.taskIds):timeline.request(frame,id)})
  const client=new RemoteClientService({...storage,stateFile:join(profile,'native-client.bin')})
  const sync=await timeline.sync(host)
  await Promise.all([host.start(),client.start()])
  let timer,stopped=false
  async function tick(){
    try{if(host.pairedDevices().length)await sync()}catch{}
    if(!stopped)timer=setTimeout(tick,500)
  }
  void tick()
  return {
    stop(){stopped=true;clearTimeout(timer);host.stop();client.stop()},
    async device(method,i={}){
      switch(method){
        case 'pair':return host.beginPairing(hostname().replace(/\.local$/i,''))
        case 'list':return {computers:client.desktops(),phones:host.pairedDevices()}
        case 'forget':return host.forgetDevice(i.id)
        case 'connect':return client.pair(i.code)
        case 'disconnect':return client.unpair(i.id)
        default:throw Error('Unknown device action.')
      }
    }
  }
}
