import { taskCommand, taskCommands } from './task-interaction.ts'
import { slashCommands } from './commands.ts'
import { connectHost } from './connection.ts'
import { createHostClient, startHostServer, verifyHost } from '../host/transport.ts'
import { runTui } from './tui.ts'
import { launchOptions } from './sessions.ts'
import { installDesktop, openDesktop } from './desktop.ts'

declare const SHUN_CLI_VERSION: string
const version = typeof SHUN_CLI_VERSION === 'undefined' ? 'development' : SHUN_CLI_VERSION
const args = process.argv.slice(2)
async function main() {
  if (args.includes('--version') || args.includes('-v')) { console.log(`Shun ${version}`); return }
  if (args.includes('--help') || args.includes('-h')) {
    console.log(`Shun ${version}\n\nshun                       Start a conversation without a workspace\nshun .                     Start a conversation in the current directory\nshun <path>                Start a conversation in a workspace\nshun --task <id>            Connect to an existing task\nshun --workspace <path>     Start in a workspace\nshun -c / --continue        Continue the latest conversation in this workspace\nshun -r / --resume          Choose a previous conversation\nshun --session <id>         Reconnect to a conversation\nshun run <message>          Run a message and stream output\n  --task <id>              Continue a saved task\nshun send --task <id> <text>  Send or steer; return a receipt\nshun send --task <id> --queue <text>  Follow up after current work\nshun interrupt --task <id> <text>  Stop and apply a correction\nshun stop --task <id>       Stop and preserve history\nshun continue --task <id> [text]  Continue the same conversation\nshun watch --task <id>      Observe a running task\nshun status --task <id>     Read task state and latest reply\n  --json                   Structured receipts/events for agents\n  --wait                   Wait for the run to finish\n  --message-file <path>    Read exact message text from a file
  status --task <id> --message-id <id> --json  Check input consumption\nshun tasks                 List tasks\nshun service status        Inspect the background service\nshun service stop          Stop the service when tasks are idle\nshun desktop               Open the desktop interface\nshun desktop --install     Download and verify the desktop installer\n\nIn the terminal:\n${slashCommands.map(item => `/${item.name.padEnd(14)} ${item.description}`).join('\n')}\n/paste attaches a clipboard image locally; /attach imports an image file.\nCtrl+D detaches; active tasks keep running. Ctrl+C stops generation or returns home; press twice at home to exit. /stop stops the current run.\n\nInstall: npm i -g @shunagent/shun\nData: ~/.shun (override with SHUN_HOME)`)
    return
  }
  if (args[0] === '--serve') {
    process.title = 'shun-service'
    const host = await startHostServer()
    let stopping = false
    const stop = () => { if (stopping) return; stopping = true; void host.close().then(() => process.exit(0)) }
    process.on('SIGTERM', stop); process.on('SIGINT', stop)
    host.server.once('shun-stop', stop)
    return
  }
  if (args[0] === 'service') {
    const call = createHostClient()
    if (args[1] === 'stop') { await call('service.stop'); console.log('Shun service is stopping.'); return }
    if (!args[1] || args[1] === 'status') { const hello = await verifyHost(call); console.log(`Shun service is running (PID ${hello.pid}).`); return }
    throw Error('Use shun service status or shun service stop.')
  }
  if (args[0] === 'desktop' && args.includes('--install')) { await installDesktop(console.log); return }
  const launch = launchOptions(args, process.cwd())
  const { taskId, workspace } = launch
  const client = new AbortController()
  const call = await connectHost(undefined, client.signal)
  if (args[0] === 'desktop') { await openDesktop(taskId); return }
  if (args[0] === 'tasks') { const tasks = await call('task.list'); if (args.includes('--json')) { console.log(JSON.stringify(tasks)); return }; for (const task of tasks) console.log(`${task.id}\t${task.activeRun ? 'running' : 'idle'}\t${task.title}`); return }
  if (taskCommands.includes(args[0])) { await taskCommand(call, args, workspace); return }
  await runTui(call, { ...launch, onClose: () => client.abort() })
}
main().catch(error => { console.error(`Shun: ${error instanceof Error ? error.message : 'Operation failed.'}`); process.exitCode = 1 })
