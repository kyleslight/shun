import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, readdir, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { applyDefaultPluginInstallations, installMissingBundledPlugins, type Settings } from '../shared.ts'
import { createPluginArchive, pluginPackageDigest, stagePluginArchive } from './plugin-archive.ts'
import { normalizePermissionGrants } from '../plugin-manifest.ts'
import { runPluginWorker } from './plugin-worker.ts'
import { PluginPackageRegistry, validatePluginPackage } from './plugin-packages.ts'

async function makePackage(root: string, version = '0.1.0') {
  await mkdir(join(root, 'ui'), { recursive: true })
  await mkdir(join(root, 'skills', 'example-skill'), { recursive: true })
  await writeFile(join(root, 'manifest.json'), JSON.stringify({
    schemaVersion: 1,
    id: 'example-plugin',
    name: 'Example Plugin',
    description: 'A test package.',
    version,
    publisher: 'Test',
    permissions: [{ id: 'workspace.read', reason: 'Read selected files.' }],
    contributes: { views: [{ id: 'example.main', title: 'Example', location: 'workspace.right', entry: 'ui/index.html' }], skills: [{ path: 'skills' }] },
  }))
  await writeFile(join(root, 'ui', 'index.html'), '<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'self\'">')
  await writeFile(join(root, 'skills', 'example-skill', 'SKILL.md'), '---\nname: example-skill\ndescription: Example.\n---\n\n# Example\n')
}

test('package registry installs from a folder and gates views on enablement and grants', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-registry-')), bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await mkdir(bundled)
  await makePackage(source)
  const registry = new PluginPackageRegistry(bundled, installed)
  await registry.refresh()
  const manifest = await registry.installFromDirectory(source)
  assert.equal(manifest.id, 'example-plugin')
  assert.deepEqual(registry.views({ plugins: [{ id: 'example-plugin', enabled: true, permissions: [] }] }), [])
  const settings = { plugins: [{ id: 'example-plugin', enabled: true, permissions: ['workspace.read'] }] }
  const descriptor = registry.views(settings)[0]
  assert.equal('accessToken' in descriptor, false)
  assert.equal(descriptor.rail, 'on-demand')
  // The fixture declares no runtime.workspace and contributes a view, so it gets
  // the default — which is a directory it can actually use, not a refusal.
  assert.equal(descriptor.workspace, 'optional')
  const view = registry.openView(settings, 'example-plugin', 'example.main', '/workspace-a', 'task-a', '/workspace-a')
  assert.match(view.url, /^shun-plugin:\/\/example-plugin\/ui\/index\.html\?instance=[0-9a-f-]+$/)
  // A refusal names the obstacle: "unavailable or missing grants" is four different
  // problems, and a reader told which one can act on it.
  assert.throws(() => registry.openView(settings, 'no-such-plugin', 'example.main', '/workspace-a', 'task-a', '/workspace-a'), /no plugin package called "no-such-plugin"/)
  assert.throws(() => registry.openView(settings, 'example-plugin', 'example.other', '/workspace-a', 'task-a', '/workspace-a'), /has no view called "example.other"/)
  assert.throws(() => registry.openView({ plugins: [{ id: 'example-plugin', enabled: false }] }, 'example-plugin', 'example.main', '/workspace-a', 'task-a', '/workspace-a'), /is not enabled for this task/)
  assert.throws(() => registry.openView({ plugins: [{ id: 'example-plugin', enabled: true, permissions: [] }] }, 'example-plugin', 'example.main', '/workspace-a', 'task-a', '/workspace-a'), /missing the permission grants its view needs/)
  const reopened = registry.openView(settings, 'example-plugin', 'example.main', '/workspace-a', 'task-a', '/workspace-a')
  assert.notEqual(reopened.url, view.url)
  assert.equal(view.boundTaskId, 'task-a')
  assert.equal(registry.authorizeView('example-plugin', 'example.main', view.accessToken, 'workspace.read', '/workspace-a', 'task-a').id, 'example-plugin')
  assert.equal(registry.authenticateView('example-plugin', 'example.main', view.accessToken, '/workspace-a', 'task-a').id, 'example-plugin')
  assert.throws(() => registry.authenticateView('example-plugin', 'example.main', view.accessToken, '/workspace-b', 'task-a'), /another workspace/)
  assert.throws(() => registry.authenticateView('example-plugin', 'example.main', view.accessToken, '/workspace-a', 'task-b'), /another task/)
  assert.throws(() => registry.authorizeView('example-plugin', 'example.main', 'forged', 'workspace.read', '/workspace-a', 'task-a'), /missing or expired/)
  assert.throws(() => registry.authenticateView('example-plugin', 'example.main', 'forged', '/workspace-a', 'task-a'), /missing or expired/)
  assert.equal(registry.closeView(view.accessToken), true)
  assert.throws(() => registry.authenticateView('example-plugin', 'example.main', view.accessToken, '/workspace-a', 'task-a'), /missing or expired/)
  assert.equal(registry.skillDirectories({ plugins: [{ id: 'example-plugin', enabled: true }] })[0].pluginId, 'example-plugin')
  assert.equal(registry.states({ plugins: [{ id: 'example-plugin' }] })[0].reloadable, true)

  await makePackage(source, '0.2.0')
  assert.equal((await registry.reload('example-plugin')).version, '0.2.0')
  assert.equal(JSON.parse(await readFile(join(installed, 'example-plugin', 'manifest.json'), 'utf8')).version, '0.2.0')
  assert.equal(await registry.remove('example-plugin'), true)
  assert.equal(registry.manifest('example-plugin'), undefined)
  assert.equal(await readFile(join(source, 'manifest.json'), 'utf8').then(() => true), true)
  assert.equal(await registry.remove('example-plugin'), false)
})

