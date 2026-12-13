import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { ShunHostService } from '../src/host/service.ts'
import { startHostServer } from '../src/host/transport.ts'

test('compatibility bridge opens, streams, switches and stops an isolated task', { timeout: 20000 }, async t => {
  const home = await mkdtemp(join(tmpdir(), 'shun-native-test-'))
  let append
  const service = new ShunHostService(home, async (req, signal, emit) => {
    append = text => emit({ id: req.id, type: 'delta', text })
    append('first')
    await new Promise(resolve => signal.addEventListener('abort', resolve, { once: true }))
    emit({ id: req.id, type: 'cancelled' })
  }, undefined, async () => '')
  const server = await startHostServer(home, service)
  const child = bridge(home)
  t.after(async () => {
    child.kill()
    await server.close()
    await rm(home, { recursive: true, force: true })
  })
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  async function request(op, id, payload = {}) {
    child.stdin.write(JSON.stringify({ op, id, ...payload }) + '\n')
    const reply = JSON.parse((await lines.next()).value)
    assert.ok(!reply.error, op)
    return reply.result
  }
  const config = await service.call('provider.save', { name: 'Fixture', endpoint: 'http://127.0.0.1:1/v1', apiKey: 'fixture' })
  await service.call('model.select', { providerId: config.providers[0].id, model: 'fixture' })
  assert.deepEqual(await request('list'), [])
  const id = await request('create', '', { workspace: home })
  assert.equal((await service.snapshot(id)).task.workspace, home)
  await request('open', id)
  await request('send', id, { text: 'test' })
  // The request can commit before the first buffered delta.
  const initial = []
  for (let i = 0; i < 100 && !initial[1]?.content; i++) {
    const page = await request('update', id)
    initial.splice(page.from, page.turns.length, ...page.turns)
    if (!initial[1]?.content) await new Promise(resolve => setTimeout(resolve, 20))
  }
  assert.deepEqual(initial.map(t => t.content), ['test', 'first'])
  append(' second')
  // Deltas are coalesced before the service commits their sequence.
  let second
  for (let i = 0; i < 100; i++) {
    second = await request('update', id)
    if (second.turns.length) break
    await new Promise(resolve => setTimeout(resolve, 20))
  }
  assert.equal(second.from, 1)
  assert.equal(second.turns[0].content, 'first second')
  assert.deepEqual((await request('update', id)).turns, [])
  await request('list')
  const {rows:results} = await request('search','',{text:'second'})
  assert.equal(results[0].id,id)
  assert.equal(results[0].excerpt,'first second')
  await request('end-search')
  await request('close')
  let page = await request('search','',{text:'second'})
  for (let i=0;page.pending && i<100;i++) {
    await new Promise(resolve=>setTimeout(resolve,20))
    page = await request('search','',{text:'second'})
  }
  assert.deepEqual(page.rows,results)
  assert.equal(page.pending,false)
  await request('end-search')
  await request('stop', id)
  const restored = await request('open', id)
  assert.equal(restored.activeRun, undefined)
  assert.equal(restored.turns.length, 2)
  const note = join(home,'example.txt'), image = join(home,'screenshot.png')
  await writeFile(note,'Document for the attachment test')
  await writeFile(image, Buffer.from('iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAK0lEQVR4AaXBAQEAAAiAIPP/5+qDMPsIJJJIIokkkkgiiSSSSCKJJJJIogNrygQckHhFtQAAAABJRU5ErkJggg==','base64'))
  await request('send', id, { text: '', files:[image,note] })
  const uploaded = (await request('open', id)).turns.findLast(turn=>turn.role==='user')
  assert.equal(uploaded.content,'')
  assert.equal(uploaded.attachments[0].width,16)
  assert.equal(uploaded.attachments[1],'example.txt')
  await request('stop',id)
  await request('archive',id,{target:id})
  assert.ok(!(await request('list')).some(task=>task.id===id))
  assert.ok((await request('list','',{enabled:true})).find(task=>task.id===id).archivedAt)
  await request('restore',id,{target:id})
  assert.ok(!(await request('list')).find(task=>task.id===id).archivedAt)
})

import { markdown, meter } from '../packages/desktop/display.mjs'
import { conversationModels, contextMeterValues } from '../src/conversation-display.ts'
import { taskGroups, sortTasksForSidebar } from '../src/renderer/src/sidebar-task-order.ts'

