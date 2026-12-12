import type { Settings, Task } from './shared.ts'

/** Resolve a task model and its connection together, including older tasks that
 * stored only a model ID. Never send a model to an unrelated active provider. */
export function selectModelSettings(configured: Settings, task: Pick<Task, 'workspace' | 'model'>): Settings {
  const modelId = task.model || configured.model
  if (!modelId) throw Error('No model is configured for this task.')
  const active = configured.providers.find(item => item.id === configured.providerId) || configured.providers[0]
  const candidates = configured.providers.filter(item => item.models?.some(model => model.id === modelId))
  const provider = candidates.find(item => item.id === active?.id) || (candidates.length === 1 ? candidates[0] : undefined)
    || (!candidates.length && modelId === configured.model && !active?.models?.length ? active : undefined)
  if (!provider) throw Error(candidates.length > 1
    ? 'This task model has multiple provider connections. Select its provider before continuing.'
    : 'The provider for this task model is unavailable. Select a configured model before continuing.')
  const model = provider.models?.find(item => item.id === modelId)
  return { ...configured, providerId: provider.id, endpoint: provider.endpoint, apiKey: provider.apiKey,
    workspace: task.workspace, model: modelId,
    contextWindow: model?.contextWindow || provider.contextWindow || configured.contextWindow,
    maxTokens: model?.maxOutputTokens || configured.maxTokens }
}

/** All conversations use the current shared model. Legacy task overrides are ignored. */
export function taskModelSettings(configured: Settings, task: Pick<Task, 'workspace' | 'model'>): Settings {
  return selectModelSettings(configured, { workspace: task.workspace })
}
