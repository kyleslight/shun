// macOS: node --experimental-strip-types scripts/desktop-interactions.mjs
import { createServer } from 'node:net'
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { mkdtemp, rm, mkdir, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { HOST_PROTOCOL } from '../src/host/protocol.ts'
import { startHostServer } from '../src/host/transport.ts'

const release = process.env.SHUN_TEST_RELEASE==='1'
execFileSync('cargo',['build','--locked','--features','visual-check',...(release?['--release']:[])],{cwd:'packages/desktop',stdio:'inherit'})
const home = await mkdtemp(join(tmpdir(),'shun-interactions-'))
execFileSync('git',['init','-q','-b','main',home])
await writeFile(join(home,'example.txt'),'Fixture change\n')
const tasks = ['conversation','another','personal'].map((id,i)=>({
  id, title:id, workspace:i===0?home:'', createdAt:10-i, updatedAt:Date.now()-i*60000, sequence:1,
  model:'previous', purpose:i===2?'assistant':undefined,
}))
const motion = process.env.SHUN_TEST_MOTION === '1'
if(motion) tasks[0].activeRun='b'
const turns = motion ? [
  {id:'a',role:'user',content:'你好'},
  {id:'b',role:'assistant',content:'',phase:'Thinking',startedAt:Date.now()-2000},
] : [
  ...Array.from({length:48},(_,i)=>({id:'scroll-'+i,role:'assistant',content:'Scroll row '+i})),
  {id:'a',role:'user',content:'请比较两列数据'},
  {id:'b',role:'assistant',content:'- **指标**\n\n| | A | B |\n|---|---|---|\n|吞吐|1|2|\n\n列表对齐检查\n\n1. **第一项** 正文\n2. **第二项** 正文\n3. **第三项** 正文\n\n跨位数检查\n\n9. **换行** 长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例长文本示例\n10. **下一项** 正文\n    1. 嵌套项目\n    2. 嵌套项目',
    contextUsage:{usedTokens:166251,budgetTokens:1048576,exactTokens:true}},
]
if(!motion){
  const directory=join(home,'attachments','conversation','image')
  await mkdir(directory,{recursive:true})
  await writeFile(join(directory,'content'),Buffer.from('iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAK0lEQVR4AaXBAQEAAAiAIPP/5+qDMPsIJJJIIokkkkgiiSSSSCKJJJJIogNrygQckHhFtQAAAABJRU5ErkJggg==','base64'))
  const photo={id:'image',taskId:'conversation',kind:'image',width:16,height:16,name:'image.png'}
  turns.at(-2).attachments=[photo]
  turns.splice(-2,0,{id:'photo-only',role:'user',content:'',attachments:[photo,photo]})
  turns.at(-1).tools=[{id:'read-image',name:'read',input:JSON.stringify({path:'image.png'}),state:'done',
    attachments:[photo]}]
}
const retry = process.env.SHUN_TEST_RETRY === '1'
const sent = []
const idle = process.env.SHUN_TEST_IDLE==='1'
let ended = false
const chat = idle || process.env.SHUN_TEST_CHAT==='1'
if(chat){
  tasks[0].workspace=''
  tasks[0].purpose='assistant'
  tasks.pop()
  turns.splice(0, turns.length,
    {id:'q',role:'user',content:'周六想去海边走走，天气怎么样？'},
    {id:'a',role:'assistant',content:'我查一下周六的天气。上午晴，下午可能有阵雨。要不要早点出门？',timeline:[
      {type:'text',text:'我查一下周六的天气。'},
      {type:'tool',tool:{id:'search',name:'web_search',state:'done'}},
      {type:'text',text:'上午晴，下午可能有阵雨。要不要早点出门？'}]},
    {id:'u',role:'user',content:'好呀，帮我看看怎么过去。'},
    {id:'b',role:'assistant',content:'我看看周六有哪些车。还在生成',timeline:[
      {type:'text',text:'我看看周六有哪些车。'},
      {type:'tool',tool:{id:'now',name:'web_search',state:'running',input:{task_depth_reason:'周六去海边的公交路线'},fanout:{lines:[{state:'done'},{state:'running'}]}}},
      {type:'text',text:'还在生成'}]})
}
if(retry){
  const attachments = turns.at(-2).attachments
  turns.splice(0,turns.length,
    {id:'a',role:'assistant',content:'已交给任务（shun://task/another）。检查 `.navigationDestination(item: $feedPage)` 的位置。'},
    {id:'photo',role:'user',content:'这是什么？',attachments},
    {id:'failure',role:'assistant',error:true,content:'Please try again.'})
}
const fixture = {
  async initialize(){},async close(){},
  async call(method,input){
    if(retry && method==='model.select')return {}
    if(retry && method==='task.send'){sent.push(input);return {runId:'new'}}
    if(motion && chat && method==='preferences.read')return {theme:'light', language:'zh-CN'}
    if(method==='hello') return {protocol:HOST_PROTOCOL}
    if(method==='provider.catalog')return {providers:[{id:'deepseek',topLevel:true,name:'DeepSeek',endpoint:'https://example.com',models:[{id:'current'}]}]}
    if(method==='configuration') return {providerId:'a',model:'current',providers:[{id:'a',name:'DeepSeek',endpoint:'http://localhost:8080',models:[{id:'current',contextWindow:1048576}]}]}
    if(method==='task.list') return tasks
    if(idle && method==='task.events')return {events:[],sequence:ended?2:1,activeRun:ended?null:'b'}
    if(idle && method==='task.snapshot'){
      if(!ended) setTimeout(()=>{
        ended=true
        tasks[0].sequence=2
        turns[3]={id:'b',role:'assistant',content:'公交车直达海边。',completedAt:Date.now()}
      },5200)
      return {task:tasks[0],turns,sequence:ended?2:1,activeRun:ended?null:'b'}
    }
    if(method==='task.events')return {events:[],activeRun:motion||chat?'b':undefined}
    if(method==='task.snapshot') return {activeRun:motion||chat?'b':undefined,task:tasks.find(t=>t.id===input.taskId),turns:input.taskId==='personal'?turns.map(t=>({...t,content:'Fade test  '.repeat(260)})):turns,sequence:1}
    if(method==='assistant.overview') return {runs:[],schedules:[],memories:[{id:'m',text:'Example'}]}
    if(method==='skill.list')return [{id:'skill:sample',name:'Sample',enabled:true}]
    if(method==='background.list') return []
    throw Error('Unexpected method '+method)
  },
}
const server = await startHostServer(home,fixture)
await mkdir(join(home,'native'),{recursive:true})
const rpc = createServer(async socket=>{
  socket.on('error',()=>{})
  const lines = createInterface({input:socket})
  for await(const line of lines){
    try {
      const {method,input}=JSON.parse(line)
      socket.end(JSON.stringify({result:await fixture.call(method,input)}))
    } catch {socket.end(JSON.stringify({error:'Unsupported fixture method'}))}
    break
  }
})
await new Promise((resolve,reject)=>rpc.once('error',reject).listen(join(home,'native','rpc'),resolve))
let preferenceReads = 0
const desktop = await startHostServer(join(home,'desktop-capabilities'),{
  async initialize(){}, async close(){},
  async call(method){
    if(method==='conversation.preferences.read' && ++preferenceReads===1) throw Error('Starting up')
    if(method==='conversation.preferences.read')return {theme:'dark',language:process.env.SHUN_TEST_LANG||'en',temperature:0.5,accent:'magenta'}
    if(method==='conversation.publisher.status')return {}
    if(method==='conversation.device.pair')return {qr:'example',expiresAt:Date.now()+120000}
    if(method==='conversation.device.list')return {phones:[{id:'phone',name:'Fixture',connected:true}],computers:[]}
    if(method==='conversation.schedule.list')return [{id:'sample',name:'Review',taskId:'conversation',status:'active',trigger:{kind:'cron',expression:'0 9 * * 1-5',timezone:'Asia/Shanghai'}}]
    throw Error('Unexpected action')
  }
})
const child = spawn(`packages/desktop/target/${release?'release':'debug'}/shun-desktop`,['--probe','--exercise','--fixture','--open=conversation',...(motion?['--motion']:[]),...(retry?['--retry-check']:[]),...(idle?['--idle-check']:chat&&!motion?['--chat-check']:[])],{
  env:{...process.env,SHUN_TEST_TRANSPORT:'1',SHUN_HOME:home,HOME:home,SHELL:"/bin/sh",SHUN_USER_DATA:home,SHUN_FRAME:join(home,'probe.png')},stdio:['ignore','pipe','inherit'],
})
const timeout=setTimeout(()=>child.kill(),80000)
try {
  const events=new Set()
  for await(const line of createInterface({input:child.stdout})){
    events.add(line)
    if(line.startsWith('paste-')||line.startsWith('focus-return')||line.startsWith('input-return')||line.startsWith('menu-bounds')||line.startsWith("transition")) console.log(line)
    if(line==='transition skills true') assert.ok(preferenceReads>=2,'Retry settings before opening the editor')
    if(line.startsWith('check memory '))break
  }
  if(idle){
    assert.ok(events.has('check memory idle true'),[...events].join('\n'))
    console.log('Idle reply painted without pointer input')
  }else if(chat&&!motion){
    assert.ok(events.has('check memory chat true'),[...events].join('\n'))
    console.log('Personal chat and context menu passed')
  }else if(retry){
    assert.ok(events.has('check memory retry true'),[...events].join('\n'))
    assert.deepEqual(sent,[{taskId:'conversation',messageId:'retry-failure',text:'这是什么？',attachments:['image']}])
    console.log('Retry and task navigation passed')
  }else if(motion){
    assert.ok(events.has('check memory motion true'),'Expected changing shimmer and blinking caret')
    console.log('Animation cadence and blinking caret passed')
  } else {
  for(const name of ['session','context','closed','task-menu','menu-closed','collapsed','expanded','environment','review','patch','dismissed','browse','files-closed','search','searched','terminal','maximized','terminal-closed','plugins','skills','hub-closed','settings','catalog','add','defaults','appearance','agent',...(process.platform==='darwin'?['shortcuts']:[]),'publisher','settings-closed','device-menu','pair','pair-closed','device-menu-again','devices','devices-closed','more','schedules','new-schedule','editor-closed','schedules-closed','personal','activity','memory']){
    assert.ok(events.has('transition '+name+' true'),'Failed transition '+name)
  }
  for(const event of ['paste-layout true','paste-isolation true','paste-attachments true','divider-hover true','accent-updated true','slash-move true dismissed true','slash-model true','scroll-gutters true','terminal-output true','multiline-undo-redo ok','search-down 1','search-up 0','focus-return dismissed true','input-return dismissed true',
    'focus-return searched true','input-return searched true','personal-data activity true','personal-data memory true']){
    assert.ok(events.has(event),'Missing '+event)
  }
  console.log('Settings transitions and interaction checks passed')
  }
} finally {
  clearTimeout(timeout)
  child.kill()
  await desktop.close()
  rpc.close()
  await server.close()
  if(process.env.SHUN_KEEP_FIXTURE)console.log(home)
  else await rm(home,{force:true,recursive:true})
}
