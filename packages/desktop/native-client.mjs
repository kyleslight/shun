import {createConnection} from 'node:net'
import {spawn} from 'node:child_process'
import {once} from 'node:events'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {setTimeout as delay} from 'node:timers/promises'
import {hostPaths} from '../../src/host/paths.ts'

export function nativeClient(signal) {
  return async (method,input={})=>{
    const path=join(hostPaths().root,'native','rpc')
    for(let attempt=0;;attempt++){
      signal?.throwIfAborted()
      const socket=createConnection({path, signal})
      try { await once(socket,'connect') }
      catch(error) {
        if(attempt>=100 || !['ECONNREFUSED','ENOENT'].includes(error.code)) throw error
        if(!attempt){
          const exe=process.execPath.endsWith('/shun-bridge') ? join(dirname(process.execPath),'shun') :
            fileURLToPath(new URL('../native/target/release/shun',import.meta.url))
          const child=spawn(exe,['--serve'],{stdio:'ignore',detached:true})
          await once(child,'spawn')
          child.unref()
        }
        await delay(60,undefined,{signal})
        continue
      }
      // A disconnected response may already have committed. Never replay a write.
      socket.write(JSON.stringify({method,input})+'\n')
      const chunks=[]
      for await(const chunk of socket) chunks.push(chunk)
      const reply=JSON.parse(Buffer.concat(chunks).toString())
      if(reply.error) throw Error(reply.error)
      return reply.result
    }
  }
}
