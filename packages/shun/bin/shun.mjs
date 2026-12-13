#!/usr/bin/env node
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { existsSync } from 'node:fs'
const target = process.platform + '-' + process.arch + (process.platform === 'win32' ? '.exe' : '')
const path = fileURLToPath(new URL(target, import.meta.url))
const exe = existsSync(path) ? path : fileURLToPath(new URL(process.platform === 'win32' ? 'shun.exe' : 'shun',import.meta.url))
if (!existsSync(exe)) {
  console.error('Shun is unavailable on this platform.')
  process.exit(1)
}
if (process.platform !== 'win32' && process.execve) process.execve(exe,[exe,...process.argv.slice(2)],process.env)
const result=spawnSync(exe,process.argv.slice(2),{stdio:'inherit'})
if(result.error) throw result.error
process.exit(result.status ?? 1)
