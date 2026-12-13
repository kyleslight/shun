import { test } from 'node:test'
import { execFileSync } from 'node:child_process'

test('native terminal checks permissions, workspace, resize, Unicode and exit', () => {
  execFileSync('cargo', ['test', '--locked', '--manifest-path', 'packages/desktop/services/Cargo.toml', '--lib', '--test', 'terminal'], { stdio: 'inherit' })
})
