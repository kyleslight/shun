import { taskModelSettings } from './task-model-settings.ts'
import { compactProviderModelMenu, type Provider, type ProviderModel, type Settings, type Task, type Turn, type ToolEvent } from './shared.ts'
import { contextTokens, type ContextUsage } from './shared.ts'

export function contextMeterValues(value: ContextUsage | undefined, modelWindow: number, maxOutputTokens: number) {
  const configuredOutput = Math.min(
      Math.max(1, maxOutputTokens),
      modelWindow / 2,
    ),
    initialBudgetTokens = Math.max(
      2_000,
      modelWindow - configuredOutput - 4_096,
    ),
    used = value ? contextTokens(value) : 0,
    budget = value?.budgetTokens ||
      (value ? Math.ceil(value.budgetCharacters / 2.5) : initialBudgetTokens),
    percent = Math.min(100, Math.round((used / Math.max(1, budget)) * 100));
  return { used, budget, percent, remaining: Math.max(0, budget - used) };
}

const bareUrlCjkBoundary =
  /(https?:\/\/[^\s<>"'`、，。；：！？（）【】《》「」『』〈〉]+)(?=[、，。；：！？（）【】《》「」『』〈〉])/g;

function separateBareUrlBoundaries(line: string) {
  // Marked otherwise consumes CJK punctuation and the following URL as one
  // autolink. The zero-width HTML boundary gives it an explicit URL endpoint
  // without adding visible spacing before the punctuation.
  return line
    .split(/(`+[^`]*`+)/g)
    .map((part, index) =>
      index % 2 ? part : part.replace(bareUrlCjkBoundary, "$1<wbr>"),
    )
    .join("");
}

export function normalizeMarkdown(text: string) {
  let fenced = false;
  const normalized = text
    .split("\n")
    .map((line) => {
      if (/^\s*```/.test(line)) {
        fenced = !fenced;
        return line;
      }
      return fenced ? line : separateBareUrlBoundaries(line);
    })
    .join("\n");
  return fenced ? `${normalized}\n\`\`\`` : normalized;
}

export function compactCount(value: number) {
  return value >= 1_000_000
    ? `${(value / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`
    : value >= 1000
    ? `${(value / 1000).toFixed(1).replace(/\.0$/, "")}K`
    : String(value);
}

export function normalizeProviderModels(provider: Provider, fallbackWindow: number): ProviderModel[] {
  const raw = Array.isArray(provider.models) ? (provider.models as unknown[]) : [];
  return raw
    .map((item): ProviderModel | null =>
      typeof item === "string"
        ? { id: item, contextWindow: provider.contextWindow || fallbackWindow, maxOutputTokens: 8192 }
        : item && typeof item === "object" && "id" in item
          ? {
              id: String((item as ProviderModel).id),
              name: (item as ProviderModel).name,
              family: (item as ProviderModel).family,
              releaseDate: (item as ProviderModel).releaseDate,
              lastUpdated: (item as ProviderModel).lastUpdated,
              contextWindow: Number((item as ProviderModel).contextWindow) || provider.contextWindow || fallbackWindow,
              maxOutputTokens: Number((item as ProviderModel).maxOutputTokens) || 8192,
              vision: (item as ProviderModel).vision,
              reasoning: (item as ProviderModel).reasoning,
              toolCall: (item as ProviderModel).toolCall,
              requestPriorityParameter: (item as ProviderModel).requestPriorityParameter === 'priority' ? 'priority' : undefined,
              toolSchemaPlacement: (item as ProviderModel).toolSchemaPlacement === 'message' ? 'message' : undefined,
              featured: (item as ProviderModel).featured,
              status: (item as ProviderModel).status,
              enabled: (item as ProviderModel).enabled,
            }
          : null,
    )
    .filter((item): item is ProviderModel => Boolean(item?.id));
}

export function conversationModels(settings: Settings, task?: Pick<Task, 'workspace' | 'model'> | null, models: string[] = []) {
  const provider = (() => {
      try {
        const resolved = taskModelSettings(settings, task || { workspace: settings.workspace });
        return settings.providers.find(item => item.id === resolved.providerId);
      } catch {
        return settings.providers.find(item => item.id === settings.providerId) || settings.providers[0];
      }
    })(),
    providerModels = provider ? normalizeProviderModels(provider, settings.contextWindow) : [],
    selectedTaskModelId = settings.model,
    selectedModelDefinition = providerModels.find(model => model.id === selectedTaskModelId),
    selectedModelId = selectedTaskModelId,
    composerModels = compactProviderModelMenu(providerModels.length ? providerModels : models.map((id) => ({ id, contextWindow: settings.contextWindow, maxOutputTokens: settings.maxTokens })), selectedModelId, provider?.kind === "cloud");
  return { provider, providerModels, selectedModelDefinition, selectedModelId, composerModels };
}

export function turnTools(turn: Turn) {
  // A tool list is read several times per redraw of one turn. When a turn carries its tools
  // in its timeline the reading is a new array each time, which would make every row below
  // it look changed; the turn itself is only replaced when it changes, so one reading per
  // turn is enough.
  if (turn.tools?.length) return turn.tools;
  const remembered = turnToolLists.get(turn);
  if (remembered) return remembered;
  const tools = turn.timeline?.length
    ? (turn.timeline || []).flatMap((entry) => entry.type === "tool" ? [entry.tool] : [])
    : [];
  turnToolLists.set(turn, tools);
  return tools;
}
const turnToolLists = new WeakMap<Turn, ToolEvent[]>()
