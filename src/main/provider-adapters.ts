import type { Provider as ModelProvider } from '@earendil-works/pi-ai'
import type { Provider, Settings } from '../shared.ts'

type Adapter = (provider: Provider, settings: Settings) => ModelProvider | Promise<ModelProvider>
const adapters = new Map<string, Adapter>()
/** Product authentication adapters register at the existing provider boundary. */
export function registerProviderAdapter(authMode: string, adapter: Adapter) { adapters.set(authMode, adapter) }
export function configuredProviderAdapter(provider: Provider | undefined, settings: Settings) {
  if (!provider?.authMode) return undefined
  const adapter = adapters.get(provider.authMode)
  if (!adapter) throw Error('This model connection is unavailable here. Open it in Shun Desktop.')
  return adapter(provider, settings)
}
