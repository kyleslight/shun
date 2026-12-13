import { realpath } from 'node:fs/promises'
import { join, dirname } from 'node:path'
import { gitWorkbenchDiff, repositorySnapshot } from '../../src/main/repository.ts'
import { workspaceReviewOverview, workspaceReviewDiff } from '../../src/main/workspace-review.ts'
import { listWorkspaceDirectory } from '../../src/main/workspace-files.ts'
import { packages, registry } from './packages.mjs'

export async function workspaceInfo(task, stateFile, op, target) {
  const {workspace, id} = task
  if (!workspace) return {}
  const settings = await packages()
  const views = registry.views(settings)
  const enabled = name => views.some(v => v.viewId === name)
  const files = enabled('file-manager.browser'), review = enabled('git-workbench.history')
  const tools = {files,review,terminal:enabled('terminal.main')}
  if (op==='workspace' && !review) return tools
  const browse = op==='browse'
  const plugin = browse ? 'file-manager' : 'git-workbench'
  const viewId = browse ? 'file-manager.browser' : 'git-workbench.history'
  const root = await realpath(workspace)
  const view = registry.openView(settings,plugin,viewId,workspace,id,root)
  try {
    registry.authorizeView(plugin,viewId,view.accessToken,browse?'workspace.read':'workspace.git.read',view.boundWorkspace,view.boundTaskId)
    if (browse) {
      registry.authorizeView(plugin,viewId,view.accessToken,'workspace.reveal',view.boundWorkspace,view.boundTaskId)
      return await listWorkspaceDirectory(root,target)
    }
    const repo = await repositorySnapshot(root)
    const store = stateFile && join(dirname(stateFile),'workspace-baselines')
    if (op==='patch') {
      if (repo) return await gitWorkbenchDiff(root,{working:true,path:target})
      if (store) return await workspaceReviewDiff(root,id,store,target)
      throw Error('No baseline')
    }
    const info = {...tools,head:repo?.head,ahead:repo?.ahead,behind:repo?.behind}
    if (repo) info.count=repo.files.length
    if (op==='workspace') return info
    const changes = repo || (store && await workspaceReviewOverview(root,id,store))
    if (!changes) throw Error('No workspace')
    return {...info,count:changes.files.length,changes:changes.files.map(f=>({
      path:f.path,status:f.status || (f.untracked?'A':f.conflicted?'!':(f.index+f.worktree).replaceAll('.','').trim())
    }))}
  } finally {
    registry.closeView(view.accessToken)
  }
}