test('a historical task uses the shared model and its current limits', () => {
  const config = {providerId:'a', model:'current', providers:[
    {id:'a',models:[{id:'current',contextWindow:1048576,maxOutputTokens:16384},{id:'hidden',enabled:false}]},
    {id:'b',models:[{id:'previous',contextWindow:4096}]},
  ]}
  const task = {workspace:'',model:'previous',providerId:'b',contextWindow:4096,maxTokens:1024}
  const choice = conversationModels(config,task)
  assert.equal(choice.selectedModelId, 'current')
  assert.deepEqual(choice.composerModels.primary.map(m=>m.id),['current'])
  const usage = {usedTokens:166251, budgetTokens:1048576, exactTokens:true, breakdown:{systemTokens:5980,mcpTokens:80}}
  const result = meter(config,task,usage)
  assert.equal(result.window,'1M')
  assert.equal(result.output,'16.4K')
  assert.equal(result.percent,contextMeterValues(usage,1048576,16384).percent)
  assert.equal(result.percent,16)
  assert.equal(result.remaining,'882.3K')
  assert.deepEqual(result.rows[2],['MCP bridge','80'])
  assert.equal(meter(config,task,{usedCharacters:250,budgetCharacters:200}).percent,100)
  assert.equal(meter(config,task,{usedCharacters:250,budgetCharacters:200}).remaining,'0')
})

test('rich conversation preserves blank table corners, lists, CJK punctuation and incomplete streaming fences', () => {
  const [list,table,link,code] = markdown('- **吞吐**：10\n\n| | A | B |\n|---|---|---|\n|价格|1|2|\n\nhttps://example.com，示例\n\n```js\nconst x = 1')
  assert.equal(list.items[0].children[0].spans[0].strong,true)
  assert.equal(table.rows[0].length,3)
  assert.equal(table.rows[1][2][0].text,'2')
  assert.equal(link.spans[0].href,'https://example.com')
  assert.equal(code.text,'const x = 1')
  assert.equal(markdown('[task](shun://task/abc)')[0].spans[0].href,'shun://task/abc')
  assert.equal(markdown('[task](shun://task/a/b)')[0].spans[0].href,undefined)
  assert.equal(markdown('[link](javascript:alert)')[0].spans[0].href,undefined)
})

test('sidebar orders workspace groups by activity, with standalone tasks last and personal mode separate', () => {
  const rows = ['','A','B','A','C'].map((workspace,i)=>({workspace,id:String(i),updatedAt:i,turns:[],purpose:i===4?'assistant':undefined}))
  assert.deepEqual(taskGroups(sortTasksForSidebar(rows,{}),{}).map(g=>g.tasks.map(t=>t.id)),[['3','1'],['2'],['0']])
})

function bridge(home) {
  return spawn(process.execPath, ['--experimental-strip-types', fileURLToPath(new URL('../packages/desktop/bridge.mjs', import.meta.url))],
    { env: { ...process.env, SHUN_TEST_TRANSPORT:'1',SHUN_HOME: home }, stdio: ['pipe', 'pipe', 'inherit'] })
}

test('desktop pairing and schedule mutations use the desktop owner and preserve the editor trigger', {timeout:15000}, async t => {
  const home=await mkdtemp(join(tmpdir(),'shun-panel-test-'))
  const log=[]
  const server=await startHostServer(join(home,'desktop-capabilities'), {
    async initialize(){},async close(){},
    async call(method,input){
      log.push([method,input])
      if(method==='conversation.device.pair') return {qr:'fixture',expiresAt:Date.now()+30000}
      if(method==='conversation.device.list') return {phones:[],computers:[]}
      if(method==='conversation.schedule.list') return []
      return true
    }
  })
  const child=bridge(home)
  t.after(async()=>{child.kill();await server.close();await rm(home,{recursive:true,force:true})})
  const stream=createInterface({input:child.stdout})[Symbol.asyncIterator]()
  async function request(op,payload={}){
    child.stdin.write(JSON.stringify({op,id:'fixture',...payload})+'\n')
    const reply=JSON.parse((await stream.next()).value)
    assert.ok(!reply.error,op)
    return reply.result
  }
  assert.match((await request('pair')).svg,/<svg/)
  for(const op of ['connect','forget','disconnect']){
    await request(op,{text:'code',target:'one'})
    assert.deepEqual(log.at(-2),['conversation.device.'+op,op==='connect'?{code:'code'}:{id:'one'}])
  }
  const {draft}=await request('schedules')
  for(const [mode,expression] of [['daily','30 10 * * *'],['weekly','30 10 * * 2'],['weekdays','30 10 * * 1-5'],['hourly','30 * * * *'],['custom','1 2 3 * *'],['once',null]]){
    await request('schedule-create',{target:{...draft,mode,weekday:'2',time:'10:30',cron:'1 2 3 * *',name:'Name',prompt:'Prompt',timezone:'Asia/Shanghai'}})
    const [method,{schedule}]=log.at(-2)
    assert.equal(method,'conversation.schedule.create')
    assert.equal(schedule.taskId,'fixture')
    assert.equal(schedule.missedPolicy,'run_once')
    assert.deepEqual(schedule.trigger,expression?{kind:'cron',expression,timezone:'Asia/Shanghai'}:{kind:'once',at:new Date(draft.at).toISOString()})
  }
  await request('schedule-edit',{target:{...draft,id:'one',name:'Edited'}})
  assert.equal(log.at(-2)[1].patch.name,'Edited')
  await request('schedule-state',{target:'one',enabled:false})
  assert.deepEqual(log.at(-2),['conversation.schedule.update',{id:'one',patch:{status:'paused'}}])
  for(const op of ['remove','run']){
    await request('schedule-'+op,{target:'one'})
    assert.deepEqual(log.at(-2),['conversation.schedule.'+op,{id:'one'}])
  }
})

