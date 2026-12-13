#!/usr/bin/env node
// Compatibility for source-tree scripts. npm installs the executable directly.
import {execve} from 'node:process'
import {fileURLToPath} from 'node:url'
const exe=fileURLToPath(new URL('./shun',import.meta.url))
execve(exe,[exe,...process.argv.slice(2)],process.env)
