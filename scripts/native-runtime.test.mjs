import {test} from 'node:test'
import {strict as assert} from 'node:assert'
import {execFile} from 'node:child_process'
import {promisify} from 'node:util'
import {mkdtemp,rm,writeFile,readFile} from 'node:fs/promises'
import {createServer} from 'node:http'
import {createConnection} from 'node:net'
import {once} from 'node:events'
import {setTimeout as sleep} from 'node:timers/promises'
import {tmpdir} from 'node:os'
import {resolve,join} from 'node:path'

test('Native CLI and service share an isolated durable task journal', {timeout:process.platform==="win32"?120000:30000},async t=>{
  const root=await mkdtemp(join(tmpdir(),'shun-rust-'))
  const exe=resolve(process.env.SHUN_TEST_BIN||'packages/native/target/release/shun'+(process.platform==='win32'?'.exe':''))
  const cli=async(...args)=>{
    if(process.env.CI) t.diagnostic('CLI '+args[0]+' '+(args.at(-1)??''))
    return (await promisify(execFile)(exe,args,{cwd:root,timeout:30000,env:{...process.env,SHUN_HOME:root,SHUN_USER_DATA:root,SHUN_API_KEY:'fixture'}})).stdout
  }
  const rpc=async(method,input={})=>{
    const address=join(root,'native','rpc')
    const socket=createConnection(process.platform==='win32' ? '\\\\.\\pipe\\shun-'+await readFile(address,'utf8') : address)
    socket.setTimeout(10000,()=>socket.destroy(Error("RPC timeout: "+method)))
    socket.write(JSON.stringify({method,input})+'\n')
    const chunks=[]
    for await (const b of socket) chunks.push(b)
    const {error,result}=JSON.parse(Buffer.concat(chunks))
    if(error)throw Error(error)
    return result
  }
  await writeFile(join(root,'assistant-memory.json'), JSON.stringify([
    {scope:'monitor:mail',text:'FAKECHECK',id:'a'},
    {scope:'personal',text:'turquoise',id:'b'}
  ]))
  const requests=[]
  const server=createServer(async(req,res)=>{
    let data=''
    for await(const part of req)data+=part
    const {messages}=JSON.parse(data)
    for (const m of messages) if (m.role==='user' && m.content?.[0]?.type==='text' && m.content.length===1) {
      assert.equal(typeof m.content[0].text,'string')
      m.content=m.content[0].text
    }
    requests.push(messages)
    const last=messages.at(-1).content
    res.writeHead(200,{'content-type':'text/event-stream'})
    const push=(delta,finish_reason=null)=>res.write('data: '+JSON.stringify({choices:[{delta,finish_reason}]})+'\n\n')
    if(last==='slow'||last==='hold') await sleep(450)
    if(last==='preview page'){
      const args={url:'index.html',screenshot:true}
      push({tool_calls:[{index:0,id:'inspect',function:{name:'browser_debug',arguments:JSON.stringify(args)}}]},'tool_calls')
    }else if(messages.at(-2)?.tool_call_id==='inspect'){
      const args={action:{type:'press',key:'w'},steps:[{type:'press',key:'a'},{type:'wait',wait_ms:50},{type:'press',key:'w'}],screenshot:true}
      push({tool_calls:[{index:0,id:'press',function:{name:'browser_preview_act',arguments:JSON.stringify(args)}}]},'tool_calls')
    }else if(last==='large evidence'||last==='read omitted'){
      const read=last==='large evidence'
      const args=read?{path:join(root,'evidence.txt')}:{toolCallId:'large',offset:8400}
      push({tool_calls:[{index:0,id:read?'large':'page',function:{name:read?'read':'history_read_result',arguments:JSON.stringify(args)}}]},'tool_calls')
    }else if(last==='recall'){
      const {tools}=JSON.parse(data)
      assert.ok(tools.some(t=>t.function.name==='memory_search'))
      push({tool_calls:[{index:0,id:'m',function:{name:'memory_search',arguments:'{}'}}]},'tool_calls')
    }else if(['read','invalid','truncated'].includes(last)){
      push({reasoning_content:'private',tool_calls:[{index:0,id:'a',function:{name:'read',arguments:'{'}}]})
      push({tool_calls:[{index:0,function:{arguments:last==='invalid'?'}':'"path":"sample.txt"}'}}]},last==='truncated'?'length':'tool_calls')
    }else{
      push({content:'你'})
      push({content:'好'},'stop')
    }
    res.end('data: [DONE]\n\n')
  })
  server.listen(0,'127.0.0.1')
  await once(server,'listening')
  t.after(async()=>{
    server.closeAllConnections();server.close()
    await cli('service','stop').catch(()=>{})
    await rm(root,{recursive:true,force:true})
  })
  await writeFile(join(root,'AGENTS.md'),'fixture-project-instructions')
  await writeFile(join(root,'sample.txt'),'from disk')
  await cli('connect','http://127.0.0.1:'+server.address().port+'/v1','test-model')
  assert.equal((await rpc('hello')).engine,'rust')
  assert.ok(!JSON.stringify(await rpc('configuration')).includes('fixture'))
  const run=async(...args)=>cli('run',...args)
  assert.equal((await run('read')).trim(),'你好')
  assert.equal(requests.at(-1).at(-1).content,'from disk')
  assert.equal(requests[0][0].content.split('fixture-project-instructions').length,2)
  const [{id}]=JSON.parse(await cli('tasks','--json'))
  const target={taskId:id}
  const events=async()=> (await rpc('task.events',target)).events
  const log=await events()
  assert.equal(JSON.stringify(log).includes('reasoning_content'),false)
  assert.deepEqual(log.map(e=>e.payload.event?.type).filter(Boolean),['reasoning','preparing_tool','tool','tool','delta','delta','done'])
  await cli('service','stop');await sleep(100)
  await cli('service','stop')
  await writeFile(join(root,'AGENTS.md'),'updated-project-instructions')
  await run('--task',id,'again')
  assert.match(requests.at(-1)[0].content,/updated-project-instructions/)
  assert.ok(!('trustRequired' in await rpc('task.snapshot',target)))
  assert.equal(requests.at(-1).find(m=>m.role==='tool').content,'from disk')
  assert.equal(requests.at(-1).find(m=>m.tool_calls).reasoning_content,'private')
  await run('--task',id,'invalid')
  assert.match(requests.at(-1).at(-1).content,/Invalid arguments/)
  await assert.rejects(run('--task',id,'truncated'),/before completing/)
  const project=await mkdtemp(join(root,'project-'))
  await writeFile(join(project,'AGENTS.md'),'local-instructions')
  const local=await rpc('task.create',{workspace:project})
  await run('--task',local.id,'project')
  assert.match(requests.at(-1)[0].content,/local-instructions/)
  await rpc('task.trust',{taskId:local.id,trusted:false})
  await run('--task',local.id,'skip')
  assert.doesNotMatch(requests.at(-1)[0].content,/local-instructions/)
  assert.match(requests.at(-1)[0].content,/updated-project-instructions/)
  const input={...target,text:'slow',runId:'remote-run-1',messageId:'remote-message-1'}
  assert.equal((await rpc('task.send',input)).runId,input.runId)
  assert.equal((await rpc('task.input',{...input,mode:'interrupt'})).duplicate,true)
  await assert.rejects(rpc('task.send',{...target,text:'duplicate'}),/already running/)
  await rpc('task.input',{...target,text:'after',mode:'followUp'})
  await rpc('task.input',{...target,text:'first',mode:'steer'})
  const other=await rpc('task.create',{workspace:root})
  await rpc('task.send',{taskId:other.id,text:'hold'})
  await rpc('task.stop',{taskId:other.id})
  assert.equal((await rpc('task.events',{taskId:other.id})).events.at(-1).payload.event.type,'cancelled')
  for(let n=0;n<80&&(await rpc('task.events',target)).activeRun;n++)await sleep(30)
  assert.deepEqual(requests.slice(-2).map(r=>r.at(-1).content),['first','after'])
  const interrupted = await rpc('task.create',{workspace:root})
  const focus={taskId:interrupted.id}
  await rpc('task.send',{...focus,text:'slow'})
  await rpc('task.input',{...focus,text:'never delivered',mode:'followUp'})
  await rpc('task.input',{...focus,text:'and memory?',mode:'interrupt'})
  for(let n=0;n<80&&(await rpc('task.events',focus)).activeRun;n++)await sleep(30)
  const users = () => requests.at(-1).filter(m=>m.role==='user').map(m=>m.content)
  assert.deepEqual(users(),['slow','and memory?'])
  await run('--task',interrupted.id,'follow up')
  assert.deepEqual(users(),['slow','and memory?','follow up'])
  await run('--task',id,'check delivery order')
  assert.deepEqual(users().slice(-4),['slow','first','after','check delivery order'])
  const image=await rpc('attachment.add',{...target,name:'pic.png',data:'iVBORw0KGgo='})
  await run('--task',id,'--file','sample.txt','file')
  assert.match(requests.at(-1).at(-1).content,/sample.txt/)
  await rpc('task.send',{...target,attachments:[image.id]})
  for(let n=0;n<80&&(await rpc('task.events',target)).activeRun;n++)await sleep(30)
  assert.match(requests.at(-1).at(-1).content[0].image_url.url,/^data:image\/png/)
  assert.equal((await rpc('task.snapshot',target)).turns.at(-1).content,'你好')
  const scheduled=await rpc('schedule.create',{schedule:{taskId:id,prompt:'scheduled',name:'Test',trigger:{kind:'once',at:new Date(Date.now()+60000).toISOString()}}})
  await rpc('schedule.update',{id:scheduled.id,patch:{status:'paused'}})
  await rpc('schedule.run',{id:scheduled.id})
  for(let n=0;n<80&&(await rpc('schedule.list'))[0].lastStatus==='running';n++)await sleep(30)
  assert.equal((await rpc('schedule.list'))[0].lastStatus,'succeeded')
  assert.equal(requests.at(-1).at(-1).content,'scheduled')
  await rpc('schedule.remove',{id:scheduled.id})
  assert.deepEqual(await rpc('schedule.list'),[])
  const assistant=await rpc('assistant.open')
  await run('--task',assistant.id,'recall')
  const recalled=requests.at(-1)
  assert.doesNotMatch(JSON.stringify(recalled),/FAKECHECK/)
  assert.doesNotMatch(recalled[0].content,/turquoise/)
  assert.equal(recalled.at(-1).role,'tool')
  assert.match(recalled.at(-1).content,/turquoise/)
  await writeFile(join(root,'evidence.txt'),'前'.repeat(8400)+'原始证据'+'后'.repeat(5000))
  await run('--task',assistant.id,'large evidence')
  assert.match(requests.at(-1).at(-1).content,/原始证据/)
  await run('--task',assistant.id,'read omitted')
  const excerpt=requests.at(-1).find(m=>m.tool_call_id==='large').content
  assert.match(excerpt,/history_read_result/)
  assert.doesNotMatch(excerpt,/原始证据/)
  assert.ok(JSON.parse(requests.at(-1).at(-1).content).text.startsWith('原始证据'))
  assert.equal(await readFile(join(root,'sample.txt'),'utf8'),'from disk')
  await run('--no-workspace','first standalone')
  const firstPrompt=requests.at(-1)[0].content
  await run('--no-workspace','second standalone')
  const nextPrompt=requests.at(-1)[0].content
  const marker='\nCurrent working directory: '
  assert.ok(firstPrompt.includes(marker))
  assert.match(firstPrompt,/confirmed empty/)
  assert.notEqual(firstPrompt,nextPrompt)
  assert.equal(firstPrompt.split(marker)[0],nextPrompt.split(marker)[0])
  if(process.env.SHUN_TEST_BROWSER){
    await writeFile(join(root,'index.html'),'<title>Ready</title><script>onkeydown=e=>document.title=e.code</script>')
    await run('preview page')
    for(const [i,title] of [[-2,'Ready'],[-1,'KeyW']]){
      const exchange=requests.at(i)
      const result=JSON.parse(exchange.at(-2).content)
      assert.equal(result.title,title)
      if(i===-1) assert.deepEqual(result.beforeSteps.map(s=>s.title),['KeyW','KeyA','KeyA'])
      const images=exchange.flatMap(m=>Array.isArray(m.content)?m.content.filter(c=>c.type==='image_url'):[])
      assert.equal(images.length,1)
      assert.ok(exchange.at(-1).content.includes(images[0]))
      assert.match(images[0].image_url.url,/^data:image\/png;base64,/)
    }
  }
})
