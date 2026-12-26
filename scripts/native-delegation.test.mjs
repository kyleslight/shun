import {test} from 'node:test'
import assert from 'node:assert/strict'
import {createServer} from 'node:http'
import {once} from 'node:events'
import {createConnection} from 'node:net'
import {mkdtemp,rm,readFile} from 'node:fs/promises'
import {execFile} from 'node:child_process'
import {promisify} from 'node:util'
import {join,resolve} from 'node:path'
import {tmpdir} from 'node:os'
import {setTimeout as wait} from 'node:timers/promises'
import {personalWorkAllocationPolicy} from '../src/main/assistant-work-allocation.ts'

test('delegation keeps the conversation responsive and resumes the same task with queued instructions', {timeout:30000},async t=>{
  const root=await mkdtemp(join(tmpdir(),'shun-handoff-'))
  const exe=resolve(process.env.SHUN_TEST_BIN||'packages/native/target/release/shun')
  const cli=(...args)=>promisify(execFile)(exe,args,{cwd:root,env:{...process.env,SHUN_HOME:root,SHUN_USER_DATA:root,SHUN_API_KEY:'fixture'}})
  const rpc=async(method,input={})=>{
    const socket=createConnection(process.platform==='win32'?'\\\\.\\pipe\\shun-'+await readFile(join(root,'native/rpc'),'utf8'):join(root,'native/rpc'))
    socket.write(JSON.stringify({method,input})+'\n')
    const chunks=[]
    for await(const b of socket) chunks.push(b)
    const {error,result}=JSON.parse(Buffer.concat(chunks))
    if(error) throw Error(error)
    return result
  }
  let action, receipt, parentRequest
  const children=[], childTools=[]
  const server=createServer(async(req,res)=>{
    let raw=''
    for await(const chunk of req)raw+=chunk
    const {messages,tools}=JSON.parse(raw)
    const parent=tools.some(x=>x.function.name==='assistant_task_start')
    const last=messages.at(-1)
    let delta={content:'answer'}
    if(!parent){
      children.push(messages)
      childTools.push(tools.map(t=>t.function.name))
      if(children.length===1)return
      if(last.role==='tool') delta={content:'Finished inspection'}
      else {
        const report={goal:'Check performance',status:'partial',summary:'Verified child result',evidence:['Local check'],remaining:['Device test'],completedRequirements:[0]}
        delta={tool_calls:[{index:0,id:crypto.randomUUID(),type:'function',function:{name:'assistant_task_report',arguments:JSON.stringify(report)}}]}
      }
    }else if(last.role==='tool'){
      receipt=last.content
    }else if(action){
      parentRequest={messages,tools}
      delta={tool_calls:[{index:0,id:crypto.randomUUID(),type:'function',function:{name:'assistant_task_'+action[0],arguments:JSON.stringify(action[1])}}]}
    }
    res.writeHead(200,{'content-type':'text/event-stream'})
    res.end('data: '+JSON.stringify({choices:[{index:0,delta,finish_reason:delta.tool_calls?'tool_calls':'stop'}]})+'\n\ndata: [DONE]\n\n')
  })
  server.listen(0,'127.0.0.1')
  await once(server,'listening')
  t.after(async()=>{server.closeAllConnections();server.close();await cli('service','stop').catch(()=>{});await rm(root,{recursive:true,force:true})})
  await cli('connect','http://127.0.0.1:'+server.address().port+'/v1','test-model')
  const {id}=await rpc('assistant.open')
  const snapshot=taskId=>rpc('task.snapshot',{taskId})
  const ask=async(text,name,args,attachments=[])=>{
    action=name?[name,args]:null
    receipt=undefined
    await rpc('task.send',{taskId:id,text,attachments})
    for(let i=0;i<300;i++){
      const value=await snapshot(id)
      if(!value.activeRun){
        const reply=value.turns.filter(turn=>!turn.backgroundUpdate).at(-1)
        if(name==='start'){
          assert.equal(reply.content,'I’ll start a separate task for “Build”.\n\nanswer')
          assert.equal(reply.timeline[0].type,'text')
          assert.equal(reply.timeline.find(entry=>entry.type==='tool').tool.name,'assistant_task_start')
        }else assert.equal(reply.content,'answer')
        return receipt
      }
      await wait(15)
    }
    assert.fail('Parent blocked on child execution')
  }
  const workspace=join(root,'project')
  const image=await rpc('attachment.add',{taskId:id,name:'sample.png',data:'iVBORw0KGgo='})
  const other=await rpc('attachment.add',{taskId:id,name:'unrelated.txt',data:'YWJj'})
  const start={title:'Build',goal:'Check performance',requirements:['keep layout'],prompt:'Profile this project',workspace,createWorkspace:true,includeCurrentMessage:false,sourceExcerpts:[{messageId:'current',text:'Fix scrolling',attachmentIds:[image.id]}]}
  const {taskId,goal,delivery}=JSON.parse(await ask('Fix scrolling. Unrelated question.','start',start,[image.id,other.id]))
  assert.equal(delivery,'started')
  assert.ok(parentRequest.messages[0].content.includes(personalWorkAllocationPolicy))
  for(const name of ['start','continue','read','update'])assert.ok(parentRequest.tools.some(t=>t.function.name==='assistant_task_'+name))
  await ask('Are you still here?')
  assert.equal(children.length,1)
  assert.ok(childTools[0].includes('assistant_task_report'))
  assert.ok(!childTools[0].includes('assistant_task_start'))
  const forwarded=(await snapshot(taskId)).turns[0].attachments
  assert.equal(forwarded.length,1)
  assert.equal(forwarded[0].taskId,taskId)
  assert.notEqual(forwarded[0].id,image.id)
  assert.match(JSON.stringify(children[0]),/iVBORw0KGgo=/)
  assert.match(JSON.stringify(children[0]),/Fix scrolling/)
  assert.doesNotMatch(JSON.stringify(children[0]),/Unrelated question/)
  assert.ok((await rpc('task.list')).some(t=>t.id===taskId))
  const first=(await snapshot(taskId)).activeRun
  assert.ok(first)
  const more={taskId,expectedGoal:goal,prompt:'Check tabs',includeCurrentMessage:true}
  assert.match(await ask('wrong','continue',{...more,expectedGoal:'other'}),/goal changed/)
  assert.equal((await snapshot(taskId)).activeRun,first)
  assert.equal(JSON.parse(await ask('status','read',{taskId})).running,true)
  assert.equal(JSON.parse(await ask('later','continue',{...more,interrupt:false})).delivery,'queued')
  const paused=JSON.parse(await ask('pause','update',{taskId,pause:true}))
  assert.equal(paused.pendingMessages,1)
  assert.equal(paused.running,false)
  assert.equal(JSON.parse(await ask('resume','continue',{...more,prompt:'Resume now'})).taskId,taskId)
  for(let i=0;i<300;i++){
    const reports=(await snapshot(id)).turns.filter(t=>t.backgroundUpdate)
    if(reports.length){
      assert.equal(reports.length,1)
      assert.equal(reports[0].backgroundUpdate.taskId,taskId)
      assert.match(reports[0].content,/Verified child result/)
      assert.match(JSON.stringify(children.at(-1)),/Check tabs.*Resume now/s)
      assert.match(reports[0].content,/Device test/)
      assert.equal((await snapshot(taskId)).task.assistantReport.report.status,'partial')
      const link=JSON.parse(await ask('check again','read',{taskId}))
      assert.equal(link.goal,goal)
      assert.equal(link.running,false)
      assert.equal((await snapshot(taskId)).task.assistantPaused,false)
      return
    }
    await wait(25)
  }
  assert.fail('No result delivered')
})
