import {test} from 'node:test'
import {strict as assert} from 'node:assert'
import {execFile} from 'node:child_process'
import {promisify} from 'node:util'
import {mkdtemp,rm} from 'node:fs/promises'
import {createServer} from 'node:http'
import {createConnection} from 'node:net'
import {once} from 'node:events'
import {resolve,join} from 'node:path'
import {tmpdir} from 'node:os'
import {Type} from 'typebox'
import {runAgentSession} from '../src/main/agent-runtime.ts'
import {activeToolNames,webSearchGroundRules} from '../src/main/capabilities.ts'
import {assistantToolProfile} from '../src/main/assistant-tool-profile.ts'
import {assistantResponseExtension} from '../src/main/assistant-response.ts'

test('personal conversation compares requests and events through discovery, execution and resume',async t=>{
  const root=await mkdtemp(join(tmpdir(),'shun-compare-'))
  const exe=resolve(process.env.SHUN_TEST_BIN||'packages/native/target/release/shun')
  const cli=async(...args)=>(await promisify(execFile)(exe,args,{cwd:root,env:{...process.env,SHUN_HOME:root,SHUN_USER_DATA:root,SHUN_API_KEY:'fixture'}})).stdout
  const selected=['web_search','web_read','research_fanout','memory_search','history_search','background_list','web_history_read','topic_read','topic_update','memory_update','assistant_task_read','assistant_task_start','assistant_task_continue','plugin_tool_search','read','bash','grep','ls','find','edit','write']
  const profiles=[[],[]]
  const events=[[],[]]
  let phase=0
  const server=createServer(async(req,res)=>{
    let raw=''
    for await(const chunk of req)raw+=chunk
    const {model,messages,tools}=JSON.parse(raw)
    const observed=profiles[phase]
    const n=observed.length
    const names=tools.map(t=>t.function.name).filter(k=>selected.includes(k)).sort()
    const history=messages.filter(m=>['user','assistant','tool'].includes(m.role)).map(m=>[m.role,m.tool_calls?.[0]?.function.name||'',m.role==='tool'&&m.content==='[]'])
    const system=messages.filter(m=>m.role==='system').map(m=>m.content).join('\n')
    observed.push({names,history,quick:system.includes('For a quick public lookup, stay on the requested sources.'),policy:system.includes('Personal conversation response policy'),rules:webSearchGroundRules.map(rule=>system.includes(rule)),users:messages.filter(m=>m.role==='user').map(m=>m.content)})
    res.writeHead(200,{'content-type':'text/event-stream'})
    const push=(delta,finish_reason=null)=>res.write('data: '+JSON.stringify({id:'test-'+n,object:'chat.completion.chunk',created:Math.floor(Date.now()/1000),model,choices:[{index:0,delta,finish_reason}]})+'\n\n')
    if(n===3){
      push({role:'assistant',tool_calls:[{index:0,id:'bad',type:'function',function:{name:'web_read',arguments:JSON.stringify({url:'http://127.0.0.1/',task_depth:'fact_lookup',task_depth_reason:'Check the page'})}}]})
      push({},'tool_calls')
    }else if(n===0||n===1){
      const name=n===0?'plugin_tool_search':'background_list'
      const args=n===0?{query:'background_list',limit:1}:{}
      push({role:'assistant',tool_calls:[{index:0,id:'call-'+n,type:'function',function:{name,arguments:JSON.stringify(args)}}]})
      push({},'tool_calls')
    }else{
      push({role:'assistant',content:'Complete'})
      push({},'stop')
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
  const endpoint='http://127.0.0.1:'+server.address().port+'/v1'
  const model='deepseek-test'
  const settings={endpoint,apiKey:'',providerId:'test-provider',providers:[{id:'test-provider',name:'Test',kind:'custom',endpoint,apiKey:'',contextWindow:32768}],model,workspace:'',temperature:0,maxTokens:2048,contextWindow:32768,autoCompact:true}
  const {tools,deferred}=assistantToolProfile(selected.slice(0,selected.indexOf('plugin_tool_search')).map(name=>({
    name,label:name,description:name,parameters:name==='web_read'?Type.Object({url:Type.String(),task_depth:Type.String(),task_depth_reason:Type.String()}):Type.Object({}),
    execute:async()=>{if(name==='web_read')throw Error('Page unavailable');return {content:[{type:'text',text:'[]'}],details:{}}}
  })),[])
  const options={agentDir:join(root,'agent'),sessionDir:join(root,'sessions'),activeTools:activeToolNames(tools.filter(tool=>!deferred.some(item=>item.tool===tool)).map(tool=>tool.name)),customTools:tools,deferredTools:deferred,enableExtensionTools:true,extensions:[assistantResponseExtension()]}
  const taskId=crypto.randomUUID()
  const inputs=['List background processes','Continue']
  for(const text of inputs)await runAgentSession({id:crypto.randomUUID(),taskId,text,history:[],settings},new AbortController().signal,e=>events[0].push(e),options)
  phase=1
  const rpc=async(method,input={})=>{
    const socket=createConnection(join(root,'native/rpc'))
    socket.write(JSON.stringify({method,input})+'\n')
    const chunks=[]
    for await(const b of socket)chunks.push(b)
    return JSON.parse(Buffer.concat(chunks)).result
  }
  await cli('connect',endpoint,model)
  const {id}=await rpc('assistant.open')
  for(const text of inputs)await cli('run','--task',id,text)
  events[1]=(await rpc('task.events',{taskId:id})).events.map(e=>e.payload.event).filter(Boolean)
  const calls=rows=>rows.filter(e=>e.type==='tool'&&!(e.tool.state==='running'&&e.tool.fanout)).map(e=>[e.tool.name,e.tool.state])
  const read=events[1].filter(e=>e.tool?.name==='web_read'&&e.tool.fanout)
  assert.equal(read[0].tool.fanout.lines[0].state,'running')
  assert.equal(read.at(-1).tool.fanout.lines[0].state,'failed')
  assert.equal(profiles[0].length,5)
  assert.ok(profiles[0][0].rules.every(Boolean)&&profiles[0][0].policy)
  assert.ok(profiles[0][0].quick)
  assert.ok(profiles[0][0].names.includes('web_search'))
  assert.ok(profiles[0][0].names.includes('research_fanout'))
  assert.ok(profiles[0][0].names.includes('bash'))
  assert.ok(!profiles[0][0].names.includes('background_list'))
  assert.ok(profiles[0][3].names.includes('background_list'))
  assert.deepEqual(profiles[1],profiles[0])
  assert.deepEqual(calls(events[1]),calls(events[0]))
})

test('parallel research matches the earlier concurrency limit, isolation, digest order and deduplication',{timeout:20000},async t=>{
  const {runResearchFanout,formatResearchFindings,defaultResearchFanoutLimits}=await import('../src/main/research-fanout.ts')
  const root=await mkdtemp(join(tmpdir(),'shun-lines-'))
  const exe=resolve(process.env.SHUN_TEST_BIN||'packages/native/target/release/shun')
  const cli=async(...args)=>(await promisify(execFile)(exe,args,{cwd:root,env:{...process.env,SHUN_HOME:root,SHUN_USER_DATA:root,SHUN_API_KEY:'fixture'}})).stdout
  const questions=['First question','Second question','Third question','Fourth question','FIFTH question','first   QUESTION']
  const answer=q=>q==='First question'?'x'.repeat(4600):'Finding for '+q
  const expected=formatResearchFindings(await runResearchFanout(questions,async q=>answer(q)))
  let active=0,peak=0,digest,release
  const gate=new Promise(resolve=>{release=resolve})
  const childRequests=[]
  const server=createServer(async(req,res)=>{
    let raw=''
    for await(const chunk of req)raw+=chunk
    const {messages,tools}=JSON.parse(raw)
    let delta
    const names=tools.map(t=>t.function.name).sort()
    if(names.length===2){
      const q=messages.at(-1).content[0].text
      childRequests.push({names,q,roles:messages.map(m=>m.role)})
      peak=Math.max(peak,++active)
      if(active===3)release()
      await gate
      if(q==='First question')await new Promise(resolve=>setTimeout(resolve,80))
      active--
      delta={content:answer(q)}
    }else if(messages.at(-1).role==='tool'){
      digest=messages.at(-1).content
      delta={content:'Done'}
    }else{
      assert.ok(names.includes('research_fanout'))
      const fanout=tools.find(t=>t.function.name==='research_fanout').function
      assert.match(fanout.description,/independent lines of inquiry in parallel/i)
      assert.match(fanout.description,/in-depth, independent investigations/i)
      delta={tool_calls:[{index:0,id:'lines',type:'function',function:{name:'research_fanout',arguments:JSON.stringify({questions})}}]}
    }
    res.writeHead(200,{'content-type':'text/event-stream'})
    res.end('data: '+JSON.stringify({usage:{prompt_tokens:120,prompt_tokens_details:{cached_tokens:96},total_tokens:150},choices:[{index:0,delta,finish_reason:delta.tool_calls?'tool_calls':'stop'}]})+'\n\ndata: [DONE]\n\n')
  })
  server.listen(0,'127.0.0.1')
  await once(server,'listening')
  t.after(async()=>{
    release();server.closeAllConnections();server.close()
    await cli('service','stop').catch(()=>{})
    await rm(root,{recursive:true,force:true})
  })
  await cli('connect','http://127.0.0.1:'+server.address().port+'/v1','test-model')
  const socket=createConnection(join(root,'native/rpc'))
  socket.write(JSON.stringify({method:'assistant.open',input:{}})+'\n')
  const chunks=[]
  for await(const b of socket)chunks.push(b)
  const {id}=JSON.parse(Buffer.concat(chunks)).result
  await cli('run','--task',id,'Compare independent lines')
  const journal=createConnection(join(root,'native/rpc'))
  journal.write(JSON.stringify({method:'task.events',input:{taskId:id}})+'\n')
  const rows=[]
  for await(const b of journal)rows.push(b)
  const events=JSON.parse(Buffer.concat(rows)).result.events.map(e=>e.payload.event)
  const updates=events.filter(e=>e?.tool?.fanout).map(e=>e.tool)
  assert.deepEqual(updates[0].fanout.lines.map(l=>l.state),['running','running','running','pending','pending'])
  assert.ok(updates.every(t=>t.id==='lines'))
  assert.deepEqual(updates.filter(t=>t.state==='running').map(t=>t.fanout.done),[0,1,2,3,4,5])
  assert.equal(updates.at(-1).state,'done')
  assert.equal(updates.at(-1).fanout.running,false)
  assert.equal(updates.at(-1).fanout.lines[1].finding,'Finding for Second question')
  assert.ok(updates.at(-1).fanout.lines.every(l=>l.seconds>=0))
  const timings=events.filter(e=>e?.type==='context')
  assert.equal(timings.length,2)
  for(const {timing} of timings){
    assert.equal(timing.promptTokens,120)
    assert.equal(timing.cachedTokens,96)
    assert.ok(Number.isInteger(timing.firstOutputMs)&&timing.firstOutputMs>=timing.headersMs)
  }
  assert.equal(peak,defaultResearchFanoutLimits.maxParallel)
  assert.equal(childRequests.length,5)
  for(const row of childRequests){
    assert.deepEqual(row.names,['web_read','web_search'])
    assert.deepEqual(row.roles,['system','user'])
    assert.ok(questions.includes(row.q))
  }
  assert.equal(digest,expected)
})