test('project actions review archived and live members by full path before deletion', {timeout:15000}, async t => {
  const home=await mkdtemp(join(tmpdir(),'shun-project-test-'))
  const target='/A/shared'
  const local={id:'a',workspace:target}
  const archived={id:'b',workspace:target,archivedAt:1}
  const log=[]
  let processes=[]
  const server=await startHostServer(home,{
    async initialize(){},async close(){},
    async call(method,input){
      if(method==='task.list') return [local,{id:'c',workspace:'/B/shared'}]
      if(method==='background.list') return processes
      log.push([method,input.taskId])
      return true
    }
  })
  const desktop=await startHostServer(join(home,'desktop-capabilities'),{
    async initialize(){},async close(){},
    async call(){return [local,archived,{id:'d',workspace:target,purpose:'internal'}]}
  })
  const child=bridge(home)
  t.after(async()=>{child.kill();await server.close();await desktop.close();await rm(home,{recursive:true,force:true})})
  const stream=createInterface({input:child.stdout})[Symbol.asyncIterator]()
  async function request(op,confirmed){
    child.stdin.write(JSON.stringify({op,target,confirmed})+'\n')
    return JSON.parse((await stream.next()).value)
  }
  const {result:ids}=await request('project-review')
  assert.deepEqual(ids,['a','b'])
  local.activeRun='active'
  assert.ok((await request('project-archive')).error)
  delete local.activeRun
  processes=[{taskId:'a',state:'running'}]
  assert.ok((await request('project-delete',ids)).error)
  processes=[]
  assert.ok((await request('project-delete',['a','c'])).error)
  assert.deepEqual(log,[])
  await request('project-archive')
  await request('project-restore')
  await request('project-delete',ids)
  assert.deepEqual(log,[['task.archive','a'],['task.restore','b'],['task.delete','a'],['task.delete','b']])
})

test('multiline commands retain one summary per tool and one final answer', async () => {
  const {activityBlocks}=await import('../packages/desktop/display.mjs')
  const timeline=Array.from({length:91},(_,i)=>({type:'tool',tool:{
    id:String(i),name:'bash',input:JSON.stringify({command:'echo hello\necho hi'}),state:'done'
  }}))
  const content='Final response'
  const blocks=activityBlocks({timeline:[...timeline,{type:'text',text:content}],content},'/tmp',false)
  const tools=blocks.flatMap(b=>b.tools??[])
  assert.equal(tools.length,91)
  assert.ok(tools.every(tool=>tool.label && !/[\r\n]/.test(tool.label)))
  assert.equal(blocks.filter(b=>JSON.stringify(b).includes(content)).length,1)
})

test('activity summaries switch languages and retain each image once per group', async () => {
  const {activityBlocks}=await import('../packages/desktop/display.mjs')
  const image={id:'photo',taskId:'example',kind:'image',width:360,height:260}
  const [group]=activityBlocks({content:'',tools:[{
    id:'read',name:'read',input:JSON.stringify({path:'example.png'}),state:'done',attachments:[image,image],
  }]},'',false)
  assert.deepEqual(group.attachments,[image])
  assert.match(group.titleZh,/\p{Script=Han}/u)
  assert.notEqual(group.titleZh,group.title)
})

test('an older conversation can accept a file alone without reuploading or retrying unrelated errors', {timeout:15000}, async t => {
  const home=await mkdtemp(join(tmpdir(),'shun-upload-test-'))
  const note=join(home,'附件.txt')
  await writeFile(note,'file content')
  const sent=[]
  let uploads=0
  const server=await startHostServer(home,{
    async initialize(){},async close(){},
    async call(method,input){
      if(method==='configuration')return {}
      if(method==='attachment.add'){uploads++;return {id:'item'}}
      if(method==='task.send'){
        sent.push(input)
        if(input.taskId==='failed')throw Error('Unavailable')
        if(!input.text)throw Error('Enter a message (maximum 200000 characters).')
        return {runId:'accepted'}
      }
      throw Error('Unexpected operation')
    }
  })
  const child=bridge(home)
  t.after(async()=>{child.kill();await server.close();await rm(home,{recursive:true,force:true})})
  const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]()
  async function send(id){
    child.stdin.write(JSON.stringify({op:'send',id,text:'',files:[note]})+'\n')
    return JSON.parse((await lines.next()).value)
  }
  assert.equal((await send('old')).result.runId,'accepted')
  assert.equal(uploads,1)
  assert.deepEqual(sent.map(item=>item.text),['','附件.txt'])
  assert.deepEqual(sent[1].attachments,['item'])
  assert.ok((await send('failed')).error)
  assert.equal(sent.length,3)
})
