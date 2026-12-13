// Dedicated stream so terminal output never queues behind conversation snapshots.
import { createInterface } from 'node:readline'
import { realpath } from 'node:fs/promises'
import xterm from '@xterm/headless'
import { TerminalSessionManager } from '../../src/main/terminal-sessions.ts'
import { packages,registry,watchPackages } from './packages.mjs'

const sessions = new TerminalSessionManager()
let term, view, timer, unwatch, exited = false, blocked = false
function close() {
  clearTimeout(timer)
  sessions.dispose()
  if (view) registry.closeView(view.accessToken)
  unwatch?.()
  term?.dispose()
  view = term = unwatch = undefined
}
process.on('exit',close)
process.stdout.on('error',()=>process.exit())
function send(frame) {
  if (!process.stdout.write(JSON.stringify(frame)+'\n')) {
    blocked=true
    process.stdout.once('drain',()=>{ blocked=false; refresh() })
  }
}
function refresh() {
  if (timer || !term || blocked) return
  timer = setTimeout(()=>{
    timer = undefined
    const b=term.buffer.active
    const lines=[]
    for (let y=0;y<term.rows;y++) {
      const line=b.getLine(y+b.viewportY)
      const spans=[]
      for (let x=0;x<term.cols;x++) {
        const c=line?.getCell(x)
        if (!c?.getWidth()) continue
        const fg=c.isFgDefault()?null:c.getFgColor()
        const bg=c.isBgDefault()?null:c.getBgColor()
        const style=[fg,bg,c.isBold(),c.isItalic(),c.isUnderline(),c.isInverse(),c.isFgRGB(),c.isBgRGB()].join(',')
        const text=c.getChars()||' '
        if (spans.at(-1)?.style===style) spans.at(-1).text+=text
        else spans.push({text,style})
      }
      lines.push(spans)
    }
    send({lines,x:b.cursorX,y:b.baseY+b.cursorY-b.viewportY,exited})
  },16)
}
function authorize() {
  registry.authorizeView('terminal','terminal.main',view.accessToken,'workspace.process',view.boundWorkspace,view.boundTaskId)
}
function write(data) {
  if (!exited) { authorize();sessions.write(view.accessToken,data) }
}
async function open({workspace,id,cols,rows}) {
  if (!workspace || !id || view) throw Error()
  const root=await realpath(workspace)
  const settings=await packages()
  view=registry.openView(settings,'terminal','terminal.main',workspace,id,root)
  authorize()
  term=new xterm.Terminal({cols,rows,allowProposedApi:true,scrollback:10000})
  term.onData(write)
  sessions.open({accessToken:view.accessToken,taskId:id,workspace:root,cols,rows,emit(event){
    if (event.type==='data') term.write(event.data,refresh)
    else {
      exited=true
      term.writeln('\r\n[Process exited '+event.exitCode+']',refresh)
    }
  }})
  unwatch=watchPackages(async()=>{
    try {
      const settings=await packages()
      if (!registry.views(settings).some(v=>v.pluginId==='terminal' && v.viewId==='terminal.main')) throw Error()
      authorize()
    } catch { close();send({error:true}) }
  })
  refresh()
}
try {
  for await (const line of createInterface({input:process.stdin})) {
    const req=JSON.parse(line)
    if (req.op==='open') await open(req)
    else if (req.op==='close') break
    else if (term) {
      if (req.op==='resize') {
        authorize()
        if (!exited) sessions.resize(view.accessToken,req.cols,req.rows)
        term.resize(req.cols,req.rows)
      } else if (req.op==='scroll') term.scrollLines(req.lines)
      else if (req.op==='write' && !exited) {
        term.scrollToBottom()
        if (req.paste) {
          const value=req.data.replace(/\r?\n/g,'\r')
          const paste=term.modes.bracketedPasteMode?'\x1b[200~'+value+'\x1b[201~':value
          for(let i=0;i<paste.length;){
            let next=Math.min(i+16000,paste.length)
            if (next<paste.length && /[\uD800-\uDBFF]/.test(paste[next-1])) next--
            write(paste.slice(i,next))
            i=next
          }
        }
        else write(req.data)
      }
      refresh()
    }
  }
} catch { send({error:true}) }
finally { close() }