test('package registry never removes built-in plugins', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-builtin-plugin-registry-'))
  const bundled = join(root, 'bundled'), installed = join(root, 'installed'), builtin = join(bundled, 'example-plugin')
  await makePackage(builtin)
  const registry = new PluginPackageRegistry(bundled, installed)
  await registry.refresh()

  assert.equal(registry.manifest('example-plugin')?.source, 'builtin')
  await assert.rejects(registry.remove('example-plugin'), /Built-in plugins cannot be removed/)
  assert.equal(JSON.parse(await readFile(join(builtin, 'manifest.json'), 'utf8')).id, 'example-plugin')
})

test('legacy primary plugin views are constrained to the right panel', () => {
  const manifest = validatePluginPackage({ schemaVersion: 1, id: 'legacy-view', name: 'Legacy', description: 'Legacy view.', version: '1.0.0', publisher: 'Test', contributes: { views: [{ id: 'legacy.main', title: 'Legacy', location: 'workspace.main', entry: 'ui/index.html' }] } })
  assert.equal(manifest.contributes?.views?.[0].location, 'workspace.right')
})

test('only a built-in plugin may contribute a bottom workspace view', () => {
  const base = { schemaVersion: 1, id: 'terminal', name: 'Terminal', description: 'Interactive shell.', version: '1.0.0', publisher: 'Test', contributes: { views: [{ id: 'terminal.main', title: 'Terminal', location: 'workspace.bottom', entry: 'ui/index.html', rail: 'transient', launch: ['user'] }] } }
  assert.throws(() => validatePluginPackage(base), /Unsupported plugin view location/)
  assert.equal(validatePluginPackage(base, 'builtin').contributes?.views?.[0].location, 'workspace.bottom')

  // A view that covers the workspace has to be asked for: a preview of a running page, a game, or a
  // rendered document needs the whole surface, and nothing else on screen is reachable while it has
  // it, so the plugin declares the permission and the user grants it on install.
  const fullSurface = { schemaVersion: 1, id: 'preview', name: 'Preview', description: 'Preview a running page.', version: '1.0.0', publisher: 'Test', contributes: { views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.full', entry: 'ui/index.html' }] } }
  assert.throws(() => validatePluginPackage(fullSurface), /workspace.fullscreen permission/)
  assert.equal(validatePluginPackage({ ...fullSurface, permissions: [{ id: 'workspace.fullscreen', reason: 'Show the running page at full size.' }] }).contributes?.views?.[0].location, 'workspace.full')
})

test('package validation rejects traversal, conversation UI, and unsupported permission ids', () => {
  const base = { schemaVersion: 1, id: 'example-plugin', name: 'Example', description: 'Example.', version: '1.0.0', publisher: 'Test' }
  assert.throws(() => validatePluginPackage({ ...base, contributes: { views: [{ id: 'example.main', title: 'Example', location: 'workspace.right', entry: '../index.html' }] } }), /package-relative/)
  assert.throws(() => validatePluginPackage({ ...base, permissions: [{ id: 'conversation.ui', reason: 'Put a button in the conversation.' }] }), /Unsupported plugin permission/)
  assert.throws(() => validatePluginPackage({ ...base, permissions: [{ id: 'everything', reason: 'No.' }] }), /Unsupported plugin permission/)
})

test('package validation accepts the narrow Git write permission', () => {
  const manifest = validatePluginPackage({ schemaVersion: 1, id: 'git-actions', name: 'Git Actions', description: 'Structured Git actions.', version: '1.0.0', publisher: 'Test', permissions: [{ id: 'workspace.git.write', reason: 'Run selected Git actions.' }] })
  assert.deepEqual(manifest.permissions, [{ id: 'workspace.git.write', reason: 'Run selected Git actions.' }])
})

test('package validation accepts the explicit workspace reveal permission', () => {
  const manifest = validatePluginPackage({ schemaVersion: 1, id: 'file-reveal', name: 'File Reveal', description: 'Reveal selected workspace files.', version: '1.0.0', publisher: 'Test', permissions: [{ id: 'workspace.reveal', reason: 'Reveal a user-selected file.' }] })
  assert.deepEqual(manifest.permissions, [{ id: 'workspace.reveal', reason: 'Reveal a user-selected file.' }])
})

test('package validation keeps ordinary views on demand and declares workspace scope explicitly', () => {
  const base = { schemaVersion: 1, id: 'preview', name: 'Preview', description: 'Preview files.', version: '1.0.0', publisher: 'Test' }
  const manifest = validatePluginPackage({ ...base, runtime: { workspace: 'required' }, contributes: { views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.right', entry: 'ui/index.html', rail: 'on-demand', launch: ['user', 'assistant', 'tool-result'] }] } })
  assert.deepEqual(manifest.runtime, { workspace: 'required' })
  assert.deepEqual(manifest.contributes?.views?.[0].launch, ['user', 'assistant', 'tool-result'])
  assert.throws(() => validatePluginPackage({ ...base, contributes: { views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.right', entry: 'ui/index.html', rail: 'workspace' }] } }), /built-in workspace utilities/)
  assert.throws(() => validatePluginPackage({ ...base, runtime: { workspace: 'none' }, permissions: [{ id: 'workspace.read', reason: 'Read files.' }] }), /workspace-independent/)
  const builtin = validatePluginPackage({ ...base, contributes: { views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.right', entry: 'ui/index.html', rail: 'workspace' }] } }, 'builtin')
  assert.equal(builtin.contributes?.views?.[0].rail, 'workspace')
})

test('file-change view activation is bounded, non-disruptive, and requires tool-result launch', () => {
  const base = { schemaVersion: 1, id: 'tex-preview', name: 'TeX Preview', description: 'Preview TeX files.', version: '1.0.0', publisher: 'Test' }
  const manifest = validatePluginPackage({ ...base, runtime: { workspace: 'required' }, contributes: { views: [{
    id: 'tex-preview.main', title: 'TeX Preview', location: 'workspace.right', entry: 'ui/index.html', rail: 'on-demand', launch: ['user', 'tool-result'], activation: { fileChanges: ['**/*.tex'] },
  }] } })
  assert.deepEqual(manifest.contributes?.views?.[0].activation, { fileChanges: ['**/*.tex'] })
  assert.throws(() => validatePluginPackage({ ...base, contributes: { views: [{ id: 'tex-preview.main', title: 'TeX Preview', location: 'workspace.right', entry: 'ui/index.html', launch: ['user'], activation: { fileChanges: ['**/*.tex'] } }] } }), /requires tool-result/)
  assert.throws(() => validatePluginPackage({ ...base, contributes: { views: [{ id: 'tex-preview.main', title: 'TeX Preview', location: 'workspace.right', entry: 'ui/index.html', launch: ['tool-result'], activation: { fileChanges: ['../*.tex'] } }] } }), /safe workspace-relative glob/)
})

test('local endpoint activation supports transient previews that never require a rail entry', () => {
  const base = { schemaVersion: 1, id: 'browser-preview', name: 'Browser Preview', description: 'Preview local pages.', version: '1.0.0', publisher: 'Test' }
  const manifest = validatePluginPackage({ ...base, runtime: { workspace: 'optional' }, contributes: { views: [{
    id: 'browser-preview.main', title: 'Browser Preview', location: 'workspace.right', entry: 'ui/index.html', rail: 'transient', launch: ['user', 'assistant'], activation: { localEndpoints: true },
  }] } }, 'builtin')
  assert.equal(manifest.contributes?.views?.[0].rail, 'transient')
  assert.deepEqual(manifest.contributes?.views?.[0].activation, { localEndpoints: true })
  assert.throws(() => validatePluginPackage({ ...base, contributes: { views: [{ id: 'browser-preview.main', title: 'Browser Preview', location: 'workspace.right', entry: 'ui/index.html', activation: { localEndpoints: false } }] } }), /localEndpoints must be true/)
})

test('a plugin cannot put its own control inside the conversation', () => {
  const base = { schemaVersion: 1, id: 'preview', name: 'Preview', description: 'Preview files.', version: '1.0.0', publisher: 'Test' }
  // The transcript, the actions on a message, and the composer belong to the person reading them.
  // A plugin that wants an entry point contributes a view and lets that view be opened.
  assert.throws(() => validatePluginPackage({ ...base, contributes: {
    views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.right', entry: 'ui/index.html', launch: ['user'] }],
    conversationActions: [{ id: 'open-preview', title: 'Open preview', placement: 'message', viewId: 'preview.main' }],
  } }), /A plugin cannot put a control inside the conversation/)
  assert.throws(() => validatePluginPackage({ ...base, contributes: { views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.right', entry: 'ui/index.html', launch: ['conversation-action'] }] } }), /launch must contain unique supported sources/)
  // A manifest published before the boundary was drawn may carry an empty list; it contributes nothing.
  const published = validatePluginPackage({ ...base, contributes: { conversationActions: [], views: [{ id: 'preview.main', title: 'Preview', location: 'workspace.right', entry: 'ui/index.html', launch: ['user'] }] } })
  assert.deepEqual(published.contributes?.views?.length, 1)
})

test('package validation preserves a package-relative custom SVG icon', async () => {
  const manifest = validatePluginPackage({ schemaVersion: 1, id: 'visual-plugin', name: 'Visual', description: 'Visual plugin.', version: '1.0.0', publisher: 'Test', icon: 'assets/icon.svg' })
  assert.equal(manifest.icon, 'plugin')
  assert.equal(manifest.iconAsset, 'assets/icon.svg')
  assert.throws(() => validatePluginPackage({ schemaVersion: 1, id: 'visual-plugin', name: 'Visual', description: 'Visual plugin.', version: '1.0.0', publisher: 'Test', icon: '../icon.svg' }), /package-relative/)
  assert.throws(() => validatePluginPackage({ schemaVersion: 1, id: 'visual-plugin', name: 'Visual', description: 'Visual plugin.', version: '1.0.0', publisher: 'Test', icon: 'icon.png' }), /SVG/)
})

test('package validation accepts a fixed high-trust worker only with its explicit permission', async () => {
  const base = { schemaVersion: 1, id: 'native-preview', name: 'Native Preview', description: 'Runs a package worker.', version: '1.0.0', publisher: 'Test', contributes: { workers: [{ id: 'render', entry: 'worker/index.mjs', timeoutMs: 45_000 }] } }
  assert.throws(() => validatePluginPackage(base), /workspace\.process/)
  const manifest = validatePluginPackage({ ...base, permissions: [{ id: 'workspace.process', reason: 'Run the package renderer.' }] })
  assert.deepEqual(manifest.contributes?.workers, [{ id: 'render', entry: 'worker/index.mjs', timeoutMs: 45_000 }])

  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-worker-package-')), bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await mkdir(join(source, 'worker'), { recursive: true }); await mkdir(bundled)
  await writeFile(join(source, 'manifest.json'), JSON.stringify({ ...base, permissions: [{ id: 'workspace.process', reason: 'Run the package renderer.' }] }))
  await writeFile(join(source, 'worker', 'index.mjs'), 'process.stdout.write("null")')
  const registry = new PluginPackageRegistry(bundled, installed)
  await registry.refresh(); await registry.installFromDirectory(source)
  assert.match(registry.worker('native-preview', 'render').entry, /worker\/index\.mjs$/)
  assert.throws(() => registry.worker('native-preview', 'missing'), /Unknown plugin worker/)
})

test('native worker runtimes select one declared executable for the current platform and architecture', async () => {
  const executable = {
    id: 'renderer', version: '1.2.3', targets: [
      { platform: 'darwin', arch: 'arm64', archive: 'tar.gz', entry: 'renderer', bytes: 10, url: 'https://example.com/renderer-darwin-arm64.tar.gz' },
      { platform: 'win32', arch: 'x64', archive: 'zip', entry: 'renderer.exe', bytes: 12, url: 'https://example.com/renderer-win32-x64.zip' },
    ],
  }
  const base = {
    schemaVersion: 1, id: 'native-renderer', name: 'Native Renderer', description: 'Runs a portable package renderer.', version: '1.0.0', publisher: 'Test',
    permissions: [{ id: 'workspace.process', reason: 'Render the selected workspace document.' }],
    runtime: { workspace: 'required', executables: [executable] },
    contributes: { workers: [{ id: 'render', entry: 'worker/index.mjs', timeoutMs: 90_000, runtime: ['renderer'] }] },
  }
  const manifest = validatePluginPackage(base)
  assert.deepEqual(manifest.runtime?.executables, [executable])
  assert.deepEqual(manifest.contributes?.workers?.[0].runtime, ['renderer'])
  assert.throws(() => validatePluginPackage({ ...base, contributes: { workers: [{ id: 'render', entry: 'worker/index.mjs', runtime: ['missing'] }] } }), /unknown runtime executable/)

  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-native-runtime-'))
  const bundled = join(root, 'bundled'), installed = join(root, 'installed'), cache = join(root, 'cache'), source = join(root, 'source')
  await mkdir(join(source, 'worker'), { recursive: true }); await mkdir(bundled)
  await writeFile(join(source, 'manifest.json'), JSON.stringify(base))
  await writeFile(join(source, 'worker', 'index.mjs'), 'process.stdout.write("null")')
  const registry = new PluginPackageRegistry(bundled, installed, cache)
  await registry.refresh(); await registry.installFromDirectory(source)
  const selected = registry.runtimeExecutable('native-renderer', 'renderer', 'win32', 'x64')
  assert.equal(selected.entry, 'renderer.exe')
  assert.match(selected.cachePath, /native-renderer[/\\]1\.0\.0[/\\]executables[/\\]renderer[/\\]win32-x64[/\\]renderer\.exe$/)
  assert.throws(() => registry.runtimeExecutable('native-renderer', 'renderer', 'linux', 'x64'), /does not support linux-x64/)
})

test('package inspection reports the one supported Shun manifest location', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-manifest-')), bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await mkdir(bundled)
  await mkdir(source)
  const registry = new PluginPackageRegistry(bundled, installed)
  await assert.rejects(registry.inspectDirectory(source), /package root must contain manifest\.json/i)
  await writeFile(join(source, 'manifest.json'), '{invalid')
  await assert.rejects(registry.inspectDirectory(source), /manifest\.json must contain valid JSON/i)
})

test('runtime assets install without an integrity gate while keeping bounded download metadata', async () => {
  const base = {
    schemaVersion: 1, id: 'layered-preview', name: 'Layered Preview', description: 'Uses a cached runtime layer.',
    version: '1.0.0', publisher: 'Test',
    runtime: { workspace: 'required', assets: [{ id: 'engine-data', path: 'engine/data.tar.gz', bytes: 42, url: 'https://example.com/data.tar.gz' }] },
  }
  const manifest = validatePluginPackage(base)
  assert.deepEqual(manifest.runtime?.assets, base.runtime.assets)
  assert.deepEqual(validatePluginPackage({ ...base, runtime: { ...base.runtime, assets: [{ ...base.runtime.assets[0], sha256: 'stale metadata' }] } }).runtime?.assets?.[0]?.sha256, 'stale metadata')
  assert.throws(() => validatePluginPackage({ ...base, runtime: { ...base.runtime, assets: [{ ...base.runtime.assets[0], url: 'http://example.com/data' }] } }), /credential-free HTTPS/)
})

test('runtime asset URLs resolve to a versioned cache and a sibling development layer', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-layered-package-'))
  const bundled = join(root, 'bundled'), installed = join(root, 'installed'), cache = join(root, 'cache'), source = join(root, 'source')
  await mkdir(bundled)
  await mkdir(source)
  await writeFile(join(source, 'manifest.json'), JSON.stringify({
    schemaVersion: 1, id: 'layered-preview', name: 'Layered Preview', description: 'Uses a cached runtime layer.', version: '1.0.0', publisher: 'Test',
    runtime: { workspace: 'required', assets: [{ id: 'engine-data', path: 'engine/data.tar.gz', bytes: 42 }] },
  }))
  const registry = new PluginPackageRegistry(bundled, installed, cache)
  await registry.refresh()
  await registry.installFromDirectory(source)
  const asset = registry.runtimeAsset('layered-preview', '/__runtime__/engine/data.tar.gz')
  assert.equal(asset.cachePath, join(cache, 'layered-preview', '1.0.0', 'engine/data.tar.gz'))
  assert.equal(asset.developmentPath, join(`${source}.runtime-assets`, 'engine/data.tar.gz'))
  assert.throws(() => registry.runtimeAsset('layered-preview', '/__runtime__/missing.bin'), /Unknown plugin runtime asset/)
})

test('installed packages cannot shadow reserved bundled package ids', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-reserved-')), bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await makePackage(join(bundled, 'example-plugin'))
  await makePackage(source, '9.0.0')
  const registry = new PluginPackageRegistry(bundled, installed)
  await registry.refresh()
  await assert.rejects(registry.installFromDirectory(source), /reserved by a built-in package/)
  assert.equal(registry.manifest('example-plugin')?.version, '0.1.0')
})

/** A minimal package whose manifest is exactly what the test needs. */
async function writeTieredPackage(root: string, manifest: Record<string, unknown> & { id: string }) {
  await mkdir(join(root, 'ui'), { recursive: true })
  await writeFile(join(root, 'manifest.json'), JSON.stringify({
    schemaVersion: 1,
    name: manifest.id,
    description: `A ${manifest.id} package.`,
    version: '0.1.0',
    publisher: 'Test',
    permissions: [{ id: 'workspace.read', reason: 'Read workspace files.' }],
    contributes: { views: [{ id: `${manifest.id}.main`, title: manifest.id, location: 'workspace.right', entry: 'ui/index.html' }] },
    ...manifest,
  }))
  await writeFile(join(root, 'ui', 'index.html'), '<!doctype html><meta charset="utf-8">')
}

test('bundled packages declare their tier and the required tier is the default install set', async () => {
  const installed = await mkdtemp(join(tmpdir(), 'shun-plugin-tier-'))
  const registry = new PluginPackageRegistry(new URL('../../resources/plugins/', import.meta.url).pathname, installed, undefined, '0.1.34')
  await registry.refresh()
  const ids = registry.manifests().map(item => item.id).sort()
  assert.deepEqual(ids, ['browser-preview', 'file-manager', 'git-workbench', 'presentations', 'sites', 'terminal'])
  assert.deepEqual(registry.manifests().filter(item => item.distribution === 'required').map(item => item.id).sort(), ids)
  const initial: Pick<Settings, 'plugins'> & { pluginDefaultsVersion: number } = { plugins: [], pluginDefaultsVersion: 0 }
  const required = registry.manifests().filter(item => item.distribution === 'required')
    .map(item => ({ id: item.id, permissions: item.permissions?.map(permission => permission.id) }))
  const defaults = installMissingBundledPlugins(applyDefaultPluginInstallations(initial), required).plugins.map(item => item.id).sort()
  assert.deepEqual(ids, defaults)
})

test('an optional bundled package asks for consent while a required one stays implicitly granted', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-consent-')), bundled = join(root, 'bundled'), installed = join(root, 'installed')
  await writeTieredPackage(join(bundled, 'always-on'), { id: 'always-on', distribution: 'required' })
  await writeTieredPackage(join(bundled, 'opt-in'), { id: 'opt-in', distribution: 'optional' })
  const registry = new PluginPackageRegistry(bundled, installed, undefined, '0.1.34')
  await registry.refresh()
  assert.equal(registry.manifest('always-on')?.distribution, 'required')
  const withoutConsent = { plugins: [{ id: 'always-on', enabled: true }, { id: 'opt-in', enabled: true }] }
  assert.deepEqual(registry.views(withoutConsent).map(view => view.pluginId), ['always-on'])
  const consented = { plugins: [{ id: 'always-on', enabled: true }, { id: 'opt-in', enabled: true, permissions: ['workspace.read'] }] }
  assert.deepEqual(registry.views(consented).map(view => view.pluginId).sort(), ['always-on', 'opt-in'])
  // Older installations persist an empty or partial grant list. Required
  // packages still receive their implicit grants; opt-in packages do not.
  const stale = { plugins: [{ id: 'always-on', enabled: true, permissions: [] }, { id: 'opt-in', enabled: true, permissions: [] }] }
  assert.deepEqual(registry.views(stale).map(view => view.pluginId), ['always-on'])
  const contribution = registry.openView(stale, 'always-on', 'always-on.main', '/workspace', 'task', '/workspace')
  assert.equal(registry.authorizeView('always-on', 'always-on.main', contribution.accessToken, 'workspace.read', '/workspace', 'task').id, 'always-on')
  assert.deepEqual(registry.views({ plugins: [{ id: 'always-on', enabled: false, permissions: [] }] }), [])
  await writeTieredPackage(join(bundled, 'always-on'), { id: 'always-on', distribution: 'required', permissions: [{ id: 'workspace.reveal', reason: 'Reveal workspace files.' }] })
  await registry.refresh()
  const reloaded = registry.openView(stale, 'always-on', 'always-on.main', '/workspace', 'task', '/workspace')
  assert.equal(registry.authorizeView('always-on', 'always-on.main', reloaded.accessToken, 'workspace.reveal', '/workspace', 'task').id, 'always-on')
})

test('a bundled package without a declared tier is treated as required', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-implicit-tier-')), bundled = join(root, 'bundled'), installed = join(root, 'installed')
  await writeTieredPackage(join(bundled, 'implicit'), { id: 'implicit' })
  const registry = new PluginPackageRegistry(bundled, installed, undefined, '0.1.34')
  await registry.refresh()
  assert.equal(registry.manifest('implicit')?.distribution, 'required')
})

test('engine ranges gate bundled and installed packages against the running build', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-engines-')), bundled = join(root, 'bundled'), installed = join(root, 'installed')
  await writeTieredPackage(join(bundled, 'future-plugin'), { id: 'future-plugin', engines: { shun: '>=0.2.0' } })
  await writeTieredPackage(join(bundled, 'current-plugin'), { id: 'current-plugin', engines: { shun: '>=0.1.0' } })
  const registry = new PluginPackageRegistry(bundled, installed, undefined, '0.1.34')
  await registry.refresh()
  assert.equal(registry.manifest('future-plugin'), undefined)
  assert.equal(registry.manifest('current-plugin')?.id, 'current-plugin')

  const source = join(root, 'source')
  await writeTieredPackage(source, { id: 'from-elsewhere', engines: { shun: '^0.9.0' } })
  await assert.rejects(registry.installFromDirectory(source), /requires Shun \^0.9.0, but this build is 0.1.34/)
  await writeFile(join(source, 'manifest.json'), (await readFile(join(source, 'manifest.json'), 'utf8')).replace('^0.9.0', '^0.1.0'))
  assert.equal((await registry.installFromDirectory(source)).id, 'from-elsewhere')
})

test('a downloaded package cannot claim a distribution tier or unusable store metadata', () => {
  const base = {
    schemaVersion: 1, id: 'claimant', name: 'Claimant', description: 'Claims a tier.', version: '1.0.0', publisher: 'Test',
    permissions: [], contributes: { views: [{ id: 'claimant.main', title: 'Claimant', location: 'workspace.right', entry: 'ui/index.html' }] },
  }
  assert.throws(() => validatePluginPackage({ ...base, distribution: 'required' }, 'installed'), /Only built-in plugin packages may declare a distribution tier/)
  assert.equal(validatePluginPackage({ ...base, distribution: 'optional' }, 'builtin').distribution, 'optional')
  assert.equal(validatePluginPackage(base, 'builtin').distribution, 'required')
  assert.throws(() => validatePluginPackage({ ...base, distribution: 'flagship' }, 'builtin'), /Unsupported plugin distribution/)
  assert.deepEqual(validatePluginPackage({ ...base, engines: { shun: '>=1.0.0' }, license: 'Apache-2.0', homepage: 'https://example.com/plugin', repository: 'https://github.com/example/plugin', keywords: ['git', 'review'] }).keywords, ['git', 'review'])
  assert.throws(() => validatePluginPackage({ ...base, engines: { shun: '>=1' } }), /full versions/)
  assert.throws(() => validatePluginPackage({ ...base, license: 'not a license' }), /SPDX identifier/)
  assert.throws(() => validatePluginPackage({ ...base, homepage: 'http://example.com/plugin' }), /credential-free HTTPS/)
  assert.throws(() => validatePluginPackage({ ...base, repository: 'https://user:pass@example.com/plugin' }), /credential-free HTTPS/)
  assert.throws(() => validatePluginPackage({ ...base, keywords: ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i'] }), /at most 8 entries/)
  assert.throws(() => validatePluginPackage({ ...base, keywords: ['Git', 'git'] }), /must be unique/)
})

test('installing records provenance beside the bytes and the digest tracks content', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-provenance-')), bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await mkdir(bundled)
  await makePackage(source)
  const registry = new PluginPackageRegistry(bundled, installed, undefined, '0.1.34')
  await registry.refresh()
  await registry.installFromDirectory(source)
  const digest = await pluginPackageDigest(source)
  const record = registry.installation('example-plugin')
  assert.ok(record)
  assert.match(record.sha256, /^[0-9a-f]{64}$/)
  assert.equal(record.sha256, digest.sha256)
  assert.equal(record.version, '0.1.0')
  assert.equal(record.source, 'directory')
  assert.equal(record.files, 3)
  assert.ok(record.bytes > 0 && record.installedAt > 0)

  const reopened = new PluginPackageRegistry(bundled, installed, undefined, '0.1.34')
  await reopened.refresh()
  const persisted = reopened.installation('example-plugin')
  assert.ok(persisted)
  assert.equal(persisted.sha256, digest.sha256)
  assert.equal(persisted.source, 'directory')
  assert.equal(reopened.installation('missing-plugin'), undefined)

  await writeFile(join(source, 'ui', 'index.html'), '<!doctype html><p>changed</p>')
  assert.notEqual((await pluginPackageDigest(source)).sha256, digest.sha256)
  await registry.installFromDirectory(source, 'marketplace')
  const replaced = registry.installation('example-plugin')
  assert.ok(replaced)
  assert.equal(replaced.source, 'marketplace')
  assert.notEqual(replaced.sha256, digest.sha256)

  await registry.remove('example-plugin')
  assert.equal(registry.installation('example-plugin'), undefined)
})

test('registry authorship survives refresh and rollback without trusting a local package publisher', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-authorship-'))
  const bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await mkdir(bundled)
  await makePackage(source)
  const registry = new PluginPackageRegistry(bundled, installed)
  await registry.installFromDirectory(source, 'marketplace', { publisher: 'shun', official: true })
  await registry.refresh()
  assert.equal(registry.installation('example-plugin')?.official, true)
  assert.equal(registry.installation('example-plugin')?.publisher, 'shun')
  assert.equal(registry.states({ plugins: [{ id: 'example-plugin' }] })[0].reloadable, undefined)
  await registry.installFromDirectory(source, 'directory', { publisher: 'forged', official: true })
  assert.equal(registry.installation('example-plugin')?.official, undefined)
  await registry.restorePrevious('example-plugin')
  assert.equal(registry.installation('example-plugin')?.official, true)
  assert.equal(registry.installation('example-plugin')?.publisher, 'shun')
})

test('an archive installs through the same atomic path and records marketplace provenance', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-plugin-archive-install-'))
  const bundled = join(root, 'bundled'), installed = join(root, 'installed'), source = join(root, 'source')
  await mkdir(bundled)
  await makePackage(source, '0.3.0')
  const archive = await createPluginArchive(source)
  const staged = await stagePluginArchive(archive.bytes, { sha256: archive.sha256, contentSha256: archive.contentSha256 })
  const registry = new PluginPackageRegistry(bundled, installed, undefined, '0.1.34')
  await registry.refresh()
  try {
    const manifest = await registry.installFromDirectory(staged.root, 'marketplace')
    assert.equal(manifest.id, 'example-plugin')
    assert.equal(manifest.version, '0.3.0')
    const record = registry.installation('example-plugin')
    assert.ok(record)
    assert.equal(record.source, 'marketplace')
    assert.equal(record.version, '0.3.0')
    assert.equal(record.sha256, archive.contentSha256)
    // What is on disk is byte for byte the package that was packed.
    assert.equal((await pluginPackageDigest(join(installed, 'example-plugin'))).sha256, archive.contentSha256)
    assert.deepEqual(registry.states({ plugins: [{ id: 'example-plugin' }] })[0].provenance, record)
  } finally {
    await staged.cleanup()
  }
  await assert.rejects(readdir(staged.root), /ENOENT/)
})

test('permission grants survive a transport that does not preserve an array', () => {
  // An install arrives with grants as text, and reading that text as an array turns
  // "workspace.read" into fourteen characters, which then fails as an undeclared
  // permission and blocks the install with an error that names the wrong cause.
  assert.deepEqual(normalizePermissionGrants(['workspace.read']), ['workspace.read'])
  assert.deepEqual(normalizePermissionGrants('["workspace.read"]'), ['workspace.read'])
  assert.deepEqual(normalizePermissionGrants('[]'), [])
  assert.deepEqual(normalizePermissionGrants('workspace.read'), ['workspace.read'])
  assert.deepEqual(normalizePermissionGrants('workspace.read, workspace.git.read'), ['workspace.read', 'workspace.git.read'])
  assert.deepEqual(normalizePermissionGrants('["workspace.read","workspace.read"]'), ['workspace.read'])
  assert.deepEqual(normalizePermissionGrants(undefined), [])
  assert.deepEqual(normalizePermissionGrants(['', null, 'workspace.reveal']), ['workspace.reveal'])
})


test('default plugin configuration works in a standalone task and keeps task authorization', async () => {
  const root = await mkdtemp(join(tmpdir(), 'shun-standalone-plugin-'))
  const source = join(root, 'source'), taskRoot = join(root, 'task')
  await makePackage(source)
  await mkdir(taskRoot)
  const path = join(source, 'manifest.json')
  const manifest = JSON.parse(await readFile(path, 'utf8'))
  manifest.permissions = [{ id: 'workspace.process', reason: 'Connect account.' }]
  manifest.contributes.views[0].purpose = 'configuration'
  manifest.contributes.workers = [{ id: 'connection', entry: 'worker.mjs', timeoutMs: 2000 }]
  await writeFile(path, JSON.stringify(manifest))
  await writeFile(join(source, 'worker.mjs'), 'process.stdout.write(JSON.stringify({connected:true,cwd:process.cwd()}))')
  const registry = new PluginPackageRegistry(join(root, 'bundled'), join(root, 'installed'))
  await registry.refresh()
  await registry.installFromDirectory(source)
  const settings = { plugins: [{ id: 'example-plugin', enabled: true, permissions: ['workspace.process'] }] }
  const view = registry.openView(settings, 'example-plugin', 'example.main', '', 'standalone', taskRoot)
  assert.equal(view.workspace, 'optional')
  assert.equal(view.purpose, 'configuration')
  registry.authorizeView('example-plugin', 'example.main', view.accessToken, 'workspace.process', '', 'standalone')
  assert.throws(() => registry.authorizeView('example-plugin', 'example.main', view.accessToken, 'workspace.process', '', 'another'), /another task/)
  const worker = registry.worker('example-plugin', 'connection')
  const result = await runPluginWorker({ entry: worker.entry, workspace: taskRoot, input: {}, timeoutMs: worker.timeoutMs })
  assert.equal((result.value as any).connected, true)
  assert.equal((result.value as any).cwd, taskRoot.replace(/^\/var\//, '/private/var/'))
})
