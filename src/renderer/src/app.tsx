import { taskModelSettings, selectModelSettings } from '../../task-model-settings';
import { SubscriptionLogin } from './subscription-login';
import { mergeAssistantTask } from './assistant-task-merge';
import { TaskEventRecovery } from '../../task-event-recovery';
const taskEventRecovery = new TaskEventRecovery((id, after) => window.shun.taskEvents(id, after), id => window.shun.taskEventSequence(id));
import { AssistantPanel } from './assistant-panel';
import { AssistantMark } from './assistant-mark';
import { HostConversations, mergeHostConversations } from './host-conversations';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import { isComposingEnter } from "./ime";
import { mergeSubscriptionCatalog, mergeProviderSettings, providerSettings, type ProviderSettings } from '../../provider-settings';
import { conversationImages } from "./attachment-gallery";
import { TaskActions } from "./task-actions";
import { pluginOrigin, pluginOriginLabel } from "../../plugin-origin";
import { Fragment } from "preact";
import { createPortal, memo } from "preact/compat";
import DOMPurify from "dompurify";
import { markdownAllowedUri } from "./markdown-links";
import hljs from "highlight.js/lib/common";
import { Marked } from "marked";
import { markedHighlight } from "marked-highlight";
import QRCode from "qrcode";
import { markedMathExtension } from "./math-markdown";
import {
  Archive,
  ArchiveRestore,
  ArrowLeft,
  ArrowUp,
  Blocks,
  Check,
  Cable,
  ChevronDown,
  ChevronUp,
  Clock,
  Cloud,
  Copy,
  Cpu,
  Download,
  Eye,
  ExternalLink,
  FileDiff,
  FileArchive,
  FileImage,
  FilePenLine,
  FileSpreadsheet,
  FileText,
  Files,
  Folder,
  FolderOpen,
  Gamepad2,
  GitBranch,
  Globe,
  KeyRound,
  Languages,
  Link,
  ListRestart,
  LoaderCircle,
  Mail,
  MessageCircle,
  Monitor,
  MonitorDot,
  MoreHorizontal,
  NotebookText,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightOpen,
  Paperclip,
  Palette,
  Play,
  Presentation,
  Plus,
  Puzzle,
  RotateCcw,
  Search,
  Server,
  Settings as SettingsIcon,
  SlidersHorizontal,
  Square,
  SquareTerminal,
  Smartphone,
  TriangleAlert,
  Trash2,
  Unlink,
  Upload,
  X,
} from "lucide-preact";
import { accentColor, accentOptions } from "./accent";
import type {
  AgentEvent,
  AgentRunState,
  AttachmentPreview,
  AttachmentPreviewWithOrigin,
  AttachmentRef,
  BackgroundEvent,
  BackgroundOutputChunk,
  BackgroundTask,
  ContextUsage,
  Provider,
  ProviderApi,
  ProviderCatalog,
  ProviderCatalogEntry,
  ProviderModel,
  PluginState,
  PluginConnectionState,
  PluginViewContribution,
  PluginViewDescriptor,
  PluginViewLaunchSource,
  PluginViewRequest,
  FanoutProgress,
  RepositorySnapshot,
  LocalSchedule,
  LocalScheduleEvent,
  LocalScheduleInput,
  LocalSchedulePatch,
  RemotePairingResult,
  RemoteBridgeRequest,
  RemoteDesktopConnectionEvent,
  RemoteDesktopEventBatch,
  RemoteDesktopState,
  SavedState,
  Settings,
  SkillDocument,
  SkillState,
  Task,
  TaskEventEnvelope,
  ToolEvent,
  Turn,
  WorkspaceDirectoryListing,
  WorkspaceFileEntry,
  UpdateState,
} from "../../shared";
import { parseMarketplaceDeepLink, type MarketplaceBlock, type MarketplaceSummary } from "../../marketplace";
import type { PluginProvenance, PublisherChallenge, PublisherIdentity } from "../../shared";

import { applyDefaultPluginInstallations, compactCloudProviderDeployments, compactProviderModelMenu, compactResumeToolOutput, contextAfterCompaction, contextTokens, decisionRouteForEndpoint, decisionRouteForId, decisionRouteOrder, decisionRoutes, externalLinkUrl, gitWorkbenchPermissions, hasContinuationState, hasTaskContent, hasTaskMessages, isSoftNotFoundSource, isTaskWorkspaceLocked, keepCurrentDraft, latestProviderFailure, latestUnsentTask, nextTaskWorkspace, normalizeProviderConnection, pluginDefaultsVersion, providerModelMatches, workspaceLabel } from "../../shared";
import { applyRequestedTaskTurn, applyAgentRunState, applyTurnCompaction, compactActivityTarget, compactShellActivity, completedMermaidBlockCount, feedFollowsDockGrowth, feedIsNearEnd, feedScrollModeAfterScroll, finishTaskRun, latestActivityDetail, nextRunnablePrompt, nextStreamingText, normalizeRestoredTurn, runningTurnAnchorId, settleTurnCompaction, streamedFeedIsCaughtUp, streamedFeedScrollTop, summarizedFailureCount, taskHasActiveBackground, taskRunIsActive, toolChangesSkillCatalog, trailingTurnCompaction, turnAwaitsModelOutput, turnIsCompacting, upsertContext, verificationActivityResult, visibleWorkspaceChangeCount, type FeedScrollMode } from './task-runtime';
import { isShellTool, productToolOutputForDisplay, productToolPresentation, shellCommand, webSearchQuery, webReadUrl } from '../../tool-presentation';
import { remoteDiff, remoteRepository, remoteTaskEvent, remoteTaskHistory, remoteTaskImages, remoteTaskList, remoteTaskSnapshot, remoteToolRecord } from '../../remote-projection';
import { remoteProviders, saveRemoteProvider, selectRemoteProvider } from '../../remote-provider';
import logo from "./assets/shun-logo.png";
import { PluginViewHost } from './plugin-view-host';
import { TerminalPanel } from './terminal-panel';
import { RemoteTerminalPanel } from './remote-terminal-panel';
import { parsePluginViewRecents, pluginRailViewsForWorkspace, pluginViewKey, prunePluginViewRecents, rememberPluginView, type PluginViewRecents } from './plugin-view-recents';
import { sidebarTaskRecency, sortTasksForSidebar } from './sidebar-task-order';
import {
  changeDiffFor, changeKindLabel, remoteRunningTurnId, remoteTaskShim, remoteToolDetail, remoteToolOutput, remoteToolTitle, remoteTurnsAsLocal,
  type RemoteAttachment, type RemoteChangesState, type RemoteConfirmation, type RemoteDiffHunk, type RemoteEvent, type RemoteResource, type RemoteSnapshot,
  type RemoteTimelineEntry, type RemoteTool, type RemoteToolRecord, type RemoteTurn, type RemoteTaskView, type RemoteWorkspaceDirectory,
} from './remote-conversation';
import { useRemoteSession, type RemoteSession } from './remote-session';
import { clearTaskSearchIndex, taskSearchMatches, type TaskSearchSnippet } from './task-search';

declare const __SHUN_VERSION__: string;

const providerLogoUrls = import.meta.glob("./assets/provider-logos/*.svg", {
  eager: true,
  query: "?url",
  import: "default",
}) as Record<string, string>;

function ProviderBrandMark({ id, name, className = "provider-letter", preserveColor = false }: { id: string; name: string; className?: string; preserveColor?: boolean }) {
  const src = providerLogoUrls[`./assets/provider-logos/${id}.svg`];
  return <span class={className}>{src ? preserveColor ? <img class="provider-brand-image" src={src} alt="" /> : <i class="provider-brand-mark" style={`--provider-logo:url("${src}")`} /> : name.slice(0, 1)}</span>;
}

/**
 * Catalog strings carry their own language variants, so a provider name never
 * shows both scripts at once. English mode renders `name`, Chinese mode prefers
 * `nameZh` and falls back to the English name when no translation exists.
 */
function localizedName(value: { name: string; nameZh?: string } | undefined, zh: boolean) {
  return value ? (zh ? value.nameZh || value.name : value.name) : "";
}

function localizedLabel(value: { label: string; labelZh?: string }, zh: boolean) {
  return zh ? value.labelZh || value.label : value.label;
}

/**
 * A configured provider keeps the name it was created with, and the user may
 * rename it. Show the current language only while the stored name is still one
 * the catalog generated, so a rename is never overwritten.
 */
function configuredProviderName(provider: Provider, catalog: ProviderCatalog | null, zh: boolean) {
  const entry = catalog?.providers.find((candidate) =>
    candidate.id === provider.catalogId ||
    candidate.variants?.some((variant) => variant.id === provider.catalogId) ||
    candidate.endpoint === provider.endpoint ||
    candidate.variants?.some((variant) => variant.endpoint === provider.endpoint));
  const match = [entry, ...(entry?.variants || [])].find((candidate) => candidate && (candidate.name === provider.name || candidate.nameZh === provider.name));
  return match ? localizedName(match, zh) : provider.name;
}

function configuredProviderLogoId(provider: Provider) {
  const clue = `${provider.catalogId || ""} ${provider.kind} ${provider.name} ${provider.endpoint}`.toLowerCase(),
    aliases: Array<[RegExp, string]> = [
      [/openrouter/, "openrouter"],
      [/deepseek/, "deepseek"],
      [/volcengine|volces\.com|ark\.cn-beijing/, "volcengine"],
      [/anthropic|claude/, "anthropic"],
      [/google|gemini|generativelanguage/, "google"],
      [/(?:^|\s)xai(?:\s|$)|grok|api\.x\.ai/, "xai"],
      [/zhipu|bigmodel|z\.ai|(?:^|\s)zai(?:-|\s|$)/, "zai"],
      [/moonshot|kimi/, "moonshotai"],
      [/xiaomi|mimo/, "xiaomi"],
      [/minimax/, "minimax"],
      [/(?:^|\s)groq(?:\s|$)|api\.groq/, "groq"],
      [/nvidia|integrate\.api\.nvidia/, "nvidia"],
      [/bedrock/, "amazon-bedrock"],
      [/azure/, "azure"],
      [/ollama/, "ollama"],
      [/lmstudio|lm studio/, "lmstudio"],
      [/llamacpp|llama\.cpp/, "llamacpp"],
      [/(?:^|\s)vllm(?:\s|$)/, "vllm"],
      [/openai|api\.openai\.com/, "openai"],
    ];
  return aliases.find(([pattern]) => pattern.test(clue))?.[1];
}

function ConfiguredProviderMark({ provider }: { provider: Provider }) {
  const id = configuredProviderLogoId(provider);
  return id ? <ProviderBrandMark id={id} name={provider.name} className={`provider-icon ${provider.kind}`} preserveColor={id === "lmstudio"} /> : <span class={`provider-icon ${provider.kind}`}><Server /></span>;
}

function DeferredNumberInput({
  value,
  min,
  max,
  step,
  label,
  onCommit,
}: {
  value: number;
  min: number;
  max?: number;
  step: number;
  label: string;
  onCommit: (value: number) => void;
}) {
  const [draft, setDraft] = useState(String(value)),
    [editing, setEditing] = useState(false);

  useEffect(() => {
    if (!editing) setDraft(String(value));
  }, [value, editing]);

  const commit = (raw: string) => {
    const parsed = Number(raw),
      next = raw.trim() && Number.isFinite(parsed)
        ? Math.min(max ?? Number.POSITIVE_INFINITY, Math.max(min, Math.trunc(parsed)))
        : value;
    setEditing(false);
    setDraft(String(next));
    if (next !== value) onCommit(next);
  };

  return <input
    aria-label={label}
    type="number"
    min={min}
    max={max}
    step={step}
    value={draft}
    onFocus={() => setEditing(true)}
    onInput={(event) => setDraft(event.currentTarget.value)}
    onBlur={(event) => commit(event.currentTarget.value)}
    onKeyDown={(event) => {
      if (event.key === "Enter" && !isComposingEnter(event, 0)) event.currentTarget.blur();
    }}
  />;
}

type DeploymentTestState = { status: "testing" | "success" | "error"; message: string; latencyMs?: number };
type ToastMessage = { id: string; tone: "success" | "error" | "info"; title: string; message?: string };
type ToastInput = Omit<ToastMessage, "id">;

const feedAnchorGap = 35,
  feedStreamRevealGap = 24,
  feedScrollResumeThreshold = 48;

const legacyPresetProviders: Record<string, { name: string; endpoint: string }> = {
  remote: { name: "Qwen Remote", endpoint: "http://100.98.225.63:11434/v1" },
  ollama: { name: "Ollama", endpoint: "http://127.0.0.1:11434/v1" },
  lmstudio: { name: "LM Studio", endpoint: "http://127.0.0.1:1234/v1" },
  vllm: { name: "vLLM", endpoint: "http://127.0.0.1:8000/v1" },
  llamacpp: { name: "llama.cpp", endpoint: "http://127.0.0.1:8080/v1" },
  custom: { name: "Custom", endpoint: "http://127.0.0.1:8000/v1" },
};
const localProviderPresets: Array<{ id: 'ollama' | 'lmstudio' | 'llamacpp' | 'vllm'; name: string; endpoint: string }> = [
  { id: 'ollama', name: 'Ollama', endpoint: 'http://127.0.0.1:11434/v1' },
  { id: 'lmstudio', name: 'LM Studio', endpoint: 'http://127.0.0.1:1234/v1' },
  { id: 'llamacpp', name: 'llama.cpp', endpoint: 'http://127.0.0.1:8080/v1' },
  { id: 'vllm', name: 'vLLM', endpoint: 'http://127.0.0.1:8000/v1' },
];
function isUnusedLegacyPreset(provider: Provider) {
  const preset = legacyPresetProviders[provider.id];
  return Boolean(
    preset &&
    provider.name === preset.name &&
    provider.endpoint === preset.endpoint &&
    !provider.apiKey,
  );
}
const defaults: Settings = {
  endpoint: "",
  apiKey: "",
  providerId: "",
  providers: [],
  mcpServers: [],
  plugins: applyDefaultPluginInstallations({ plugins: [] }).plugins,
  pluginDefaultsVersion,
  skills: [],
  model: "",
  workspace: "",
  temperature: 0.2,
  maxTokens: 8192,
  contextWindow: 32768,
  autoCompact: true,
  executionStrategy: "balanced",
  language: "system",
  theme: "system",
  accent: "blue",
};
const uid = () => crypto.randomUUID(),
  makeTask = (workspace = ""): Task => ({
    id: uid(),
    title: "New task",
    workspace,
    turns: [],
    attachments: [],
    createdAt: Date.now(),
    updatedAt: Date.now(),
  }),
  first = makeTask();

function normalizeProviderModels(provider: Provider, fallbackWindow: number): ProviderModel[] {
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

function resolveUiLanguage(value: Settings["language"]): UiLanguage {
  if (value === "zh-CN") return "zh";
  if (value === "en") return "en";
  return navigator.language.toLowerCase().startsWith("zh") ? "zh" : "en";
}

function resolvedTheme(value: Settings["theme"]) {
  return value === "light" || value === "dark"
    ? value
    : matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
}

function syncMermaidTheme(theme: "light" | "dark", accent: Settings["accent"]) {
  const resolvedAccent = accentColor(accent);
  const colors = theme === "light"
    ? { bg: "#ffffff", fg: "#1e1e1e", line: "#1e1e1e", muted: "#8d8d8d", surface: "transparent", border: "#bbbbbb" }
    : { bg: "#111111", fg: "#ececec", line: "#ececec", muted: "#9f9f9f", surface: "transparent", border: "#7a7a7a" };
  document.querySelectorAll<SVGElement>(".mermaid-view svg,.diagram-modal-stage svg").forEach((svg) => {
    for (const [key, value] of Object.entries({ ...colors, accent: resolvedAccent })) svg.style.setProperty(`--${key}`, value);
    svg.style.background = "var(--bg)";
  });
}
/**
 * Whether a palette row is a Skill rather than a command: this machine's Skills
 * and the other machine's are the same row, because they are the same thing to
 * whoever is choosing one.
 */
function isSkillCommand(command: Pick<SlashCommand, "skill" | "remoteSkill">) {
  return Boolean(command.skill || command.remoteSkill);
}

type SlashCommand = {
  id: string;
  name: string;
  aliases?: string[];
  label: string;
  labelZh: string;
  detail: string;
  detailZh: string;
  icon: any;
  args?: boolean;
  workspace?: boolean;
  conversation?: boolean;
  disabled?: boolean;
  skill?: SkillState;
  /** A Skill the other machine holds, which this message merely names. */
  remoteSkill?: { id: string; name: string; description?: string };
};
/*
 * The same rule the phone applies to the same composer: a controller offers the
 * acts the machine on the other side will carry out — the ones that run against
 * *its* task — and not the ones that open this window's own surfaces. `/plugins`,
 * `/skills` and `/settings` are this Mac's panels; listing them here offered to
 * leave the conversation somebody is reading for a screen about another machine.
 * What cannot be aligned is not shown, because a command that quietly changes
 * which machine you are looking at is worse than an absent one.
 */
/**
 * The icons of the packages behind a list of views, as pictures a controller can draw.
 *
 * A package's icon is a file inside the package, and the scheme that names a
 * package exists only where that package is installed. A controller drawing a rail
 * of another machine's plugins needs the picture, not an address it cannot open —
 * so each icon is read here and handed over as a data URL. A manifest's icon does
 * not change while the app is running, so it is read once.
 */
const pluginIconCache = new Map<string, string | null>()
const PLUGIN_ICON_MAX_BYTES = 128 * 1024

async function pluginIconDataUrls(views: PluginViewDescriptor[]) {
  const icons = new Map<string, string>()
  for (const view of views) {
    if (!view.iconUrl || icons.has(view.pluginId)) continue
    const known = pluginIconCache.get(view.iconUrl)
    if (known !== undefined) {
      if (known) icons.set(view.pluginId, known)
      continue
    }
    try {
      const response = await fetch(view.iconUrl), blob = await response.blob()
      if (!response.ok || !blob.size || blob.size > PLUGIN_ICON_MAX_BYTES) {
        pluginIconCache.set(view.iconUrl, null)
        continue
      }
      const data = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader()
        reader.onload = () => resolve(String(reader.result || ''))
        reader.onerror = () => reject(reader.error)
        reader.readAsDataURL(blob)
      })
      if (!data.startsWith('data:image/')) {
        pluginIconCache.set(view.iconUrl, null)
        continue
      }
      pluginIconCache.set(view.iconUrl, data)
      icons.set(view.pluginId, data)
    } catch { pluginIconCache.set(view.iconUrl, null) }
  }
  return icons
}

/**
 * Whether a picture a package named can be drawn here.
 *
 * An address under the package scheme names a file on the machine that holds the
 * package, and this window is not that machine: a controller that drew it showed
 * a broken picture where the plugin's own mark belongs. What cannot be drawn is not
 * passed on, so the surface falls back to its own glyph instead.
 */
function drawablePluginIcon(url: unknown) {
  const value = typeof url === 'string' ? url.trim() : ''
  return /^(data:image\/|https?:\/\/)/i.test(value) ? value : undefined
}

const remoteCommands = new Set(["new", "archive", "compact", "review", "status", "files"]);

const commands: SlashCommand[] = [
  { id: "archive", name: "/archive", label: "Archive", labelZh: "归档任务", detail: "Archive the current task", detailZh: "归档当前任务", icon: Archive, conversation: true },
  { id: "review", name: "/review", label: "Review changes", labelZh: "审查变更", detail: "Review current workspace changes", detailZh: "审查当前工作区变更", icon: FileDiff, workspace: true },
  { id: "compact", name: "/compact", label: "Compact", labelZh: "压缩上下文", detail: "Compact this task's context", detailZh: "压缩当前任务的上下文", icon: ListRestart, conversation: true },
  { id: "model", name: "/model", label: "Model", labelZh: "模型", detail: "Choose the active model", detailZh: "选择当前模型", icon: Cpu },
  { id: "rename", name: "/rename", aliases: ["/name"], label: "Rename", labelZh: "重命名", detail: "Rename the current task", detailZh: "重命名当前任务", icon: FilePenLine, conversation: true },
  { id: "new", name: "/new", label: "New task", labelZh: "新建任务", detail: "Start a new task", detailZh: "开始一个新任务", icon: Plus, conversation: true },
  { id: "files", name: "/files", label: "Other machine's files", labelZh: "那台机器的文件", detail: "Browse the workspace on the other machine", detailZh: "浏览那台机器的工作区", icon: Folder, workspace: true },
  { id: "status", name: "/status", label: "Task status", labelZh: "任务状态", detail: "Show environment, changes, and processes", detailZh: "查看环境、变更和后台程序", icon: SlidersHorizontal, conversation: true },
  { id: "plugins", name: "/plugins", label: "Plugins", labelZh: "插件", detail: "Open installed and available plugins", detailZh: "管理已安装和可用插件", icon: Blocks },
  { id: "skills", name: "/skills", label: "Skills", labelZh: "技能", detail: "Open installed Agent Skills", detailZh: "管理已安装的 Agent Skill", icon: Puzzle },
  { id: "settings", name: "/settings", label: "Settings", labelZh: "设置", detail: "Open Shun settings", detailZh: "打开 Shun 设置", icon: SettingsIcon },
];
const markdown = new Marked(
  markedHighlight({
    emptyLangClass: "hljs",
    langPrefix: "hljs language-",
    highlight(code, lang) {
      const language = lang && hljs.getLanguage(lang) ? lang : "plaintext";
      return hljs.highlight(code, { language }).value;
    },
  }),
  markedMathExtension,
);
let mermaidClient: Promise<typeof import("./mermaid/svg.js")> | undefined;
let excalidrawMermaidClient:
  | Promise<typeof import("./mermaid/excalidraw-flow")>
  | undefined;
type MermaidRenderCacheEntry = {
  svg?: string;
  promise: Promise<string>;
};
const mermaidRenderCache = new Map<string, MermaidRenderCacheEntry>();

function cachedMermaidRender(source: string) {
  const appearance = `${document.documentElement.dataset.theme || "dark"}:${document.documentElement.dataset.accent || "blue"}`;
  const key = `${appearance}\u0000${normalizeMermaid(source)}`;
  const cached = mermaidRenderCache.get(key);
  if (cached) return cached;
  const entry = {} as MermaidRenderCacheEntry;
  entry.promise = renderMermaid(source)
    .then((svg) => {
      entry.svg = DOMPurify.sanitize(svg, {
        USE_PROFILES: { svg: true, svgFilters: true },
      });
      return entry.svg;
    })
    .catch((error) => {
      mermaidRenderCache.delete(key);
      throw error;
    });
  mermaidRenderCache.set(key, entry);
  if (mermaidRenderCache.size > 32) {
    const oldest = mermaidRenderCache.keys().next().value;
    if (oldest) mermaidRenderCache.delete(oldest);
  }
  return entry;
}
type UiLanguage = "zh" | "en";
type ImageViewport = { zoom: number; x: number; y: number };
type ImageFit = { width: number; height: number };
type ImagePan = { pointerId: number; startX: number; startY: number; originX: number; originY: number };
type PairingDialogState = {
  status: "loading" | "ready" | "error";
  pairing?: RemotePairingResult;
  image?: string;
  error?: string;
};

const initialImageViewport: ImageViewport = { zoom: 1, x: 0, y: 0 };
const initialImageFit: ImageFit = { width: 0, height: 0 };
const maxImageZoom = 8;
const sidebarWidthStorageKey = "shun.sidebar-width";
const pluginViewRecentsStorageKey = "shun.plugin-view-recents";
const defaultSidebarWidth = () => innerWidth <= 1000 ? 220 : 264;
const clampSidebarWidth = (width: number) => Math.min(420, Math.max(220, Math.round(width)));

function browserPreviewUrl(value: string) {
  try {
    const url = new URL(value);
    const hostname = url.hostname.toLowerCase();
    if (!(url.protocol === "http:" || url.protocol === "https:") || url.username || url.password) return "";
    if (hostname === "0.0.0.0" || hostname === "[::]") url.hostname = "localhost";
    return url.href;
  } catch { return ""; }
}

function restoredSidebarWidth() {
  try {
    const stored = Number(localStorage.getItem(sidebarWidthStorageKey));
    return Number.isFinite(stored) && stored > 0 ? clampSidebarWidth(stored) : defaultSidebarWidth();
  } catch {
    return defaultSidebarWidth();
  }
}

function restoredPluginViewRecents(): PluginViewRecents {
  try {
    return parsePluginViewRecents(localStorage.getItem(pluginViewRecentsStorageKey));
  } catch {
    return {};
  }
}

export function App() {
  const sharedProviderView = useRef<ProviderSettings | undefined>(undefined);
  const [settings, setSettings] = useState(defaults),
    [tasks, setTasks] = useState<Task[]>([first]),
    [currentId, setCurrentId] = useState(first.id),
    [draftByTask, setDraftByTask] = useState<Record<string, string>>({}),
    [pendingAttachmentsByTask, setPendingAttachmentsByTask] = useState<Record<string, AttachmentRef[]>>({}),
    [selectedSkillByTask, setSelectedSkillByTask] = useState<Record<string, SkillState>>({}),
    [availableSkills, setAvailableSkills] = useState<SkillState[]>([]),
    [skillCatalogRevision, setSkillCatalogRevision] = useState(0),
    [attachmentPreview, setAttachmentPreview] = useState<AttachmentPreviewWithOrigin | null>(null),
    [previewLoading, setPreviewLoading] = useState(false),
    /**
     * What is being opened, known before it has arrived.
     *
     * A picture's viewer is the picture: no name, no size, no zoom readout. The
     * kind is what says so, and it is known from the card that was clicked rather
     * than from the bytes still on their way — otherwise a document's chrome
     * flashed on screen and left again for every image.
     */
    [previewImage, setPreviewImage] = useState(false),
    [imageViewport, setImageViewport] = useState<ImageViewport>(initialImageViewport),
    [imageFit, setImageFit] = useState<ImageFit>(initialImageFit),
    [imagePanning, setImagePanning] = useState(false),
    [attachmentDrag, setAttachmentDrag] = useState(false),
    [runningByTask, setRunningByTask] = useState<Record<string, string>>({}),
    [queued, setQueued] = useState<
      { id: string; taskId: string; text: string; attachments?: AttachmentRef[]; skill?: SkillState }[]
    >([]),
    [backgroundByTask, setBackgroundByTask] = useState<Record<string, BackgroundTask[]>>({}),
    [backgroundOutput, setBackgroundOutput] = useState<Record<string, BackgroundOutputChunk[]>>({}),
    [models, setModels] = useState<string[]>([]),
    [searching, setSearching] = useState(false),
    [query, setQuery] = useState(""),
    [searchIndex, setSearchIndex] = useState(0),
    [showArchived, setShowArchived] = useState(false),
    [itemMenu, setItemMenu] = useState(""),
    [taskMenuDirection, setTaskMenuDirection] = useState<"up" | "down">("up"),
    [taskMenuPosition, setTaskMenuPosition] = useState<{ left: number; top: number } | null>(null),
    [renameTarget, setRenameTarget] = useState<{ id: string; value: string } | null>(null),
    [confirmAction, setConfirmAction] = useState<{
      title: string;
      body: string;
      label: string;
      action: () => void | Promise<void>;
      /** What dismissing the question means, where it means anything at all. */
      cancel?: () => void;
    } | null>(null),
    [showSettings, setShowSettings] = useState(false),
    [pairingDialog, setPairingDialog] = useState<PairingDialogState | null>(null),
    [showPlugins, setShowPlugins] = useState(false),
    [showSchedules, setShowSchedules] = useState(false),
    [showAssistantPanel, setShowAssistantPanel] = useState(false),
    [showRemote, setShowRemote] = useState(false),
    [schedules, setSchedules] = useState<LocalSchedule[]>([]),
    [toasts, setToasts] = useState<ToastMessage[]>([]),
    [appUpdate, setAppUpdate] = useState<UpdateState | null>(null),
    [showEnvironment, setShowEnvironment] = useState(false),
    [repository, setRepository] = useState<RepositorySnapshot | null>(null),
    [workspaceReviews, setWorkspaceReviews] = useState<Record<string, { text: string; count: number }>>({}),
    [unavailableWorkspaces, setUnavailableWorkspaces] = useState<Record<string, true>>({}),
    [relocatingWorkspace, setRelocatingWorkspace] = useState(false),
    [modelMenu, setModelMenu] = useState(false),
    [showOlderModels, setShowOlderModels] = useState(false),
    [projectMenu, setProjectMenu] = useState(false),
    [projectQuery, setProjectQuery] = useState(""),
    [remoteProjectMenu, setRemoteProjectMenu] = useState(false),
    [remoteProjectQuery, setRemoteProjectQuery] = useState(""),
    [slashDismissed, setSlashDismissed] = useState(false),
    [slashIndex, setSlashIndex] = useState(0),
    [compactingTaskId, setCompactingTaskId] = useState(""),
    [pluginSurface, setPluginSurface] = useState<PluginSurface>("plugins"),
    [pluginFocus, setPluginFocus] = useState<{ id: string; version?: string; nonce: number } | undefined>(undefined),
    [pluginViews, setPluginViews] = useState<PluginViewDescriptor[]>([]),
    [pluginViewSessions, setPluginViewSessions] = useState<Record<string, PluginViewContribution>>({}),
    [terminalView, setTerminalView] = useState<PluginViewContribution | undefined>(),
    [pluginFileSelections, setPluginFileSelections] = useState<Record<string, { path: string; requestId: string; collapseTree: boolean }>>({}),
    [pluginResourceTargets, setPluginResourceTargets] = useState<Record<string, { url: string; requestId: string; viewport?: { width: number; height: number; label?: string }; action?: 'back' | 'forward' | 'refresh' }>>({}),
    [pluginViewRecents, setPluginViewRecents] = useState<PluginViewRecents>(restoredPluginViewRecents),
    [sidebarOpen, setSidebarOpen] = useState(true),
    [sidebarWidth, setSidebarWidth] = useState(restoredSidebarWidth),
    [sidebarResizing, setSidebarResizing] = useState(false),
    [fullscreen, setFullscreen] = useState(false),
    [collapsedWorkspaces, setCollapsedWorkspaces] = useState<string[]>([]),
    [sidebarTaskLimits, setSidebarTaskLimits] = useState<Record<string, number>>({}),
    [hydrated, setHydrated] = useState(false),
    tasksRef = useRef<Task[]>(tasks),
    currentIdRef = useRef(currentId),
    taskActions = useRef(new TaskActions()),
    settingsRef = useRef(settings),
    pluginViewsRef = useRef<PluginViewDescriptor[]>(pluginViews),
    pluginViewRecentsRef = useRef<PluginViewRecents>(pluginViewRecents),
    pluginViewSessionsRef = useRef<Record<string, PluginViewContribution>>(pluginViewSessions),
    feed = useRef<HTMLDivElement>(null),
    slashMenu = useRef<HTMLDivElement>(null),
    feedScrollMode = useRef<FeedScrollMode>('follow-bottom'),
    programmaticScrollTop = useRef<number | null>(null),
    feedLastScrollTop = useRef(0),
    input = useRef<HTMLTextAreaElement>(null),
    /**
     * The composer's own box, measured for the surfaces that have to clear it.
     *
     * The dock is the one thing that is always at the bottom of the workspace,
     * and it grows with what is typed into it. A panel that hangs off the bottom
     * — a terminal, a drawer of the other machine's changes — has to stop where
     * this begins, and the only thing that knows where that is is this element.
     */
    dock = useRef<HTMLDivElement>(null),
    /** The height this window last told the surfaces that clear the composer. */
    dockHeight = useRef(0),
    compositionEndedAt = useRef(0),
    renameInput = useRef<HTMLInputElement>(null),
    searchInput = useRef<HTMLInputElement>(null),
    imagePreviewStage = useRef<HTMLDivElement>(null),
    imagePreviewImage = useRef<HTMLImageElement>(null),
    imagePan = useRef<ImagePan | null>(null),
    imageClickSuppressed = useRef(false),
    pendingScrollTurn = useRef(""),
    searchHitTimer = useRef<number | undefined>(undefined),
    [searchHit, setSearchHit] = useState<{ taskId: string; turnId: string; toolId?: string } | null>(null),
    settlingScrollTurn = useRef(""),
    runLayoutTask = useRef(""),
    runStateOverrides = useRef(new Map<string, AgentRunState>()),
    deltas = useRef(new Map<string, string>()),
    /**
     * What this window has already handed the store: the settings and the task it was
     * showing when it last described itself, and the tasks it described. A task object is
     * replaced when it changes, so "the copy I sent" and "the copy I have" being the same
     * object is exactly "this task has not changed".
     */
    sentStore = useRef<{ settings: Settings; currentId: string; tasks: Map<string, Task> } | null>(null),
    titleFallbacks = useRef(new Map<string, { taskId: string; title: string }>()),
    /**
     * A requirement read out of the person's message arrives while the run is working, and it
     * belongs to the task that run is for. The reply carries the run id and no task, so the pair is
     * remembered where the run was started.
     */
    runTasks = useRef(new Map<string, string>()),
    reasoningHeartbeats = useRef(new Map<string, number>()),
    visibleRunningTools = useRef(new Set<string>()),
    pendingToolUpdates = useRef(new Map<string, AgentEvent>()),
    toolUpdateTimer = useRef(0),
    taskCleanup = useRef(new Map<string, Promise<boolean>>()),
    queueReservations = useRef(new Set<string>()),
    remoteConfirmations = useRef(new Map<string, { taskId: string; title: string; description?: string; risk?: string; question?: RemoteConfirmation; action: () => void | Promise<void> }>()),
    /** Questions from the other machine this window has already answered. */
    answeredRemoteApprovals = useRef(new Set<string>()),
    publishedRemoteQueues = useRef(new Map<string, string>()),
    dismissedPluginViews = useRef(new Set<string>()),
    autoPresentedResourceViews = useRef(new Set<string>()),
    environmentTrigger = useRef<HTMLButtonElement>(null),
    toastTimers = useRef(new Map<string, ReturnType<typeof setTimeout>>()),
    attachmentPreviewRequest = useRef(0),
    previewSelection = useRef<{ item: AttachmentRef } | { item: RemoteAttachment; desktopId: string; taskId: string } | null>(null),
    remotePreviewImages = useRef<RemoteAttachment[]>([]),
    frame = useRef(0);
  tasksRef.current = tasks;
  currentIdRef.current = currentId;
  settingsRef.current = settings;
  pluginViewsRef.current = pluginViews;
  pluginViewRecentsRef.current = pluginViewRecents;
  pluginViewSessionsRef.current = pluginViewSessions;
  const dismissToast = (id: string) => {
      const timer = toastTimers.current.get(id);
      if (timer) clearTimeout(timer);
      toastTimers.current.delete(id);
      setToasts((current) => current.filter((toast) => toast.id !== id));
    },
    notify = (input: ToastInput) => {
      const id = uid();
      setToasts((current) => [...current.slice(-2), { ...input, id }]);
      toastTimers.current.set(id, setTimeout(() => dismissToast(id), input.tone === "error" ? 6000 : 3800));
      return id;
    },
    beginPairing = async () => {
      setPairingDialog({ status: "loading" });
      try {
        const pairing = await window.shun.beginRemotePairing(),
          image = await QRCode.toDataURL(pairing.qr, {
            errorCorrectionLevel: "M",
            margin: 2,
            width: 248,
            color: { dark: "#000000", light: "#ffffff" },
          });
        setPairingDialog({ status: "ready", pairing, image });
      } catch (error) {
        setPairingDialog({
          status: "error",
          error: error instanceof Error ? error.message : String(error),
        });
      }
    };
  const task = tasks.find((x) => x.id === currentId) || tasks[0],
    text = draftByTask[currentId] || "",
    displayedVersion = appUpdate?.currentVersion || __SHUN_VERSION__,
    pendingAttachments = pendingAttachmentsByTask[currentId] || [],
    selectedSkill = selectedSkillByTask[currentId],
    running = runningByTask[currentId] || "",
    compacting = compactingTaskId === currentId,
    backgrounds = backgroundByTask[currentId] || [],
    activeBackgroundCount = backgrounds.filter((item) => ['starting', 'running', 'stopping'].includes(item.state)).length,
    previewBackground = backgrounds.find((item) => ['starting', 'running'].includes(item.state) && browserPreviewUrl(item.previewUrl || "")),
    previewEndpoint = browserPreviewUrl(previewBackground?.previewUrl || "") || "",
    previewActivationKey = task && previewBackground && previewEndpoint ? `${task.id}:${previewBackground.id}:${previewEndpoint}` : "",
    browserPreviewAvailable = pluginViews.some((view) => view.activation?.localEndpoints === true),
    terminalDescriptor = pluginViews.find((view) => view.pluginId === 'terminal' && view.viewId === 'terminal.main' && view.location === 'workspace.bottom'),
    previewViewSessionToken = task ? pluginViewSessions[task.id]?.accessToken || "" : "",
    turns = task?.turns || [],
    uiLanguage = resolveUiLanguage(settings.language),
    zh = uiLanguage === "zh",
    // Remote is a mode of this surface, not a page beside it: the sidebar lists the
    // other machine's tasks, the feed draws its turns, the composer sends to it.
    remote = useRemoteSession({ language: resolveUiLanguage(settings.language), notify }),
    workspaceUnavailable = Boolean(task?.workspace && unavailableWorkspaces[task.workspace]),
    workspace = workspaceLabel(task?.workspace, zh ? "选择项目" : "Choose project"),
    knownWorkspaces = [
      ...new Set(
        sortTasksForSidebar(
          tasks.filter((x) => x.workspace && !x.archivedAt),
          runningByTask,
        )
          .map((x) => x.workspace),
      ),
    ],
    matchingWorkspaces = knownWorkspaces.filter((path) =>
      path.toLowerCase().includes(projectQuery.trim().toLowerCase()),
    ),
    provider = (() => {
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
    composerModels = compactProviderModelMenu(providerModels.length ? providerModels : models.map((id) => ({ id, contextWindow: settings.contextWindow, maxOutputTokens: settings.maxTokens })), selectedModelId, provider?.kind === "cloud"),
    history = turns
      .filter((x) => x.content)
      .map(({ role, content }) => ({ role, content })),
    // Remote is a filter over this same list, like Archived is: the rows, the
    // grouping, and the header are the app's own, and only the source changes.
    remoteSidebarTasks = showRemote ? (remote.tasks[remote.active?.id || ""] || []) : [],
    remoteRunningByTask = showRemote ? {
      ...Object.fromEntries(remoteSidebarTasks.filter((task) => task.status === "running").map((task) => [task.id, task.activeRunId || "run"])),
      ...(remote.view?.status === "running" && remote.open ? { [remote.open.taskId]: remoteRunningTurnId(remote.view) || "run" } : {}),
    } : {},
    visible = showRemote
      ? sortTasksForSidebar(remoteSidebarTasks.map(remoteTaskShim), remoteRunningByTask)
      : sortTasksForSidebar(
        tasks
          .filter(hasTaskMessages)
          .filter((x) => Boolean(x.archivedAt) === showArchived),
        runningByTask,
      ),
    searchMatches = taskSearchMatches(tasks, query, runningByTask),
    groups = taskGroups(visible, showRemote ? remoteRunningByTask : runningByTask),
    feedTurns = showRemote ? remoteTurnsAsLocal(remote.view, remote.records) : turns,
    feedRunning = showRemote ? remoteRunningTurnId(remote.view) : running,
    feedWorkspace = showRemote ? (remote.activeTask?.workspace || "") : (task?.workspace || ""),
    feedKey = showRemote ? (remote.open?.taskId || "remote") : currentId,
    remoteContext = showRemote ? remoteContextMeter(remote.view) : undefined,
    remoteModel = remote.remoteModels.models.find((model) => model.id === remote.remoteModels.selected),
    remoteModelWindow = remoteModel?.contextWindow || 0,
    remoteModelOutput = remoteModel?.maxOutputTokens || 0,
    remotePeerWorkspaces = showRemote
      ? [...new Set((remote.tasks[remote.active?.id || ""] || []).map((item) => item.workspace).filter(Boolean))]
      : [],
    changes = useMemo(() => changedFiles(turns), [turns]),
    workspaceReviewKey = task?.workspace
      ? JSON.stringify([currentId, task.workspace])
      : "",
    workspaceReview = workspaceReviewKey
      ? workspaceReviews[workspaceReviewKey]
      : undefined,
    changeCount = visibleWorkspaceChangeCount(
      task?.workspace,
      workspaceReview?.count,
      changes.length,
    ),
    activeContext = [...turns]
      .reverse()
      .find((x) => x.contextUsage)?.contextUsage,
    hasConversation = hasTaskMessages(task),
    usedTokens = Math.ceil((activeContext?.usedCharacters || 0) / 2),
    contextPercent = activeContext
      ? Math.min(
          100,
          Math.round(
            (activeContext.usedCharacters /
              Math.max(1, activeContext.budgetCharacters)) *
              100,
          ),
        )
      : 0,
    composerDraft = showRemote ? remote.draft : text,
    matchingRemoteWorkspaces = remotePeerWorkspaces.filter(
      (path) => !remoteProjectQuery.trim() || path.toLowerCase().includes(remoteProjectQuery.trim().toLowerCase()),
    ),
    matchingCommands: SlashCommand[] =
      !slashDismissed && composerDraft.startsWith("/") && !/[\s\n]/.test(composerDraft)
        ? [
            ...commands
            // A Skill is chosen for a run on this machine; the other machine's
            // agent picks its own, so the palette does not offer them here.
            .filter((command) => !showRemote || (!command.skill && remoteCommands.has(command.id)))
            // What a command needs is what the task it acts on has, and in Remote
            // that is the other machine's task — not whichever task this window
            // last had open. A project it does not have, or a conversation it has
            // not written, used to decide what the palette offered here.
            .filter((command) => !command.workspace || Boolean(showRemote
              ? (remote.open ? remote.view?.workspace : remote.workspace)
              : task?.workspace))
            .filter((command) => !command.conversation || (showRemote
              ? Boolean(remote.open && remote.view?.turns.length)
              : hasConversation))
            // The query is what the composer shows, not this window's own draft:
            // in Remote those are two different strings, and typing "/comp"
            // listed every command because the empty local one matches anything.
            .filter((command) => [command.name, ...(command.aliases || [])].some((name) => name.startsWith(composerDraft.toLowerCase())))
            .map((command) => ({
              ...command,
              detail: command.id === "model"
                ? (selectedModelId || command.detail)
                : command.id === "compact" && activeContext
                  ? `${command.detail} (${contextPercent}% used)`
                  : command.detail,
              detailZh: command.id === "model"
                ? (selectedModelId || command.detailZh)
                : command.id === "compact" && activeContext
                  ? `${command.detailZh}（已使用 ${contextPercent}%）`
                  : command.detailZh,
              disabled: (Boolean(showRemote ? remote.view?.status === "running" : running) && ["archive", "compact", "review"].includes(command.id)) || (command.id === "compact" && (showRemote ? Boolean(remote.view?.compacting) : compactingTaskId === currentId)),
            })),
            // A Skill belongs to the machine that runs it. In Remote the names
            // offered are the other machine's — asked of it, for this task or this
            // folder — and the word that matches is the draft this composer is
            // showing, not whichever draft this window last happened to hold.
            ...(showRemote
              ? remote.peerSkills
                  .filter((skill) => {
                    const query = composerDraft.slice(1).toLowerCase();
                    return !query || skill.name.toLowerCase().includes(query) || skill.description.toLowerCase().includes(query);
                  })
                  .map((skill) => ({
                    id: `remote-skill:${skill.id}`,
                    name: `/skill:${skill.name}`,
                    label: skill.name,
                    labelZh: skill.name,
                    detail: skill.description,
                    detailZh: skill.description,
                    icon: Puzzle,
                    remoteSkill: skill,
                  }))
              : availableSkills
                  .filter((skill) => {
                    const query = composerDraft.slice(1).toLowerCase();
                    return !query || skill.name.toLowerCase().includes(query) || skill.description.toLowerCase().includes(query);
                  })
                  .map((skill) => ({
                    id: skill.id,
                    name: `/skill:${skill.name}`,
                    label: skill.name,
                    labelZh: skill.name,
                    detail: skill.description,
                    detailZh: skill.description,
                    icon: Puzzle,
                    skill,
                  }))),
          ]
        : [];
  const taskPluginViewSession = task ? pluginViewSessions[task.id] : undefined;
  const boundPluginView = taskPluginViewSession && task && (taskPluginViewSession.workspace === "none" || taskPluginViewSession.boundWorkspace === task.workspace) ? taskPluginViewSession : undefined;
  // The palette is an overlay, not another surface: whatever sits under it stays put.
  // What a project always has — its files and its Git — belongs to the project and
  // not to the reply: a task that was just started in one is already a surface they
  // belong to, and waiting for a first message made the rail blink into place on
  // every new task.
  const taskSurfaceVisible = !showPlugins && !showSchedules && !showArchived && !showRemote && !showSettings;
  const activePluginView = taskSurfaceVisible ? boundPluginView : undefined;
  const openPluginViewId = activePluginView ? `${activePluginView.pluginId}:${activePluginView.viewId}` : "";
  const pluginRailViews = pluginRailViewsForWorkspace(pluginViews, task?.workspace || "", pluginViewRecents);
  if (activePluginView && activePluginView.rail !== "transient" && !pluginRailViews.some(view => view.pluginId === activePluginView.pluginId && view.viewId === activePluginView.viewId)) pluginRailViews.push(activePluginView);
  const pluginViewRailVisible = Boolean(pluginRailViews.length && taskSurfaceVisible);
  /**
   * The other machine's rail, drawn by the same rule as this one, and about the
   * same thing: a project.
   *
   * Which views a rail offers is a package's own decision — its rail policy, its
   * workspace need, who may ask for it — so the rule is applied to what the other
   * machine reported rather than to a second rule written here. What it costs to
   * open one is the view's own files over the tunnel, and nothing until then.
   *
   * The project it belongs to is the one the surface is working in: the open
   * task's, and — while the draft that has not become one yet is being written —
   * the project the composer names. A rail follows a project, so it is there
   * before the first message leaves rather than blinking into place after it.
   */
  const remoteWorkspace = remote.view?.workspace || remote.activeTask?.workspace || (remote.open ? "" : remote.workspace);
  /**
   * Where a terminal can exist at all, which is a workspace.
   *
   * A shell is opened in a directory, so a task that is not in one has no
   * terminal — on this machine and on the other one alike. The rule is asked
   * once, here, because an entry that opens nothing and then explains itself is
   * worse than no entry: what a person sees is what they can do.
   */
  const terminalWorkspace = showRemote ? (remote.open ? remoteWorkspace : "") : (task?.workspace || "");
  const terminalAvailable = Boolean(terminalWorkspace);
  /**
   * A view of the other machine's package takes a column of this window, the way
   * a local one does.
   *
   * The shell reserves that column by name; a remote view that did not say it was
   * open left the shell thinking it had two columns and four things to put in
   * them, and the panel landed over the conversation instead of beside it.
   */
  const remotePluginViewOpen = Boolean(showRemote && remote.pluginView);
  // A machine older than this one does not say how it offers its views, and it
  // still has them: what it leaves out is filled in as "a person can open this",
  // because reaching the other machine's plugins is the whole point of the rail.
  const remoteViews = remote.pluginViews.map((view) => ({
    ...view,
    iconUrl: drawablePluginIcon(view.iconUrl),
    launch: (view.launch?.length ? view.launch : ["user", "assistant"]) as PluginViewLaunchSource[],
    rail: view.rail || "workspace",
    workspace: view.workspace || "optional",
  }));
  /**
   * The two things every project has here, and therefore over there.
   *
   * A workspace always carries a file browser and a Git workbench on the machine
   * that owns it, and those two are what its rail is holding whenever nothing else
   * has been opened. Drawing the rail from the other machine's answer alone meant
   * it appeared a round trip after the task did, and blinked as tasks changed — so
   * these are drawn at once, and the answer adds to them rather than replacing
   * them. A task that is not in a project has neither, and shows no rail at all.
   */
  /**
   * What the other machine last said about a view, kept by name.
   *
   * The two views every project has are drawn before its answer arrives, and a
   * stand-in icon that changes the moment the real one lands is a rail that blinks
   * at exactly the moment somebody opened a task. Remembering the answer means the
   * stand-in is the real thing, on every task after the first.
   */
  const remoteViewsRef = useRef<Record<string, (typeof remoteViews)[number]>>({});
  for (const view of remoteViews) remoteViewsRef.current[`${view.pluginId}:${view.viewId}`] = view;
  const rememberedRemoteView = (pluginId: string, viewId: string) => remoteViewsRef.current[`${pluginId}:${viewId}`];
  const remoteRailFoundation = ([
    { pluginId: "file-manager", viewId: "file-manager.browser", title: zh ? "文件" : "Files", icon: "plugin" as const, iconUrl: undefined },
    { pluginId: "git-workbench", viewId: "git-workbench.history", title: zh ? "Git 工作台" : "Git Workbench", icon: "git" as const, iconUrl: undefined },
  ]).map((fallback) => rememberedRemoteView(fallback.pluginId, fallback.viewId) || fallback);
  const remoteRailViews = showRemote && remoteWorkspace
    ? [...remoteRailFoundation, ...remoteViews.filter(view =>
      // What the other machine's rail is showing, as its own window answered it:
      // the same icons and the same order. Before that answer arrives, and for a
      // machine too old to give one, what a person can open stands in its place.
      remoteViews.some(other => typeof other.inRail === "boolean")
        ? view.inRail
        : view.launch.includes("user"))]
      .filter((view, index, all) => all.findIndex(other => other.pluginId === view.pluginId && other.viewId === view.viewId) === index)
    : [];
  // A view this window has open is in the rail whatever else the other machine's
  // rail is showing: it is the thing the person is looking at.
  if (remote.pluginView) {
    const open = remote.pluginView.view;
    if (!remoteRailViews.some(view => view.pluginId === open.pluginId && view.viewId === open.viewId)) {
      const known = remoteViews.find(view => view.pluginId === open.pluginId && view.viewId === open.viewId);
      if (known) remoteRailViews.push(known);
    }
  }
  const remoteRailVisible = Boolean(remoteRailViews.length), remoteRailOpenKey = remote.pluginView ? `${remote.pluginView.view.pluginId}:${remote.pluginView.view.viewId}` : "";
  function toggleRemotePluginView(view: PluginViewRequest | { pluginId: string; viewId: string; title?: string }) {
    const key = `${view.pluginId}:${view.viewId}`;
    if (remoteRailOpenKey === key) { remote.closePluginView(); return; }
    setPluginViewRecents((current) => rememberPluginView(current, remoteWorkspace, view));
    void remote.openPluginView({ pluginId: view.pluginId, viewId: view.viewId, title: view.title });
  }
  useEffect(() => {
    // On-device search text lives only as long as the palette is open.
    if (!searching) clearTaskSearchIndex();
  }, [searching]);
  useEffect(() => {
    if (taskPluginViewSession && !boundPluginView && task) closePluginView(task.id);
  }, [task?.id, task?.workspace, taskPluginViewSession?.accessToken]);
  useEffect(() => {
    if (!terminalView || terminalView.boundTaskId === currentId) return;
    const previous = terminalView;
    setTerminalView(undefined);
    void window.shun.closePluginView(previous.accessToken);
  }, [currentId, terminalView?.accessToken]);
  useEffect(() => {
    // A shell held open for a task that has no project — or for a conversation on
    // the other machine that is not open at all — is a shell nobody asked for: the
    // panel closes with the workspace that held it, rather than staying up and
    // reporting from there that it cannot open one.
    if (!showRemote || !remote.terminal || terminalAvailable) return;
    remote.setTerminal(false);
  }, [showRemote, remote.terminal, terminalAvailable]);
  useEffect(() => {
    if (!renameTarget) return;
    requestAnimationFrame(() => {
      renameInput.current?.focus();
      renameInput.current?.select();
    });
  }, [renameTarget?.id]);
  useEffect(() => {
    try {
      localStorage.setItem(sidebarWidthStorageKey, String(sidebarWidth));
    } catch {
      // The width still works for this session when browser storage is unavailable.
    }
  }, [sidebarWidth]);
  useEffect(() => {
    try {
      localStorage.setItem(pluginViewRecentsStorageKey, JSON.stringify(pluginViewRecents));
    } catch {
      // Recently used plugin entries remain available for this session.
    }
  }, [pluginViewRecents]);
  useEffect(() => window.shun.onAssistantTask((incoming) => {
    setTasks(items => {
      const old = items.find(item => item.id === incoming.id);
      const nextTask = mergeAssistantTask(old, incoming);
      const next = old ? items.map(item => item.id === incoming.id ? nextTask : item) : [nextTask, ...items];
      tasksRef.current = next;
      return next;
    });
  }), []);
  useEffect(() => {
    const open = (event: MouseEvent) => {
      const anchor = (event.target as Element)?.closest?.('a');
      const href = anchor?.getAttribute('href');
      if (!href?.startsWith('shun://task/')) return;
      event.preventDefault(); event.stopPropagation();
      const target = tasksRef.current.find(item => item.id === href.slice('shun://task/'.length));
      if (target) selectTask(target);
    };
    document.addEventListener('click', open, true);
    return () => document.removeEventListener('click', open, true);
  }, []);
  useEffect(() => {
    if (hydrated && currentId) void recoverCompletedTask(currentId).catch(console.error);
  }, [hydrated, currentId]);
  useEffect(() => window.shun.onRunState((state) => {
    runStateOverrides.current.set(state.taskId, state);
    setRunningByTask((active) => applyAgentRunState(active, state));
  }), []);
  useEffect(() => window.shun.onWorkspaceUnavailable((event) => {
    setUnavailableWorkspaces((current) => ({ ...current, [event.workspace]: true }));
  }), []);
  useEffect(() => {
    if (!hydrated) return;
    let live = true, pending = false;
    const refresh = async () => {
      if (pending) return;
      pending = true;
      try {
        const remote = await window.shun.providerConfiguration();
        if (!live || !remote) return;
        const base = sharedProviderView.current || remote;
        setSettings(current => {
          const merged = mergeProviderSettings(remote, providerSettings(current), base);
          return JSON.stringify(providerSettings(current)) === JSON.stringify(merged) ? current : { ...current, ...merged };
        });
        sharedProviderView.current = remote;
      } catch { /* Keep the current settings while the shared store is unavailable. */ }
      finally { pending = false; }
    };
    const timer = setInterval(() => void refresh(), 1000);
    window.addEventListener('focus', refresh);
    return () => { live = false; clearInterval(timer); window.removeEventListener('focus', refresh); };
  }, [hydrated]);
  useEffect(() => {
    if (!hydrated) return;
    let live = true, pending = false;
    const refresh = async () => {
      if (pending) return;
      pending = true;
      try {
        const status = await window.shun.subscriptionStatus();
        if (live && status.status === 'connected' && status.provider) setSettings(current => mergeSubscriptionCatalog(current, status.provider!));
      } catch { /* Keep the last successful model list while offline. */ }
      finally { pending = false; }
    };
    void refresh();
    const timer = setInterval(() => void refresh(), 60000);
    window.addEventListener('focus', refresh);
    return () => { live = false; clearInterval(timer); window.removeEventListener('focus', refresh); };
  }, [hydrated]);
  useEffect(() => {
    const workspace = task?.workspace;
    if (!hydrated || !workspace) return;
    let live = true;
    const check = () => void window.shun.workspaceStatus(workspace).then((status) => {
      if (!live) return;
      setUnavailableWorkspaces((current) => {
        if (!status.available) return current[workspace] ? current : { ...current, [workspace]: true };
        if (!current[workspace]) return current;
        const next = { ...current };
        delete next[workspace];
        return next;
      });
    }).catch(() => {});
    check();
    const timer = window.setInterval(check, 2_000);
    return () => { live = false; window.clearInterval(timer); };
  }, [hydrated, task?.workspace]);
  useEffect(() => {
    const workspace = task?.workspace;
    if (!workspaceUnavailable || !workspace) return;
    setPluginViewSessions((sessions) => {
      const next = { ...sessions };
      for (const [taskId, view] of Object.entries(next)) if (view.boundWorkspace === workspace) {
        delete next[taskId];
        void window.shun.closePluginView(view.accessToken);
      }
      return next;
    });
    if (terminalView?.boundWorkspace === workspace) {
      const view = terminalView;
      setTerminalView(undefined);
      void window.shun.closePluginView(view.accessToken);
    }
  }, [workspaceUnavailable, task?.workspace]);
  useEffect(() => {
    let live = true;
    void window.shun.activeRuns().then((snapshot) => {
      if (!live) return;
      let active = snapshot;
      for (const state of runStateOverrides.current.values()) active = applyAgentRunState(active, state);
      setRunningByTask(active);
    });
    return () => { live = false; };
  }, []);
  useEffect(() => {
    window.shun.load().then((saved: SavedState | null) => {
      if (saved?.settings) sharedProviderView.current = providerSettings(saved.settings);
      if (saved?.settings && Array.isArray(saved.tasks)) {
        const restored = saved.tasks.map((task) => ({
            ...task,
            turns: task.turns.map((turn) => normalizeRestoredTurn(turn)),
          })).filter(hasTaskContent),
          tasks = restored.length ? restored : [makeTask(saved.settings.workspace || "")],
          selected = tasks.find((x) => x.id === saved.currentId) || tasks[0],
          configured = saved.settings,
          savedContext =
            Number(configured.contextWindow) || defaults.contextWindow,
          configuredProviders = (configured.providers || [])
            .filter((item) => item && !isUnusedLegacyPreset(item))
            .map((item) => {
              const connection = normalizeProviderConnection(item),
                normalizedModels = normalizeProviderModels(item, savedContext),
                compacted = item.kind === "cloud" ? compactCloudProviderDeployments(normalizedModels, configured.model) : { models: normalizedModels };
              return {
                ...item,
                ...connection,
                contextWindow: Number(item.contextWindow) || savedContext,
                models: compacted.models,
              };
            }),
          importedProvider = !configuredProviders.length && configured.endpoint &&
            !Object.values(legacyPresetProviders).some((preset) => preset.endpoint === configured.endpoint)
              ? [{
                  id: uid(),
                  name: "Model provider",
                  kind: "custom" as const,
                  endpoint: configured.endpoint,
                  apiKey: configured.apiKey || "",
                  contextWindow: savedContext,
                  models: configured.model ? [{
                    id: configured.model,
                    contextWindow: savedContext,
                    maxOutputTokens: Number(configured.maxTokens) || 8192,
                  }] : [],
                }]
              : [],
          merged = configuredProviders.length ? configuredProviders : importedProvider,
          active =
            merged.find((item) => item.id === configured.providerId) ||
            merged[0],
          activeModels = active ? normalizeProviderModels(active, savedContext) : [],
          restoredModel = activeModels.some((item) => item.id === configured.model) ? configured.model : activeModels[0]?.id || "";
        setSettings({
          ...defaults,
          ...configured,
          autoCompact: true,
          endpoint: active?.endpoint || "",
          apiKey: active?.apiKey || "",
          providerId: active?.id || "",
          model: active ? restoredModel : "",
          contextWindow: active?.contextWindow || savedContext,
          providers: merged,
          mcpServers: Array.isArray(configured.mcpServers) ? configured.mcpServers : [],
          plugins: Array.isArray(configured.plugins) ? configured.plugins : [],
          skills: Array.isArray(configured.skills) ? configured.skills : [],
        });
        setTasks(tasks);
        setDraftByTask(Object.fromEntries(tasks
          .filter((item) => Boolean(item.draft))
          .map((item) => [item.id, item.draft!] as const)));
        setPendingAttachmentsByTask(Object.fromEntries(tasks.map((item) => {
          const used = new Set(item.turns.flatMap((turn) => turn.attachments?.map((attachment) => attachment.id) || []));
          return [item.id, (item.attachments || []).filter((attachment) => !used.has(attachment.id))];
        }).filter(([, items]) => (items as AttachmentRef[]).length)));
        setCurrentId(selected.id);
        setShowArchived(Boolean(selected.archivedAt));
      }
      setHydrated(true);
    });
  }, []);
  useEffect(() => {
    if (!hydrated) return;
    const bridge = new HostConversations((method, input) => window.shunHost.call(method, input));
    let disposed = false, polling = false;
    const poll = async () => {
      if (polling || disposed) return;
      polling = true;
      try {
        const snapshots = await bridge.poll();
        if (disposed) return;
        setTasks(items => {
          const next = mergeHostConversations(items, snapshots);
          tasksRef.current = next;
          return next;
        });
        setRunningByTask(active => {
          const next = { ...active };
          for (const item of tasksRef.current) if (item.conversationSource === 'service') delete next[item.id];
          for (const item of snapshots) if (item.activeRun) next[item.task.id] = item.activeRun;
          return JSON.stringify(active) === JSON.stringify(next) ? active : next;
        });
      } catch { /* Keep the last snapshot and drafts while the service reconnects. */ }
      finally { polling = false; }
    };
    void poll(); const timer = setInterval(() => void poll(), 300);
    return () => { disposed = true; clearInterval(timer); };
  }, [hydrated]);
  useEffect(() => {
    if (!hydrated) return;
    const timer = setTimeout(() => void saveState().catch(() => {}), 500);
    return () => clearTimeout(timer);
  }, [hydrated, settings, tasks, currentId]);
  useEffect(() => {
    if (hydrated && currentId) window.shun.selectTask(currentId);
  }, [hydrated, currentId]);
  // A conversation's activity log is read when it is opened, not carried with
  // every conversation the window holds. The store keeps the turns; this puts
  // back what the feed shows for the one on screen.
  useEffect(() => {
    if (!hydrated || !currentId) return;
    // A conversation that already carries its activity log needs nothing.
    if (tasksRef.current.find((task) => task.id === currentId)?.turns.some((turn) => turn.timeline?.length)) return;
    let live = true;
    void window.shun.taskTimeline(currentId).then((timelines) => {
      if (!live || !Object.keys(timelines).length) return;
      setTasks((items) => {
        const next = items.map((task) =>
          task.id === currentId
            ? { ...task, turns: task.turns.map((turn) => timelines[turn.id] ? { ...turn, timeline: timelines[turn.id] } : turn) }
            : task,
        );
        tasksRef.current = next;
        return next;
      });
    }).catch(() => {});
    return () => { live = false; };
  }, [hydrated, currentId]);
  useEffect(() => {
    if (!hydrated) return;
    const taskIds = new Set([...publishedRemoteQueues.current.keys(), ...queued.map(item => item.taskId)]);
    for (const taskId of taskIds) {
      const items = queued.filter(item => item.taskId === taskId).map(({ id, text, attachments }) => ({ id, taskId, text, attachments }));
      const serialized = JSON.stringify(items);
      if (publishedRemoteQueues.current.get(taskId) === serialized) continue;
      publishedRemoteQueues.current.set(taskId, serialized);
      void window.shun.publishRemoteTaskState(taskId, { kind: 'queue.snapshot', items });
    }
  }, [hydrated, queued]);
  useEffect(() => {
    if (hydrated && !settings.providers.length) setShowSettings(true);
  }, [hydrated]);
  useEffect(() => {
    if (!hydrated) return;
    let live = true;
    window.shun.skills({ ...settings, workspace: task?.workspace || "" })
      .then((items) => {
        if (!live) return;
        const enabled = items.filter((skill) => skill.installed && skill.enabled),
          allowed = task?.capabilities?.skillIds
            ? new Set(task.capabilities.skillIds.map((id) => id.toLowerCase()))
            : undefined,
          unique = new Map<string, SkillState>();
        for (const skill of enabled) {
          if (allowed && !allowed.has(skill.id.toLowerCase()) && !allowed.has(skill.name.toLowerCase()) && !allowed.has(`skill:${skill.name.toLowerCase()}`)) continue;
          if (!unique.has(skill.id)) unique.set(skill.id, skill);
        }
        setAvailableSkills([...unique.values()].sort((a, b) => a.name.localeCompare(b.name)));
      })
      .catch(() => live && setAvailableSkills([]));
    return () => { live = false; };
  }, [hydrated, task?.workspace, task?.capabilities?.skillIds, settings.plugins, settings.skills, settings.mcpServers, skillCatalogRevision]);
  useEffect(() => {
    let live = true;
    Promise.all([window.shun.pluginViews(settings), window.shun.plugins(settings)]).then(([views, plugins]) => {
      if (!live) return;
      setPluginViews(views);
      setPluginViewRecents((recents) => prunePluginViewRecents(recents, views));
      setPluginViewSessions((sessions) => {
        const available = new Set(views.map(view => `${view.pluginId}:${view.viewId}`));
        for (const contribution of Object.values(sessions)) if (!available.has(`${contribution.pluginId}:${contribution.viewId}`)) void window.shun.closePluginView(contribution.accessToken);
        return Object.fromEntries(Object.entries(sessions).filter(([, contribution]) => available.has(`${contribution.pluginId}:${contribution.viewId}`)));
      });
    }).catch(() => {
      if (!live) return;
      setPluginViews([]);
    });
    return () => { live = false; };
  }, [settings.plugins, settings.mcpServers]);
  useEffect(() => {
    const active = settings.providers.find((item) => item.id === settings.providerId) || settings.providers[0],
      discoverLocalModels = active && ["ollama", "lmstudio", "vllm", "llamacpp"].includes(active.kind);
    if (!settings.endpoint.trim() || !discoverLocalModels) {
      setModels([]);
      return;
    }
    let live = true,
      lastProbeAt = 0,
      probe = () =>
        (lastProbeAt = Date.now(), window.shun
          .models(settings.endpoint, settings.apiKey, active.api)
          .then((x) => live && setModels(x))),
      probeWhenVisible = () => {
        if (document.visibilityState === "visible" && Date.now() - lastProbeAt >= 10 * 60_000) probe();
      };
    probe();
    window.addEventListener("focus", probeWhenVisible);
    document.addEventListener("visibilitychange", probeWhenVisible);
    return () => {
      live = false;
      window.removeEventListener("focus", probeWhenVisible);
      document.removeEventListener("visibilitychange", probeWhenVisible);
    };
  }, [settings.endpoint, settings.apiKey, settings.providerId, provider?.api, provider?.kind, showSettings]);
  useEffect(() => {
    if (!models.length) return;
    setSettings((x) => {
      const active = x.providers.find((item) => item.id === x.providerId) || x.providers[0],
        unavailable = !active;
      if (unavailable) return x;
      const
        configured = normalizeProviderModels(active, x.contextWindow),
        merged: ProviderModel[] = [
          ...models.map<ProviderModel>((id) => configured.find((item) => item.id === id) || {
            id,
            contextWindow: active.contextWindow || x.contextWindow,
            maxOutputTokens: x.maxTokens || 8192,
          }),
          ...configured.filter((item) => !models.includes(item.id)),
        ],
        sameModels = configured.length === merged.length && configured.every((item, index) =>
          item.id === merged[index].id && item.contextWindow === merged[index].contextWindow && item.maxOutputTokens === merged[index].maxOutputTokens,
        ),
        selectedId = merged.some((item) => item.id === x.model)
          ? x.model
          : merged.find((item) => item.id === "qwen3.5:latest")?.id ||
            merged.find((item) => /qwen/i.test(item.id))?.id ||
            merged[0].id,
        selected = merged.find((item) => item.id === selectedId)!;
      if (sameModels && selectedId === x.model && selected.contextWindow === x.contextWindow && selected.maxOutputTokens === x.maxTokens) return x;
      return {
        ...x,
        model: selectedId,
        contextWindow: selected.contextWindow,
        maxTokens: selected.maxOutputTokens,
        providers: x.providers.map((item) => item.id === active.id ? { ...item, models: merged } : item),
      };
    });
  }, [models]);
  useEffect(() => {
    const apply = () => {
      const theme = resolvedTheme(settings.theme);
      const accent = accentColor(settings.accent);
      document.documentElement.dataset.theme = theme;
      document.documentElement.dataset.accent = settings.accent || "blue";
      document.documentElement.style.setProperty("--accent", accent);
      document.documentElement.style.setProperty("--accent-soft", `${accent}22`);
      document.documentElement.lang = resolveUiLanguage(settings.language) === "zh" ? "zh-CN" : "en";
      syncMermaidTheme(theme, settings.accent);
    };
    apply();
    const media = matchMedia("(prefers-color-scheme: light)");
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [settings.theme, settings.accent, settings.language]);
  useEffect(() => window.shun.onEvent(onEvent), []);
  useEffect(() => window.shun.onTaskEvent(onTaskEvent), []);
  useEffect(() => window.shun.onScheduleEvent(onScheduleEvent), []);
  useEffect(() => window.shun.onBackgroundEvent(onBackgroundEvent), []);
  useEffect(() => {
    const focusPlugin = (target: { id: string; version?: string } | null | undefined) => {
      if (!target) return;
      setShowRemote(false);
      setShowSchedules(false);
      setShowPlugins(true);
      setPluginSurface("plugins");
      setPluginFocus({ ...target, nonce: Date.now() });
    };
    const unsubscribe = window.shun.onPluginDeepLink((url: string) => focusPlugin(parseMarketplaceDeepLink(url)));
    // A link that started the application is consumed once the renderer is live.
    void window.shun.consumePluginDeepLink().then(focusPlugin);
    return unsubscribe;
  }, []);
  useEffect(() => window.shun.onPluginPackage(event => {
    const current = settingsRef.current,
      pluginId = event.pluginId || event.manifest?.id || "",
      known = (current.plugins || []).some(item => item.id === pluginId),
      plugins = !pluginId
        ? current.plugins
        : known
          ? (current.plugins || []).map(item => item.id === pluginId ? { ...item, enabled: event.enabled, permissions: event.permissions } : item)
          : event.reason === "remove"
            ? current.plugins
            : [...(current.plugins || []), { id: pluginId, enabled: event.enabled, permissions: event.permissions }],
      next = { ...current, plugins };
    settingsRef.current = next;
    setSettings(next);
    // A package that appeared, changed, or went away changes which views exist, so
    // the view list is refetched for every reason rather than only for an update.
    if (pluginId) void refreshPluginViewsForPackage(pluginId, next);
    const name = event.manifest?.name || pluginId;
    if (event.manifest && event.reason !== "remove") notify({
      tone: "success",
      title: event.reason === "reload"
        ? (zh ? `${name} 已更新` : `${name} updated`)
        : `${name} ${event.enabled ? (zh ? "已安装并启用" : "installed and enabled") : (zh ? "已安装" : "installed")}`,
    });
  }), []);
  useEffect(() => window.shun.onPairDevice(() => void beginPairing()), []);
  // A pairing this machine can no longer read looks exactly like never having
  // paired: nothing connects and the list is empty. Saying so is the difference
  // between "pair again" being a mystery and being the obvious next step.
  useEffect(() => window.shun.onRemoteNotice((notice) => notify({
    tone: "error",
    title: notice.title,
    message: notice.detail ? `${notice.message} (${notice.detail})` : notice.message,
  })), []);
  useEffect(() => () => {
    for (const timer of toastTimers.current.values()) clearTimeout(timer);
    toastTimers.current.clear();
    if (frame.current) window.clearTimeout(frame.current);
    if (toolUpdateTimer.current) window.clearTimeout(toolUpdateTimer.current);
    for (const view of Object.values(pluginViewSessionsRef.current)) void window.shun.closePluginView(view.accessToken);
  }, []);
  useEffect(() => {
    let live = true;
    window.shun.windowState().then((state) => live && setFullscreen(state.fullscreen));
    const unsubscribe = window.shun.onWindowState((state) => live && setFullscreen(state.fullscreen));
    return () => { live = false; unsubscribe(); };
  }, []);
  useEffect(() => {
    let live = true;
    window.shun.updateState().then((state) => live && setAppUpdate(state));
    const unsubscribe = window.shun.onUpdate((state) => live && setAppUpdate(state));
    return () => { live = false; unsubscribe(); };
  }, []);
  useEffect(() => {
    if (!hydrated || !task?.workspace || running || workspaceUnavailable) return;
    let live = true;
    const timer = setTimeout(() => {
      window.shun.diff(task.id, task.workspace, changes, changedDiffs(turns)).then((text) => {
        if (live) {
          const key = JSON.stringify([task.id, task.workspace]);
          setWorkspaceReviews((reviews) => ({ ...reviews, [key]: { text, count: splitDiff(text).length } }));
        }
      }).catch(() => {});
    }, 300);
    return () => { live = false; clearTimeout(timer); };
  }, [hydrated, currentId, task?.workspace, task?.updatedAt, running, workspaceUnavailable]);
  useEffect(() => {
    if (!hydrated || !task?.workspace || workspaceUnavailable) {
      setRepository(null);
      return;
    }
    let live = true;
    const timer = setTimeout(() => {
      window.shun.repository(task.workspace).then((snapshot) => {
        if (live) setRepository(snapshot);
      });
    }, running ? 800 : 120);
    return () => { live = false; clearTimeout(timer); };
  }, [hydrated, currentId, task?.workspace, task?.updatedAt, running, workspaceUnavailable]);
  useEffect(() => {
    let live = true;
    window.shun.schedules().then((items) => live && setSchedules(items));
    return () => { live = false; };
  }, [showSchedules]);
  useEffect(() => {
    let live = true;
    window.shun.backgroundListAll().then((items) => {
      if (!live) return;
      const grouped: Record<string, BackgroundTask[]> = {};
      for (const item of items) (grouped[item.sessionId] ||= []).push(item);
      setBackgroundByTask(grouped);
      for (const item of items) window.shun.backgroundOutput(item.sessionId, item.id).then((chunks) => {
        if (live) setBackgroundOutput((all) => ({ ...all, [item.id]: chunks.slice(-40) }));
      });
    });
    return () => { live = false; };
  }, []);
  useEffect(() => {
    if (!hydrated || !task || !previewActivationKey || !browserPreviewAvailable || autoPresentedResourceViews.current.has(previewActivationKey)) return;
    let live = true;
    void openBrowserPreview(previewEndpoint, task, true).then((opened) => {
      if (live && opened) autoPresentedResourceViews.current.add(previewActivationKey);
    });
    return () => { live = false; };
  }, [hydrated, previewActivationKey, previewEndpoint, browserPreviewAvailable, previewViewSessionToken]);
  /** Whether the remote conversation is being read at its end. */
  const remoteFollowEnd = useRef(true);
  /** The message this person last sent to the other machine, taken once. */
  const remoteSentTurn = useRef("");
  function revealRunningTurn(node: HTMLDivElement, runId: string) {
    if (feedScrollMode.current !== 'follow-stream') return;
    const latest = node.querySelector<HTMLElement>(`[data-turn-id="${runId}"]`),
      composerEdge = node.parentElement?.querySelector<HTMLElement>('.dock > .context-strip, .dock > .composer');
    if (!latest || !composerEdge) return;
    const target = streamedFeedScrollTop({
      scrollTop: node.scrollTop,
      latestBottom: latest.getBoundingClientRect().bottom,
      composerTop: composerEdge.getBoundingClientRect().top,
      revealGap: feedStreamRevealGap,
      maxScrollTop: Math.max(0, node.scrollHeight - node.clientHeight),
    });
    if (Math.abs(node.scrollTop - target) < 1) return;
    programmaticScrollTop.current = target;
    node.scrollTop = target;
    programmaticScrollTop.current = node.scrollTop;
    feedLastScrollTop.current = node.scrollTop;
  }
  useEffect(() => {
    const node = feed.current;
    // A remote conversation owns its own scroll position: see the effects below.
    if (!node || showRemote) return;
    const id = requestAnimationFrame(() => {
      const pending = pendingScrollTurn.current;
      if (pending) {
        const anchor = node.querySelector<HTMLElement>(`[data-turn-id="${pending}"]`);
        // The same rule as the remote feed's: an intent to land on a message that
        // is not in this page is not an intent to hold the feed on it, because a
        // pending that can never be satisfied holds the feed for the rest of the
        // session.
        if (!anchor) {
          pendingScrollTurn.current = "";
        } else {
          const feedTop = node.getBoundingClientRect().top,
            anchorTop = anchor.getBoundingClientRect().top,
            target = Math.max(0, Math.min(
              Math.max(0, node.scrollHeight - node.clientHeight),
              node.scrollTop + anchorTop - feedTop - feedAnchorGap,
            ));
          programmaticScrollTop.current = target;
          node.scrollTop = target;
          programmaticScrollTop.current = node.scrollTop;
          feedLastScrollTop.current = node.scrollTop;
          if (Math.abs(node.scrollTop - target) < 2) pendingScrollTurn.current = "";
          return;
        }
      }
      if (feedScrollMode.current === 'follow-bottom') {
        programmaticScrollTop.current = node.scrollHeight;
        node.scrollTop = node.scrollHeight;
        programmaticScrollTop.current = node.scrollTop;
        feedLastScrollTop.current = node.scrollTop;
      } else if (feedScrollMode.current === 'follow-stream') {
        const revealId = running || settlingScrollTurn.current;
        if (revealId) revealRunningTurn(node, revealId);
        if (!running && revealId === settlingScrollTurn.current) settlingScrollTurn.current = "";
      }
    });
    return () => cancelAnimationFrame(id);
  }, [turns, running]);
  useEffect(() => {
    const node = feed.current;
    if (!node || !running || showRemote) return;
    const latest = node.querySelector<HTMLElement>(`[data-turn-id="${running}"]`),
      composerEdge = node.parentElement?.querySelector<HTMLElement>('.dock > .context-strip, .dock > .composer');
    if (!latest || !composerEdge) return;
    let id = 0;
    const follow = () => {
      cancelAnimationFrame(id);
      id = requestAnimationFrame(() => revealRunningTurn(node, running));
    }, observer = new ResizeObserver(follow);
    observer.observe(latest);
    observer.observe(composerEdge);
    observer.observe(node);
    return () => {
      cancelAnimationFrame(id);
      observer.disconnect();
    };
  }, [currentId, running]);
  /**
   * A conversation from the other machine sits at its end, and stays there while
   * the person is looking at the end.
   *
   * One rule, owned here rather than shared with the local stream's own
   * following: the message somebody sends is at the end when they send it, new
   * output keeps it there, and scrolling up is the only thing that stops it —
   * deliberately, by this person, rather than by anything the feed does to
   * itself.
   */
  useEffect(() => {
    if (!showRemote) return;
    remoteFollowEnd.current = true;
    // The message a local selection was going to land on belongs to that task,
    // not to this one: a place to scroll to that this conversation does not have
    // would hold the feed there for as long as the task stayed open.
    pendingScrollTurn.current = "";
  }, [showRemote, remote.open?.taskId]);
  useEffect(() => {
    if (!showRemote) return;
    const node = feed.current;
    if (!node) return;
    const onScroll = () => {
      // Our own writes are not a decision by the person reading.
      if (programmaticScrollTop.current !== null) return;
      remoteFollowEnd.current = feedIsNearEnd({
        scrollTop: node.scrollTop,
        scrollHeight: node.scrollHeight,
        clientHeight: node.clientHeight,
        threshold: feedScrollResumeThreshold,
      });
    };
    node.addEventListener("scroll", onScroll, { passive: true });
    return () => node.removeEventListener("scroll", onScroll);
  }, [showRemote]);
  /**
   * The other machine's conversation is read the way a local one is: the message
   * somebody sends goes to the top of the feed, what the peer is writing now
   * stays in view above the composer, and scrolling up is the only thing that
   * stops the feed from following — deliberately, by the person reading.
   */
  useEffect(() => {
    if (!showRemote || !remote.sentTurnId) return;
    // The message is where the feed lands *when its turn is here*: one that waited
    // in the peer's queue is written long before the run it belongs to starts, and
    // an intent spent on a turn that does not exist yet is dropped as a place this
    // conversation does not have. The intent is kept until there is something to
    // put under the header, which for a queued message is when it starts.
    if (!feedTurns.some((turn) => turn.id === remote.sentTurnId)) return;
    if (remoteSentTurn.current === remote.sentTurnId) return;
    remoteSentTurn.current = remote.sentTurnId;
    remoteFollowEnd.current = true;
    feedScrollMode.current = "follow-stream";
    pendingScrollTurn.current = remote.sentTurnId;
    // And the page it is put at the top of is reserved the same way: the message
    // somebody sends on the other machine gets the room above the reply that a
    // message sent here gets, instead of the two of them hanging at the bottom of
    // an empty feed.
    if (remote.open) runLayoutTask.current = remote.open.taskId;
  }, [showRemote, remote.sentTurnId, feedTurns, feedKey]);
  useEffect(() => {
    // A conversation opened while the other machine is writing is anchored too:
    // the reply being written gets the page, not the bottom of it.
    if (!showRemote || !remote.open) return;
    if (feedRunning) runLayoutTask.current = remote.open.taskId;
  }, [showRemote, feedRunning, remote.open?.taskId]);
  useEffect(() => {
    if (!showRemote) return;
    const node = feed.current;
    if (!node) return;
    const id = requestAnimationFrame(() => {
      const pending = pendingScrollTurn.current;
      if (pending) {
        const anchor = node.querySelector<HTMLElement>(`[data-turn-id="${CSS.escape(pending)}"]`);
        // An intent to land somewhere this conversation does not have is not an
        // intent to hold it: returning here without giving it up left the feed
        // pinned to a message that was not on screen, and every event afterwards
        // put it back wherever that message had been — which reads as the
        // conversation jumping to something from much earlier, over and over.
        if (!anchor) {
          pendingScrollTurn.current = "";
        } else {
          const target = Math.max(0, Math.min(
            Math.max(0, node.scrollHeight - node.clientHeight),
            node.scrollTop + anchor.getBoundingClientRect().top - node.getBoundingClientRect().top - feedAnchorGap,
          ));
          programmaticScrollTop.current = target;
          node.scrollTop = target;
          programmaticScrollTop.current = node.scrollTop;
          feedLastScrollTop.current = node.scrollTop;
          if (Math.abs(node.scrollTop - target) < 2) pendingScrollTurn.current = "";
          return;
        }
      }
      if (!remoteFollowEnd.current) return;
      if (feedRunning && feedScrollMode.current === "follow-stream") {
        revealRunningTurn(node, feedRunning);
        return;
      }
      programmaticScrollTop.current = node.scrollHeight;
      node.scrollTop = node.scrollHeight;
      programmaticScrollTop.current = node.scrollTop;
      feedLastScrollTop.current = node.scrollTop;
      feedScrollMode.current = "follow-bottom";
    });
    return () => cancelAnimationFrame(id);
  }, [showRemote, remote.open?.taskId, remote.view?.ready, remote.view?.latestSeq, remote.view?.turns.length, remote.view?.queue.length])

  /**
   * A question the other machine is waiting on is asked in this app's own dialog.
   *
   * It is the dialog the machine that runs the task asks the same question in,
   * with the same words, in the language of whoever has to decide — a
   * confirmation is not a different thing to read for having crossed a link.
   * Dismissing it is the answer "no", because a machine waiting on an answer is
   * told either way.
   */
  useEffect(() => {
    const approvals = showRemote ? remote.view?.approvals || [] : [],
      pending = approvals.find((approval) => approval.state === "pending"),
      answered = answeredRemoteApprovals.current,
      target = remote.open;
    // What the peer no longer asks about, this window no longer considers answered:
    // the peer's own reading of its questions is the truth, so one that comes back
    // is asked again.
    for (const id of [...answered]) if (!approvals.some((approval) => approval.approvalId === id && approval.state === "pending")) answered.delete(id);
    if (!pending || !target || answered.has(pending.approvalId)) return;
    const answer = (decision: "approve" | "deny") => () => {
      answered.add(pending.approvalId);
      void remote.command("task.approval.resolve", { taskId: target.taskId, approvalId: pending.approvalId, decision }, zh ? "回答没有送到那台机器" : "The answer did not reach the other machine");
    };
    const wording = pending.question?.kind === "revision.restart"
      ? restartQuestion(pending.question.laterMessages, pending.question.changedFiles, uiLanguage)
      : {
        title: pending.title,
        body: [pending.description, pending.risk].filter(Boolean).join(" "),
        label: zh ? "允许" : "Allow",
      };
    setConfirmAction({ title: wording.title, body: wording.body, label: wording.label, action: answer("approve"), cancel: answer("deny") });
  }, [showRemote, remote.open?.taskId, remote.view?.approvals, uiLanguage])

  useEffect(() => {
    const node = input.current;
    if (!node) return;
    node.style.height = "auto";
    node.style.height = `${Math.min(node.scrollHeight, 190)}px`;
    // One effect for both sides of a link: the box is the same box, and the draft
    // it is showing is whichever machine's. A remote draft that did not size it
    // kept three lines and scrolled, which reads as a composer that stopped
    // wrapping while somebody is writing a paragraph into it.
  }, [composerDraft]);
  // What a bottom panel has to clear is the composer's real height, not the
  // height it had before somebody pasted a paragraph into it.
  useEffect(() => {
    const node = dock.current;
    if (!node) return;
    const publish = () => {
      const height = Math.ceil(node.getBoundingClientRect().height);
      const previous = dockHeight.current;
      if (!height || height === previous) return;
      const feedNode = feed.current;
      // Whether the feed was following its end is read *before* the space the
      // box has to clear changes: the padding a taller box buys is itself the gap
      // the near-end test reads, so asked afterwards every growth looks like
      // somebody who had scrolled away — and the end stays where it was buried.
      const following = Boolean(feedNode) && Boolean(previous) && feedFollowsDockGrowth({
        mode: feedScrollMode.current,
        atEnd: feedIsNearEnd({
          scrollTop: feedNode!.scrollTop,
          scrollHeight: feedNode!.scrollHeight,
          clientHeight: feedNode!.clientHeight,
          threshold: feedScrollResumeThreshold,
        }),
      });
      dockHeight.current = height;
      document.documentElement.style.setProperty("--dock-height", `${height}px`);
      // A composer that just grew pushes the end of the conversation under itself
      // unless the feed, which was following that end, moves with it — otherwise
      // the last thing somebody was reading disappears behind the box they grew.
      if (!feedNode || !following) return;
      programmaticScrollTop.current = feedNode.scrollTop + (height - previous);
      feedNode.scrollTop = programmaticScrollTop.current;
      programmaticScrollTop.current = feedNode.scrollTop;
      feedLastScrollTop.current = feedNode.scrollTop;
    };
    publish();
    const observer = new ResizeObserver(publish);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  /**
   * The palette is dismissed by clicking away, not by typing.
   *
   * A keystroke in the composer is what asks for it again, and this reads the
   * draft the composer is actually showing — in Remote that is the other
   * machine's draft, not this window's own text. While it read `text`, one click
   * anywhere in the window latched the palette off for the rest of the session
   * and "/" offered nothing at all.
   */
  useEffect(() => {
    setSlashDismissed(false);
    setSlashIndex(0);
  }, [composerDraft]);
  useEffect(() => {
    if (slashIndex >= matchingCommands.length) setSlashIndex(Math.max(0, matchingCommands.length - 1));
  }, [matchingCommands.length, slashIndex]);
  useLayoutEffect(() => {
    const menu = slashMenu.current,
      selected = menu?.querySelector<HTMLElement>('[role="option"][aria-selected="true"]');
    if (!menu || !selected) return;
    const top = selected.offsetTop,
      bottom = top + selected.offsetHeight,
      viewportTop = menu.scrollTop,
      viewportBottom = viewportTop + menu.clientHeight;
    if (top < viewportTop + 4) menu.scrollTop = Math.max(0, top - 4);
    else if (bottom > viewportBottom - 4) menu.scrollTop = bottom - menu.clientHeight + 4;
  }, [slashIndex, matchingCommands.length]);
  useEffect(() => {
    if (attachmentPreview?.mode !== "image") return;
    const stage = imagePreviewStage.current;
    if (!stage) return;
    const fit = () => fitImageToStage();
    const frame = requestAnimationFrame(fit), observer = new ResizeObserver(fit);
    observer.observe(stage);
    return () => { cancelAnimationFrame(frame); observer.disconnect(); };
  }, [attachmentPreview?.attachment.id, attachmentPreview?.mode]);
  useLayoutEffect(() => {
    if (!searching) return;
    searchInput.current?.focus({ preventScroll: true });
    const focusFrame = requestAnimationFrame(() =>
      searchInput.current?.focus({ preventScroll: true }),
    );
    return () => cancelAnimationFrame(focusFrame);
  }, [searching]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "n") {
        e.preventDefault();
        newTask();
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setSearching(true);
        setSearchIndex(0);
        requestAnimationFrame(() => searchInput.current?.focus());
      }
      if ((e.metaKey || e.ctrlKey) && e.key === ",") {
        e.preventDefault();
        setShowSettings(true);
      }
      // The sidebar collapses to give the conversation the whole width, and comes
      // back the same way: one toggle the person can reach without aiming at the
      // rail. A plugin view keeps its own event stream, so nothing here can steal
      // this from an editor inside a view.
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarOpen((open) => !open);
      }
      if (e.key === "Escape") {
        if (showSettings) return;
        setSearching(false);
        setQuery("");
        setShowSettings(false);
        setShowEnvironment(false);
        closePluginView(currentId);
        setModelMenu(false);
        setProjectMenu(false);
        setRenameTarget(null);
        setSlashDismissed(true);
      }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [running, currentId, showSettings, openPluginViewId]);

  /** Refetch the view list for one package and swap its open views, so a reloaded or newly appeared package is live. */
  async function refreshPluginViewsForPackage(pluginId: string, nextSettings: Settings) {
    try {
      const views = await window.shun.pluginViews(nextSettings);
      pluginViewsRef.current = views;
      setPluginViews(views);
      setPluginViewRecents((recents) => prunePluginViewRecents(recents, views));
      const replacements = Object.entries(pluginViewSessionsRef.current)
        .filter(([, contribution]) => contribution.pluginId === pluginId);
      await Promise.all(replacements.map(async ([taskId, previous]) => {
        const target = tasksRef.current.find(item => item.id === taskId),
          view = views.find(item => item.pluginId === previous.pluginId && item.viewId === previous.viewId);
        if (!target || !view) {
          setPluginViewSessions((sessions) => {
            if (sessions[taskId]?.accessToken !== previous.accessToken) return sessions;
            void window.shun.closePluginView(previous.accessToken);
            const next = { ...sessions };
            delete next[taskId];
            return next;
          });
          return;
        }
        const replacement = await window.shun.openPluginView(
          { ...nextSettings, workspace: target.workspace },
          view.pluginId,
          view.viewId,
          target.workspace || "",
          target.id,
        );
        setPluginViewSessions((sessions) => {
          if (sessions[taskId]?.accessToken !== previous.accessToken) {
            void window.shun.closePluginView(replacement.accessToken);
            return sessions;
          }
          void window.shun.closePluginView(previous.accessToken);
          return { ...sessions, [taskId]: replacement };
        });
      }));
    } catch {
      notify({
        tone: "error",
        title: zh ? "插件更新未能应用" : "Plugin update was not applied",
        message: zh ? "仍在使用上一个可用版本，请再次点击“应用改动”。" : "The last working version is still active. Apply changes again.",
      });
    }
  }

  async function openPluginView(view: PluginViewDescriptor, target: Task | undefined = task, settingsOverride?: Settings, source: "user" | "assistant" = "user") {
    if (!target) return false;
    const dismissalKey = `${target.id}:${view.workspace === "none" ? "" : target.workspace}:${view.pluginId}:${view.viewId}`;
    if (source === "assistant" && dismissedPluginViews.current.has(dismissalKey)) return false;
    if (source === "user") dismissedPluginViews.current.delete(dismissalKey);
    if (view.workspace === "required" && !target.workspace) {
      notify({ tone: "info", title: zh ? "需要 Workspace" : "Workspace required", message: zh ? `${view.title} 只能在带 Workspace 的任务中打开。` : `${view.title} can only open in a task with a workspace.` });
      return false;
    }
    try {
      const contribution = await window.shun.openPluginView(settingsOverride || settingsForTask(target), view.pluginId, view.viewId, target.workspace || "", target.id);
      setPluginViewSessions((sessions) => {
        const previous = sessions[target.id];
        if (previous?.accessToken && previous.accessToken !== contribution.accessToken) void window.shun.closePluginView(previous.accessToken);
        return { ...sessions, [target.id]: contribution };
      });
      if (view.rail !== "transient") setPluginViewRecents((recents) => rememberPluginView(recents, target.workspace || "", view));
      return true;
    } catch (error) {
      notify({ tone: "error", title: zh ? `无法打开 ${view.title}` : `Could not open ${view.title}`, message: error instanceof Error ? error.message : String(error) });
      return false;
    }
  }

  function closeTerminalView() {
    const current = terminalView;
    setTerminalView(undefined);
    if (current) void window.shun.closePluginView(current.accessToken);
  }

  async function toggleTerminalView() {
    if (terminalView?.boundTaskId === currentId) {
      closeTerminalView();
      return;
    }
    if (!task?.workspace) {
      notify({ tone: "info", title: zh ? "需要 Workspace" : "Workspace required", message: zh ? "Terminal 会在当前 Workspace 路径中打开。" : "Terminal opens in the current workspace path." });
      return;
    }
    if (!terminalDescriptor) {
      notify({ tone: "error", title: zh ? "Terminal 不可用" : "Terminal unavailable", message: zh ? "内置 Terminal 插件尚未启用。" : "The built-in Terminal plugin is not enabled." });
      return;
    }
    try {
      const contribution = await window.shun.openPluginView(settingsForTask(task), terminalDescriptor.pluginId, terminalDescriptor.viewId, task.workspace, task.id);
      setTerminalView(previous => {
        if (previous) void window.shun.closePluginView(previous.accessToken);
        return contribution;
      });
    } catch (error) {
      notify({ tone: "error", title: zh ? "无法打开 Terminal" : "Could not open Terminal", message: error instanceof Error ? error.message : String(error) });
    }
  }

  async function presentPluginViewRequest(request: PluginViewRequest, source: "user" | "assistant" = "user") {
    // A view asked for while reading the other machine is opened there. It is the
    // same call and the same package, so it gets the same interface — the one the
    // package ships — rather than this app's second drawing of it.
    if (showRemote) return remote.openPluginView({ pluginId: request.pluginId, viewId: request.viewId, title: request.title });
    const view = pluginViewsRef.current.find(item => item.pluginId === request.pluginId && item.viewId === request.viewId);
    if (!view) {
      notify({
        tone: "info",
        title: request.title || (zh ? "插件视图不可用" : "Plugin view unavailable"),
        message: zh
          ? `${request.pluginName || request.pluginId} 已被移除、停用或权限已失效，请重新安装或启用插件。`
          : `${request.pluginName || request.pluginId} was removed, disabled, or lost permission. Reinstall or enable the plugin to open this view.`,
      });
      return false;
    }
    if (request.resource?.url && view.activation?.localEndpoints && task) return openBrowserPreview(request.resource.url, task, source === "assistant");
    return openPluginView(view, task, undefined, source);
  }

  function closePluginView(taskId: string) {
    if (!taskId) return;
    setPluginViewSessions((sessions) => {
      const current = sessions[taskId];
      if (!current) return sessions;
      dismissedPluginViews.current.add(`${taskId}:${current.boundWorkspace}:${current.pluginId}:${current.viewId}`);
      void window.shun.closePluginView(current.accessToken);
      const next = { ...sessions };
      delete next[taskId];
      return next;
    });
    setPluginFileSelections((current) => {
      if (!(taskId in current)) return current;
      const next = { ...current };
      delete next[taskId];
      return next;
    });
    setPluginResourceTargets((current) => {
      if (!(taskId in current)) return current;
      const next = { ...current };
      delete next[taskId];
      return next;
    });
  }

  async function openGitWorkbench() {
    const key = 'git-workbench:git-workbench.history';
    const installation = (settings.plugins || []).find(item => item.id === 'git-workbench');
    const gitPermissions = gitWorkbenchPermissions;
    const nextSettings = !installation || installation.enabled === false || gitPermissions.some(permission => !installation.permissions?.includes(permission))
      ? {
          ...settings,
          plugins: installation
            ? (settings.plugins || []).map(item => item.id === 'git-workbench' ? { ...item, enabled: true, permissions: gitPermissions } : item)
            : [...(settings.plugins || []), { id: 'git-workbench', enabled: true, permissions: gitPermissions }],
        }
      : settings;
    if (nextSettings !== settings) setSettings(() => nextSettings);
    const views = await window.shun.pluginViews(nextSettings), view = views.find(item => `${item.pluginId}:${item.viewId}` === key);
    if (view) await openPluginView(view, task, nextSettings);
  }
  async function openConversationLocalPath(path: string) {
    try {
      await window.shun.openLocalPath(path);
    } catch (error) {
      notify({ tone: "error", title: zh ? "无法打开文件" : "Could not open file", message: error instanceof Error ? error.message : String(error) });
    }
  }
  async function openBrowserPreview(urlValue: string, target: Task, automatic = false) {
    const url = browserPreviewUrl(urlValue);
    if (!url) {
      if (!automatic) notify({ tone: "error", title: zh ? "无法预览网页" : "Could not preview page", message: zh ? "Browser Preview 仅支持 HTTP / HTTPS 地址。" : "Browser Preview only supports HTTP(S) addresses." });
      return false;
    }
    try {
      if (!await window.shun.backgroundOwnsEndpoint(target.id, url)) {
        if (!automatic) notify({ tone: "error", title: zh ? "无法打开此任务的预览" : "Could not open this task's preview", message: zh ? "这个任务的预览服务已停止，或该端口正由其他项目使用。" : "This task's preview server has stopped, or another project is using this port." });
        return false;
      }
      const currentView = pluginViewSessionsRef.current[target.id];
      if (automatic && currentView && currentView.pluginId !== "browser-preview") return false;
      const resource = { url, requestId: uid() };
      if (currentView?.pluginId === "browser-preview" && currentView.viewId === "browser-preview.main") {
        setPluginResourceTargets((current) => ({ ...current, [target.id]: resource }));
        return true;
      }
      const views = await window.shun.pluginViews(settingsRef.current),
        view = views.find((item) => item.activation?.localEndpoints === true);
      if (!view || !await openPluginView(view, target, undefined, automatic ? "assistant" : "user")) return false;
      setPluginResourceTargets((current) => ({ ...current, [target.id]: resource }));
      return true;
    } catch (error) {
      if (!automatic) notify({ tone: "error", title: zh ? "无法预览网页" : "Could not preview page", message: error instanceof Error ? error.message : String(error) });
      return false;
    }
  }
  function toggleGitWorkbench() {
    const key = 'git-workbench:git-workbench.history';
    if (openPluginViewId === key) { closePluginView(currentId); return; }
    void openGitWorkbench();
  }
  useEffect(() => {
    const dismiss = (event: PointerEvent) => {
      const target = event.target as Element;
      if (!target.closest(".project-menu,.project-trigger,.crumb:not(.locked)")) {
        setProjectMenu(false);
        // A draft on the other machine opens the same project menu from the same
        // trigger, so the same click away from it closes it.
        setRemoteProjectMenu(false);
      }
      if (!target.closest(".item-menu,.item-menu-trigger")) setItemMenu("");
      if (!target.closest(".model-picker,.model-btn")) {
        setModelMenu(false);
        // The bar's model picker is one control in either mode: while Remote kept
        // its own menu state, clicking anywhere else left that menu open.
        remote.setModelMenu(false);
      }
      if (!target.closest(".slash-menu,.composer textarea"))
        setSlashDismissed(true);
    };
    addEventListener("pointerdown", dismiss);
    return () => removeEventListener("pointerdown", dismiss);
  }, []);
  useEffect(() => {
    if (!modelMenu) setShowOlderModels(false);
  }, [modelMenu]);
  useEffect(() => window.shun.onBrowserPreviewCommand((command) => {
    const open = pluginViewSessionsRef.current[command.taskId];
    if (open?.pluginId !== "browser-preview") return;
    setPluginResourceTargets((current) => ({
      ...current,
      [command.taskId]: { url: command.url, viewport: command.viewport, action: command.action, requestId: uid() },
    }));
  }), []);
  useEffect(() => setShowOlderModels(false), [settings.providerId]);
  useEffect(() => {
    const reserved = Object.fromEntries([...queueReservations.current].map((taskId) => [taskId, 'starting']));
    const next = nextRunnablePrompt(queued.filter(item => !taskActions.current.has(item.taskId) && !tasks.find(task => task.id === item.taskId)?.assistantPaused), { ...reserved, ...runningByTask });
    if (!next) return;
    const target = tasks.find((x) => x.id === next.taskId);
    if (!target) {
      setQueued((items) => items.filter((item) => item.id !== next.id));
      return;
    }
    queueReservations.current.add(next.taskId);
    if (runPrompt(next.text, target.turns, target, undefined, next.attachments || [], next.skill, undefined, { runId: uid(), messageId: next.id }, undefined, true)) {
      setQueued((items) => items.filter((item) => item.id !== next.id));
    } else queueReservations.current.delete(next.taskId);
  }, [runningByTask, queued, tasks]);
  useEffect(() => {
    for (const taskId of Object.keys(runningByTask)) queueReservations.current.delete(taskId);
  }, [runningByTask]);
  function update(id: string, fn: (task: Task) => Task) {
    setTasks((xs) => {
      const next = xs.map((x) => (x.id === id ? fn(x) : x));
      tasksRef.current = next;
      return next;
    });
  }
  function updateImmediately(id: string, fn: (task: Task) => Task) {
    tasksRef.current = tasksRef.current.map((item) => item.id === id ? fn(item) : item);
    setTasks((items) => items.map((item) => item.id === id ? fn(item) : item));
  }
  function setText(value: string, taskId = currentId) {
    setDraftByTask((drafts) => {
      if (value) return { ...drafts, [taskId]: value };
      if (!(taskId in drafts)) return drafts;
      const next = { ...drafts };
      delete next[taskId];
      return next;
    });
    update(taskId, (item) => ({
      ...item,
      draft: value || undefined,
    }));
  }
  /**
   * Hand the store what changed since this window last described itself.
   *
   * The store is one file holding every conversation, and this window is the only thing
   * that knows what belongs in it. Handing the whole of it back on every appended token
   * meant cloning and serializing a hundred megabytes to record one changed message, and
   * the main process then copied and serialized all of it again — the largest single cost
   * the app had. What is sent now is the tasks that changed, the order they are in, and
   * nothing else.
   *
   * Everything is sent when a window has described nothing yet, and when a store has
   * drifted away from this window's list and asks to be replaced in full.
   */
  async function saveState(options: { full?: boolean; tasks?: Task[]; currentId?: string; keepId?: string } = {}) {
    const settings = settingsRef.current,
      tasks = options.tasks || tasksRef.current,
      // A caller that is creating a task names it as the one the store must keep even
      // before it holds anything, which is what the request that just made it says.
      keepId = options.keepId || options.currentId || currentIdRef.current;
    let currentId = options.currentId || currentIdRef.current;
    const persisted = keepCurrentDraft(tasks, keepId, hasTaskContent);
    if (!persisted.some((task) => task.id === currentId)) currentId = persisted[0]?.id || "";
    const described = sentStore.current;
    const providerBase = sharedProviderView.current;
    const acknowledgeProviders = () => {
      if (sharedProviderView.current === providerBase) sharedProviderView.current = providerSettings(settings);
    };
    if (options.full || !described) {
      const state = stateForStorage(settings, tasks, currentId);
      await window.shun.save(state, providerBase);
      acknowledgeProviders();
      sentStore.current = { settings, currentId, tasks: new Map(state.tasks.map((task) => [task.id, task])) };
      return;
    }
    const order = persisted.map((task) => task.id),
      changed = persisted.map(storedTask).filter((task) => described.tasks.get(task.id) !== task),
      nextSettings = settings === described.settings ? undefined : { ...settings, autoCompact: true };
    if (!changed.length && !nextSettings && currentId === described.currentId) return;
    const outcome = await window.shun.save({
      kind: "delta",
      order,
      tasks: changed,
      ...(nextSettings ? { settings: nextSettings } : {}),
      currentId,
    }, providerBase);
    if (!outcome || outcome.ok) acknowledgeProviders();
    // A store that has drifted away from this window's list says so, and the answer is
    // everything, once — after which the two agree again.
    if (outcome && !outcome.ok) {
      sentStore.current = null;
      await saveState({ ...options, full: true });
      return;
    }
    for (const task of changed) described.tasks.set(task.id, task);
    const held = new Set(order);
    for (const id of [...described.tasks.keys()]) if (!held.has(id)) described.tasks.delete(id);
    described.settings = settings;
    described.currentId = currentId;
  }
  function onEvent(event: AgentEvent) {
    if (event.type === "title") {
      const pending = titleFallbacks.current.get(event.id),
        title = (event.text || "").trim();
      titleFallbacks.current.delete(event.id);
      if (pending && title)
        setTasks((items) =>
          items.map((item) =>
            item.id === pending.taskId && item.title === pending.title
              ? { ...item, title, updatedAt: Date.now() }
              : item,
          ),
        );
      return;
    }
    if (event.type === "delta") {
      deltas.current.set(
        event.id,
        (deltas.current.get(event.id) || "") + (event.text || ""),
      );
      if (!frame.current)
        frame.current = window.setTimeout(() => {
          const pending = new Map(deltas.current);
          deltas.current.clear();
          frame.current = 0;
          setTasks((xs) => applyPending(xs, pending));
        }, 50);
      return;
    }
    if (event.type === "reasoning") {
      const now = performance.now(),
        previous = reasoningHeartbeats.current.get(event.id) || 0;
      if (previous && now - previous < 1000) return;
      reasoningHeartbeats.current.set(event.id, now);
    }
    if (event.type === 'tool' && toolChangesSkillCatalog(event.tool)) {
      setSkillCatalogRevision((revision) => revision + 1);
    }
    if (event.type === 'tool' && event.tool?.state === 'done' && event.tool.pluginView?.disposition === 'suggest') {
      const target = tasksRef.current.find(item => item.turns.some(turn => turn.id === event.id));
      const open = target ? pluginViewSessionsRef.current[target.id] : undefined;
      if (open?.pluginId === event.tool.pluginView.pluginId && open.viewId === event.tool.pluginView.viewId) {
        event = { ...event, tool: { ...event.tool, pluginView: undefined } };
      }
    }
    if (event.type === 'tool' && event.tool?.state === 'done' && event.tool.pluginView?.disposition === 'open') {
      const target = tasksRef.current.find(item => item.turns.some(turn => turn.id === event.id));
      const request = event.tool.pluginView;
      if (target?.id === currentIdRef.current) {
        const view = pluginViewsRef.current.find(item => item.pluginId === request.pluginId && item.viewId === request.viewId);
        if (view?.launch.includes('assistant')) {
          if (request.resource?.url && view.activation?.localEndpoints) void openBrowserPreview(request.resource.url, target, true);
          else {
            const currentSettings = settingsRef.current;
            void openPluginView(view, target, { ...currentSettings, workspace: target.workspace, model: currentSettings.model }, "assistant");
          }
        }
      }
    }
    if (event.type === "tool" && event.tool?.state === "running") {
      const key = `${event.id}:${event.tool.id}`;
      if (!visibleRunningTools.current.has(key)) {
        visibleRunningTools.current.add(key);
      } else {
        pendingToolUpdates.current.set(key, event);
        if (!toolUpdateTimer.current) toolUpdateTimer.current = window.setTimeout(() => {
          const pending = [...pendingToolUpdates.current.values()];
          pendingToolUpdates.current.clear();
          toolUpdateTimer.current = 0;
          setTasks((items) => applyBufferedEvents(items, pending));
        }, 100);
        return;
      }
    }
    if (event.type === "tool" && event.tool) {
      const key = `${event.id}:${event.tool.id}`;
      visibleRunningTools.current.delete(key);
      pendingToolUpdates.current.delete(key);
    }
    if (
      event.type === "done" ||
      event.type === "cancelled" ||
      event.type === "error"
    ) {
      if (tasksRef.current.some((task) => task.id === currentId && task.turns.some((turn) => turn.id === event.id)))
        settlingScrollTurn.current = event.id;
      reasoningHeartbeats.current.delete(event.id);
      for (const key of visibleRunningTools.current)
        if (key.startsWith(`${event.id}:`)) visibleRunningTools.current.delete(key);
      for (const key of pendingToolUpdates.current.keys())
        if (key.startsWith(`${event.id}:`)) pendingToolUpdates.current.delete(key);
      if (!pendingToolUpdates.current.size && toolUpdateTimer.current) {
        window.clearTimeout(toolUpdateTimer.current);
        toolUpdateTimer.current = 0;
      }
    }
    const pending = new Map(deltas.current);
    deltas.current.clear();
    if (frame.current) window.clearTimeout(frame.current);
    frame.current = 0;
    setTasks((xs) =>
      applyPending(xs, pending).map((task) =>
        !task.turns.some((x) => x.id === event.id)
          ? task
          : event.type === "compacted"
            ? {
                ...task,
                summary: event.text,
                compactedAt: Math.max(0, task.turns.length - 8),
                updatedAt: Date.now(),
                turns: task.turns.map((turn) =>
                  turn.id === event.id ? settleTurnCompaction(turn) : turn,
                ),
              }
            : {
                ...task,
                updatedAt: Date.now(),
                turns: task.turns.map((x) =>
                  x.id === event.id ? applyEvent(x, event) : x,
                ),
              },
      ),
    );
  }
  async function recoverCompletedTask(taskId: string) {
    const target = tasksRef.current.find(task => task.id === taskId);
    if (!target) return;
    const recovered = await taskEventRecovery.recover(target);
    setTasks(items => {
      const replacements = new Map(recovered.task.turns.filter(turn => turn.completedAt).map(turn => [turn.id, turn]));
      const next = items.map(task => task.id === taskId ? { ...task, turns: task.turns.map(turn => replacements.get(turn.id) || turn) } : task);
      tasksRef.current = next;
      return next;
    });
  }
  function onTaskEvent(envelope: TaskEventEnvelope) {
    const payload = envelope.payload;
    if (payload.type === 'agent' && ['done', 'error', 'cancelled'].includes(payload.event.type)) {
      void recoverCompletedTask(envelope.taskId).catch(console.error);
    }
    if (payload.type !== 'request') return;
    setTasks((items) => {
      const next = applyRequestedTaskTurn(items, envelope);
      tasksRef.current = next;
      return next;
    });
    if (!payload.delivery) setRunningByTask((active) => ({ ...active, [envelope.taskId]: payload.runId }));
  }
  function onScheduleEvent(event: LocalScheduleEvent) {
    setSchedules((items) => {
      if (event.removedId) return items.filter((item) => item.id !== event.removedId);
      if (!event.schedule) return items;
      const next = items.some((item) => item.id === event.schedule!.id)
        ? items.map((item) => item.id === event.schedule!.id ? event.schedule! : item)
        : [event.schedule, ...items];
      return sortSchedules(next);
    });
  }
  function onBackgroundEvent(event: BackgroundEvent) {
    setBackgroundByTask((all) => {
      const items = all[event.task.sessionId] || [];
      const next = items.some((item) => item.id === event.task.id)
        ? items.map((item) => item.id === event.task.id ? event.task : item)
        : [event.task, ...items];
      return { ...all, [event.task.sessionId]: next };
    });
    if (event.type === 'output' && event.chunk) setBackgroundOutput((all) => ({
      ...all,
      [event.task.id]: [...(all[event.task.id] || []), event.chunk!].slice(-40),
    }));
  }
  /**
   * A task on the other machine is created in one of *its* projects, so the draft
   * carries that choice: the projects its own tasks use, or a folder walked to
   * over the link. The path is resolved over there — this machine never reads it.
   */
  function chooseRemoteWorkspace(path: string) {
    remote.chooseWorkspace(path);
    setRemoteProjectMenu(false);
  }
  function newTask(workspace?: string) {
    if (showRemote) {
      // In Remote the button means "start a new conversation over there": the
      // composer becomes the new task's first message. Pressed on one of that
      // machine's folders it also names the folder — the same promise the button
      // makes here, with the path resolved over there rather than on this Mac.
      remote.closeTask();
      if (workspace) remote.chooseWorkspace(workspace);
      setItemMenu("");
      return;
    }
    setShowPlugins(false);
    setShowSchedules(false);
    setShowRemote(false);
    const draft = latestUnsentTask(tasks, workspace);
    if (draft) {
      selectTask(draft);
      setShowArchived(false);
      setProjectMenu(false);
      setItemMenu("");
      setTimeout(() => input.current?.focus());
      return;
    }
    const next = makeTask(nextTaskWorkspace(workspace, task?.workspace, settings.workspace));
    setTasks((xs) => [next, ...xs.filter(hasTaskContent)]);
    setCurrentId(next.id);
    setShowArchived(false);
    setProjectMenu(false);
    setItemMenu("");
    feedScrollMode.current = 'follow-bottom';
    pendingScrollTurn.current = "";
    settlingScrollTurn.current = "";
    runLayoutTask.current = "";
    setTimeout(() => input.current?.focus());
  }
  /** A result opens its task and lands on the message that matched it. */
  function openSearchResult(task: Task, snippet?: TaskSearchSnippet) {
    selectTask(task);
    setQuery("");
    if (!snippet?.turnId) return;
    // Landing on one message means the feed stops following the tail.
    feedScrollMode.current = "free";
    pendingScrollTurn.current = snippet.turnId;
    revealSearchHit(task.id, snippet.turnId, snippet.toolId);
  }
  /**
   * The matched message may sit in history the feed has not rendered yet, and
   * that history expands a frame later, so the jump keeps retrying briefly
   * instead of giving up on the first miss.
   */
  function revealSearchHit(taskId: string, turnId: string, toolId?: string) {
    // The highlight goes up with the jump: it also expands the history the message may sit behind.
    markSearchHit({ taskId, turnId, toolId });
    const escapedTurn = CSS.escape(turnId), escapedTool = toolId ? CSS.escape(toolId) : "";
    const deadline = performance.now() + 1_500;
    const step = () => {
      const node = feed.current;
      if (!node) return;
      const anchor = (escapedTool && node.querySelector<HTMLElement>(`[data-tool-id="${escapedTool}"]`))
        || node.querySelector<HTMLElement>(`[data-turn-id="${escapedTurn}"]`);
      if (!anchor) {
        if (performance.now() < deadline) requestAnimationFrame(step);
        return;
      }
      const target = Math.max(0, node.scrollTop + anchor.getBoundingClientRect().top - node.getBoundingClientRect().top - feedAnchorGap);
      programmaticScrollTop.current = target;
      node.scrollTop = target;
      programmaticScrollTop.current = node.scrollTop;
      feedLastScrollTop.current = node.scrollTop;
      pendingScrollTurn.current = "";
    };
    requestAnimationFrame(step);
  }
  /** The highlight is a locating cue, not a state: it fades and forgets itself. */
  function markSearchHit(hit: { taskId: string; turnId: string; toolId?: string } | null) {
    window.clearTimeout(searchHitTimer.current);
    setSearchHit(hit);
    if (hit) searchHitTimer.current = window.setTimeout(() => setSearchHit(null), 4_000);
  }
  function selectTask(next: Task) {
    setShowPlugins(false);
    setShowSchedules(false);
    setShowRemote(false);
    revealSidebarTask(next);
    const activeRun = runningByTask[next.id] || "";
    setTasks((items) => items.filter((item) => item.id === next.id || hasTaskContent(item)));
    setCurrentId(next.id);
    setShowArchived(Boolean(next.archivedAt));
    setSearching(false);
    setItemMenu("");
    setSettings((value) => ({ ...value, workspace: next.workspace }));
    feedScrollMode.current = activeRun ? 'follow-stream' : 'follow-bottom';
    pendingScrollTurn.current = activeRun ? runningTurnAnchorId(next.turns, activeRun) : "";
    settlingScrollTurn.current = "";
    runLayoutTask.current = activeRun ? next.id : "";
  }
  function revealSidebarTask(next: Task) {
    if (!hasTaskMessages(next)) return;
    const pageSize = sidebarTaskPageSize(next.workspace), key = sidebarTaskGroupKey(next.workspace, Boolean(next.archivedAt)),
      peers = sortTasksForSidebar(
        tasksRef.current
          .filter(hasTaskMessages)
          .filter(task => Boolean(task.archivedAt) === Boolean(next.archivedAt) && task.workspace === next.workspace),
        runningByTask,
      ),
      index = peers.findIndex(task => task.id === next.id);
    if (index < pageSize) return;
    const needed = Math.ceil((index + 1) / pageSize) * pageSize;
    setSidebarTaskLimits(current => needed > (current[key] || pageSize) ? { ...current, [key]: needed } : current);
  }
  function isRunning(item: Task) {
    if (showRemote) return Boolean(remoteRunningByTask[item.id]);
    return taskRunIsActive(runningByTask, item.id);
  }
  function hasRunningBackground(item: Task) {
    return taskHasActiveBackground(backgroundByTask[item.id] || []);
  }
  function commitTasks(next: Task[], selectedId?: string) {
    if (!next.length) next = [makeTask(settings.workspace || "")];
    tasksRef.current = next;
    setTasks(next);
    const ids = new Set(next.map((task) => task.id));
    setDraftByTask((drafts) => Object.fromEntries(Object.entries(drafts).filter(([id]) => ids.has(id))));
    setPendingAttachmentsByTask((attachments) => Object.fromEntries(Object.entries(attachments).filter(([id]) => ids.has(id))));
    setSelectedSkillByTask((skills) => Object.fromEntries(Object.entries(skills).filter(([id]) => ids.has(id))));
    setRunningByTask((runs) => Object.fromEntries(Object.entries(runs).filter(([id]) => ids.has(id))));
    setBackgroundByTask((processes) => Object.fromEntries(Object.entries(processes).filter(([id]) => ids.has(id))));
    setPluginViewSessions((sessions) => {
      for (const [id, view] of Object.entries(sessions)) if (!ids.has(id)) void window.shun.closePluginView(view.accessToken);
      return Object.fromEntries(Object.entries(sessions).filter(([id]) => ids.has(id)));
    });
    setQueued((queue) =>
      queue.filter((item) => next.some((task) => task.id === item.taskId)),
    );
    const selected =
      (selectedId ? next.find((x) => x.id === selectedId) : undefined) ||
      next.find(
        (x) => x.id === currentId && Boolean(x.archivedAt) === showArchived,
      ) ||
      next.find((x) => Boolean(x.archivedAt) === showArchived) ||
      next[0];
    if (selected) {
      setCurrentId(selected.id);
      setShowArchived(Boolean(selected.archivedAt));
    } else setCurrentId("");
    setItemMenu("");
  }
  /** Run a task action against the machine that owns the task. */
  async function remoteTaskAction(kind: string, taskId: string, payload: Record<string, unknown> = {}) {
    setItemMenu("");
    setTaskMenuPosition(null);
    const done = await remote.command(kind, { taskId, ...payload });
    if (done) await remote.loadTasks(remote.active?.id || "", true);
    return done;
  }
  async function withTaskAction(id: string, change: () => void, cleanup: () => Promise<unknown> = async () => {}) {
    try {
      return await taskActions.current.run(id, async () => {
        setQueued((items) => items.filter((item) => item.taskId !== id));
        change();
        if (tasksRef.current.find(task => task.id === id)?.conversationSource === 'service') await window.shunHost.call('task.stop', { taskId: id });
        else await window.shun.stopTask(id);
      }, cleanup);
    } catch (error) {
      notify({ tone: "error", title: zh ? "无法完成任务操作" : "Could not complete task action", message: error instanceof Error ? error.message : String(error) });
      return false;
    }
  }
  function commitTaskExit(updated: Task[], id: string, workspace: string) {
    if (id !== currentIdRef.current) {
      commitTasks(updated, currentIdRef.current);
      return;
    }
    const next = makeTask(workspace);
    commitTasks([next, ...updated.filter(hasTaskContent)], next.id);
    setShowArchived(false);
    setProjectMenu(false);
    setItemMenu("");
    feedScrollMode.current = 'follow-bottom';
    pendingScrollTurn.current = "";
    settlingScrollTurn.current = "";
    runLayoutTask.current = "";
    setTimeout(() => input.current?.focus());
  }
  async function archiveLocalTask(id: string, archived: boolean) {
    return withTaskAction(id, () => {
      const item = tasksRef.current.find((x) => x.id === id);
      if (!item) return;
      const updated = tasksRef.current.map((x) => x.id === id
        ? { ...x, archivedAt: archived ? Date.now() : undefined, updatedAt: Date.now() }
        : x);
      if (archived) commitTaskExit(updated, id, item.workspace);
      else commitTasks(updated, currentIdRef.current);
    });
  }
  async function archiveTask(id: string, archived: boolean) {
    setItemMenu("");
    setTaskMenuPosition(null);
    if (showRemote) {
      const wasOpen = remote.open?.taskId === id;
      if (archived && wasOpen) remote.closeTask();
      await remoteTaskAction(archived ? "task.archive" : "task.restore", id);
      return;
    }
    await archiveLocalTask(id, archived);
  }
  async function removeLocalTask(id: string) {
    const shared = tasksRef.current.find(item => item.id === id);
    if (shared?.conversationSource === 'service') {
      try {
        await window.shunHost.call('task.stop', { taskId: id });
        await window.shunHost.call('task.delete', { taskId: id });
        commitTaskExit(tasksRef.current.filter(item => item.id !== id), id, shared.workspace);
        return true;
      } catch (error) { notify({ tone: 'error', title: 'Could not delete conversation', message: String(error) }); return false; }
    }
    return withTaskAction(id, () => {
      const item = tasksRef.current.find((x) => x.id === id);
      if (!item) return;
      commitTaskExit(tasksRef.current.filter((x) => x.id !== id), id, item.workspace);
    }, () => window.shun.deleteTaskData(id));
  }
  function deleteTask(id: string) {
    if (showRemote) {
      const item = remoteSidebarTasks.find((task) => task.id === id);
      const title = item?.title || id;
      // Deleting a task on another machine is the same decision as deleting one
      // here, so it is asked the same way: this app's own dialog rather than
      // whatever the platform puts on screen, which cannot say what Shun is
      // about to do or what it leaves alone.
      const wasOpen = remote.open?.taskId === id;
      setItemMenu("");
      setTaskMenuPosition(null);
      setConfirmAction({
        title: zh ? "删除任务？" : "Delete task?",
        body: zh
          ? `“${title}”会在那台机器上被删除；它的对话记录与附件不再保留。这台电脑上的文件不受影响。`
          : `Deletes “${title}” on the other machine, with its conversation and attachments. Files on this Mac are not affected.`,
        label: zh ? "删除任务" : "Delete task",
        action: async () => {
          if (wasOpen) remote.closeTask();
          await remoteTaskAction("task.delete", id);
        },
      });
      return;
    }
    const item = tasksRef.current.find((x) => x.id === id);
    if (!item) return;
    setItemMenu("");
    setTaskMenuPosition(null);
    setConfirmAction({
      title: zh ? "删除任务？" : "Delete task?",
      body: zh
        ? `“${item.title}”的任务记录、附件和缓存将被删除；本地文件不受影响。`
        : `Deletes “${item.title}”, its attachments, and cached data. Local files are not affected.`,
      label: zh ? "删除任务" : "Delete task",
      action: async () => { await removeLocalTask(id); },
    });
  }
  function beginRename(item: { id: string; title?: string }) {
    setItemMenu("");
    setRenameTarget({ id: item.id, value: item.title || "" });
  }
  function commitRename() {
    if (!renameTarget) return;
    const title = renameTarget.value.trim();
    if (title && showRemote) {
      const target = renameTarget;
      setRenameTarget(null);
      void remoteTaskAction("task.rename", target.id, { title: title.slice(0, 120) });
      return;
    }
    if (title && tasksRef.current.find(task => task.id === renameTarget.id)?.conversationSource === 'service') {
      void window.shunHost.call('task.rename', { taskId: renameTarget.id, title }).catch(error => notify({ tone: 'error', title: 'Could not rename', message: String(error) }));
    }
    if (title)
      update(renameTarget.id, (item) => ({
        ...item,
        title: title.slice(0, 120),
        updatedAt: Date.now(),
      }));
    setRenameTarget(null);
  }
  function archiveProject(workspace: string, archived: boolean) {
    const members = tasks.filter((x) => x.workspace === workspace);
    if (!members.length || members.some(isRunning)) return;
    commitTasks(
      tasks.map((x) =>
        x.workspace === workspace
          ? {
              ...x,
              archivedAt: archived ? Date.now() : undefined,
              updatedAt: Date.now(),
            }
          : x,
      ),
    );
  }
  function deleteProject(workspace: string) {
    const members = tasks.filter((x) => x.workspace === workspace);
    if (!members.length || members.some(isRunning)) return;
    const backgroundOwner = members.find(hasRunningBackground);
    if (backgroundOwner) {
      setItemMenu("");
      selectTask(backgroundOwner);
      setShowEnvironment(true);
      notify({ tone: "info", title: zh ? "请先停止后台程序" : "Stop background processes first", message: zh ? "该项目仍有后台程序正在运行。" : "This project still owns an active background process." });
      return;
    }
    const name = workspaceLabel(workspace);
    setItemMenu("");
    setTaskMenuPosition(null);
    setConfirmAction({
      title: zh ? `从 Shun 中删除 ${name}？` : `Delete ${name} from Shun?`,
      body: zh
        ? `将删除 ${members.length} 条任务记录、附件和缓存；项目文件不受影响。`
        : `Deletes ${members.length} task record${members.length === 1 ? "" : "s"}, attachments, and cached data. Project files are not affected.`,
      label: zh ? "删除项目记录" : "Delete project records",
      action: () => {
        commitTasks(tasks.filter((x) => x.workspace !== workspace));
        void Promise.all(members.map((item) => window.shun.deleteTaskData(item.id))).catch((error) => {
          notify({ tone: "error", title: zh ? "部分项目缓存数据未能移除" : "Some cached project data could not be removed", message: error instanceof Error ? error.message : String(error) });
        });
      },
    });
  }
  function setDraftWorkspace(path: string) {
    if (isTaskWorkspaceLocked(task)) return;
    setSettings((x) => ({ ...x, workspace: path }));
    update(currentId, (x) => ({
      ...x,
      workspace: path,
      updatedAt: Date.now(),
    }));
    setProjectMenu(false);
    setProjectQuery("");
  }
  function detachWorkspace() {
    if (!task?.workspace || isTaskWorkspaceLocked(task)) return;
    setSettings((value) => ({ ...value, workspace: "" }));
    update(currentId, (item) => ({
      ...item,
      workspace: "",
      updatedAt: Date.now(),
    }));
    setProjectMenu(false);
    setProjectQuery("");
  }
  async function chooseWorkspace() {
    if (isTaskWorkspaceLocked(task)) return;
    const path = await window.shun.chooseWorkspace();
    if (path) setDraftWorkspace(path);
  }
  async function relocateCurrentWorkspace() {
    const previous = task?.workspace;
    if (!previous || running || relocatingWorkspace) return;
    const members = tasksRef.current.filter((item) => item.workspace === previous);
    setRelocatingWorkspace(true);
    try {
      const path = await window.shun.relocateWorkspace(members.map((item) => item.id));
      if (!path) return;
      const now = Date.now(), next = tasksRef.current.map((item) => item.workspace === previous ? { ...item, workspace: path, updatedAt: now } : item);
      commitTasks(next, currentId);
      if (settingsRef.current.workspace === previous) setSettings((current) => ({ ...current, workspace: path }));
      setUnavailableWorkspaces((current) => {
        const updated = { ...current };
        delete updated[previous];
        delete updated[path];
        return updated;
      });
      setWorkspaceReviews({});
      setRepository(null);
    } catch (error) {
      notify({
        tone: "error",
        title: zh ? "无法重新定位 Workspace" : "Could not relocate workspace",
        message: error instanceof Error ? error.message : String(error),
      });
    } finally {
      setRelocatingWorkspace(false);
    }
  }
  function rememberAttachments(items: AttachmentRef[], targetId = currentId) {
    if (!items.length) return;
    update(targetId, (item) => ({ ...item, attachments: [...(item.attachments || []), ...items.filter(next => !(item.attachments || []).some(existing => existing.id === next.id))], updatedAt: Date.now() }));
    setPendingAttachmentsByTask((pending) => ({ ...pending, [targetId]: [...(pending[targetId] || []), ...items.filter(next => !(pending[targetId] || []).some(existing => existing.id === next.id))] }));
  }
  async function chooseAttachments() {
    if (!task) return;
    try { rememberAttachments(await window.shun.chooseAttachments(task.id)); }
    catch (error) { notify({ tone: "error", title: zh ? "无法添加文件" : "Could not attach files", message: error instanceof Error ? error.message : String(error) }); }
  }
  async function importDroppedAttachments(files: File[]) {
    if (!task) return;
    const paths = files.map(file => window.shun.pathForFile(file)).filter(Boolean);
    if (!paths.length) return;
    try { rememberAttachments(await window.shun.importAttachments(task.id, paths)); }
    catch (error) { notify({ tone: "error", title: zh ? "无法添加文件" : "Could not attach files", message: error instanceof Error ? error.message : String(error) }); }
  }
  async function importClipboardImages(files: File[]) {
    if (!task) return;
    const images = files.filter((file) => file.type.startsWith("image/"));
    if (!images.length) return;
    const stamp = new Date().toISOString().replace(/[:.]/g, "-");
    try {
      const payload = await Promise.all(images.map(async (file, index) => ({
        name: file.name || `Screenshot-${stamp}${index ? `-${index + 1}` : ""}.${file.type.split("/")[1]?.replace("jpeg", "jpg") || "png"}`,
        data: await file.arrayBuffer(),
      })));
      rememberAttachments(await window.shun.importAttachmentData(task.id, payload));
    } catch (error) {
      notify({ tone: "error", title: zh ? "无法粘贴图片" : "Could not paste image", message: error instanceof Error ? error.message : String(error) });
    }
  }
  /**
   * Something was pasted into the composer.
   *
   * The clipboard is only readable while the event is dispatching, so whatever
   * it carries is taken here and handed on — never looked at after an await,
   * which is where it would already be gone. Text pastes are left alone: they
   * belong to the field.
   */
  function pasteIntoComposer(event: ClipboardEvent) {
    const clipboard = event.clipboardData;
    if (!clipboard) return;
    const files = Array.from(clipboard.items)
      .filter((item) => item.kind === "file")
      .map((item) => item.getAsFile())
      .filter((file): file is File => Boolean(file));
    if (!files.length) return;
    // One rule on both sides of a link: the clipboard is read for a picture, and
    // anything else is left to the field to paste. A file with a place on this
    // disk is attached by dropping it or by choosing it, which is also what the
    // machine that runs the message offers.
    const images = files.filter((file) => file.type.startsWith("image/"));
    if (!images.length) return;
    if (!clipboard.getData("text/plain")) event.preventDefault();
    if (showRemote) void remote.attachFilesFrom(images);
    else void importClipboardImages(images);
  }
  async function removePendingAttachment(item: AttachmentRef) {
    setPendingAttachmentsByTask((pending) => ({ ...pending, [currentId]: (pending[currentId] || []).filter(existing => existing.id !== item.id) }));
    const used = task?.turns.some(turn => turn.attachments?.some(existing => existing.id === item.id));
    if (!used) {
      update(currentId, (current) => ({ ...current, attachments: (current.attachments || []).filter(existing => existing.id !== item.id), updatedAt: Date.now() }));
      await window.shun.removeAttachment(currentId, item.id);
    }
  }
  function resetImageViewport() {
    imagePan.current = null;
    imageClickSuppressed.current = false;
    setImagePanning(false);
    setImageViewport(initialImageViewport);
  }
  function fitImageToStage() {
    const stage = imagePreviewStage.current,
      image = imagePreviewImage.current;
    if (!stage || !image?.naturalWidth || !image.naturalHeight) return;
    const style = getComputedStyle(stage),
      availableWidth = Math.max(1, stage.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0)),
      availableHeight = Math.max(1, stage.clientHeight - (parseFloat(style.paddingTop) || 0) - (parseFloat(style.paddingBottom) || 0)),
      ratio = Math.min(1, availableWidth / image.naturalWidth, availableHeight / image.naturalHeight),
      width = Math.max(1, Math.floor(image.naturalWidth * ratio)),
      height = Math.max(1, Math.floor(image.naturalHeight * ratio));
    setImageFit((current) => current.width === width && current.height === height ? current : { width, height });
    setImageViewport((current) => {
      if (current.zoom <= 1) return initialImageViewport;
      const maxX = Math.max(0, (width * current.zoom - stage.clientWidth) / 2),
        maxY = Math.max(0, (height * current.zoom - stage.clientHeight) / 2);
      return { ...current, x: Math.max(-maxX, Math.min(maxX, current.x)), y: Math.max(-maxY, Math.min(maxY, current.y)) };
    });
  }
  function clampImageViewport(next: ImageViewport): ImageViewport {
    const stage = imagePreviewStage.current,
      image = imagePreviewImage.current;
    if (!stage || !image || next.zoom <= 1) return next.zoom <= 1 ? initialImageViewport : next;
    const maxX = Math.max(0, (image.offsetWidth * next.zoom - stage.clientWidth) / 2),
      maxY = Math.max(0, (image.offsetHeight * next.zoom - stage.clientHeight) / 2);
    return { zoom: next.zoom, x: Math.max(-maxX, Math.min(maxX, next.x)), y: Math.max(-maxY, Math.min(maxY, next.y)) };
  }
  function zoomImageBy(factor: number, clientX?: number, clientY?: number) {
    setImageViewport((current) => {
      const zoom = Math.max(1, Math.min(maxImageZoom, current.zoom * factor));
      if (zoom === 1) return initialImageViewport;
      const ratio = zoom / current.zoom,
        stage = imagePreviewStage.current;
      let x = current.x * ratio,
        y = current.y * ratio;
      if (stage && clientX !== undefined && clientY !== undefined) {
        const rect = stage.getBoundingClientRect(),
          localX = clientX - rect.left - rect.width / 2,
          localY = clientY - rect.top - rect.height / 2;
        x = localX - (localX - current.x) * ratio;
        y = localY - (localY - current.y) * ratio;
      }
      return clampImageViewport({ zoom, x, y });
    });
  }
  function beginImagePan(event: PointerEvent) {
    if (event.button !== 0 || imageViewport.zoom <= 1) return;
    event.preventDefault();
    imageClickSuppressed.current = false;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    imagePan.current = { pointerId: event.pointerId, startX: event.clientX, startY: event.clientY, originX: imageViewport.x, originY: imageViewport.y };
    setImagePanning(true);
  }
  function moveImagePan(event: PointerEvent) {
    const pan = imagePan.current;
    if (!pan || pan.pointerId !== event.pointerId) return;
    if (Math.abs(event.clientX - pan.startX) > 3 || Math.abs(event.clientY - pan.startY) > 3) imageClickSuppressed.current = true;
    setImageViewport((current) => clampImageViewport({ ...current, x: pan.originX + event.clientX - pan.startX, y: pan.originY + event.clientY - pan.startY }));
  }
  function closeImagePreviewFromBlank(event: MouseEvent) {
    if (event.target !== event.currentTarget) return;
    if (imageClickSuppressed.current) { imageClickSuppressed.current = false; return; }
    closeAttachmentPreview();
  }
  function endImagePan(event: PointerEvent) {
    if (imagePan.current?.pointerId !== event.pointerId) return;
    const closeBlank = event.type === 'pointerup' && event.target === event.currentTarget && !imageClickSuppressed.current;
    imagePan.current = null;
    setImagePanning(false);
    if (closeBlank) closeAttachmentPreview();
  }
  async function openAttachmentPreview(item: AttachmentRef, page = 1) {
    if (!attachmentCanPreview(item)) return false;
    const request = ++attachmentPreviewRequest.current;
    previewSelection.current = { item };
    resetImageViewport();
    setImageFit(initialImageFit);
    setPreviewImage(item.kind === "image");
    setPreviewLoading(true);
    try {
      const preview = await window.shun.previewAttachment(item.taskId, item.id, page, "display");
      if (request === attachmentPreviewRequest.current) setAttachmentPreview(preview);
      return true;
    }
    catch (error) { notify({ tone: "error", title: zh ? "无法预览文件" : "Could not preview file", message: error instanceof Error ? error.message : String(error) }); return false; }
    finally { if (request === attachmentPreviewRequest.current) setPreviewLoading(false); }
  }
  /**
   * Escape leaves the viewer, whatever it is showing.
   *
   * The viewer is the whole window, and the only visible way out is one button in
   * a corner: a picture that has to be aimed at before it can be left is a dialog
   * that stopped answering the key every other surface answers. It closes the way
   * it opened — including while the picture is still on its way, which is when
   * somebody who opened the wrong one wants out most.
   */
  useEffect(() => {
    if (!attachmentPreview && !previewLoading) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        closeAttachmentPreview();
      } else if (previewImage && !event.altKey && !event.ctrlKey && !event.metaKey && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
        event.preventDefault();
        event.stopImmediatePropagation();
        navigatePreviewImage(event.key === "ArrowLeft" ? -1 : 1);
      }
    };
    addEventListener("keydown", onKeyDown, true);
    return () => removeEventListener("keydown", onKeyDown, true);
  }, [attachmentPreview, previewLoading, previewImage]);
  function navigatePreviewImage(direction: number) {
    const selection = previewSelection.current;
    if (!selection) return;
    if ('desktopId' in selection) {
      const images = remotePreviewImages.current;
      const index = images.findIndex(item => item.id === selection.item.id);
      const next = index >= 0 ? images[index + direction] : undefined;
      if (next) void openRemoteAttachmentPreview(selection.desktopId, selection.taskId, next);
    } else {
      const owner = tasksRef.current.find(task => task.id === selection.item.taskId);
      const images = conversationImages(owner?.turns || []);
      const index = images.findIndex(item => item.id === selection.item.id);
      const next = index >= 0 ? images[index + direction] : undefined;
      if (next) void openAttachmentPreview(next);
    }
  }
  function closeAttachmentPreview() {
    attachmentPreviewRequest.current += 1;
    previewSelection.current = null;
    remotePreviewImages.current = [];
    resetImageViewport();
    setAttachmentPreview(null);
    setPreviewImage(false);
    setPreviewLoading(false);
  }
  /**
   * One image from the other machine, opened in this app's own viewer.
   *
   * The bytes come over the link and the picture is drawn by the same dialog a
   * local attachment opens in, so zooming, panning and closing behave the way
   * they do everywhere else. The viewer holds nothing but the picture: what is
   * done with the file itself — copy it, save it — is offered from the picture,
   * and reaches over the link the way the picture did.
   */
  async function openRemoteAttachmentPreview(desktopId: string, taskId: string, attachment: RemoteAttachment) {
    const previous = previewSelection.current;
    const sameConversation = previous && 'desktopId' in previous && previous.desktopId === desktopId && previous.taskId === taskId;
    const request = ++attachmentPreviewRequest.current;
    previewSelection.current = { item: attachment, desktopId, taskId };
    if (!sameConversation) {
      remotePreviewImages.current = conversationImages(remote.view?.turns || []);
      void window.shun.requestRemoteDesktop(desktopId, "task.images", { taskId }).then(result => {
        const selection = previewSelection.current;
        if (selection && 'desktopId' in selection && selection.desktopId === desktopId && selection.taskId === taskId) {
          remotePreviewImages.current = (result as { images: RemoteAttachment[] }).images;
        }
      }).catch(() => {});
    }
    resetImageViewport();
    setImageFit(initialImageFit);
    setPreviewImage(attachment.kind === "image");
    setPreviewLoading(true);
    try {
      const preview = await window.shun.requestRemoteDesktop(desktopId, "attachment.preview", { taskId, attachmentId: attachment.id }) as { mimeType: string; data: string; width?: number; height?: number };
      if (request !== attachmentPreviewRequest.current) return;
      setAttachmentPreview({
        attachment: {
          id: attachment.id,
          taskId,
          name: attachment.name,
          mimeType: attachment.mimeType || "image/png",
          kind: attachment.kind === "media" ? "unknown" : attachment.kind,
          size: attachment.sizeBytes || 0,
          sha256: "",
          createdAt: Date.now(),
          capabilities: {},
        },
        mode: "image",
        mimeType: preview.mimeType,
        data: preview.data,
        ...(preview.width ? { width: preview.width } : {}),
        ...(preview.height ? { height: preview.height } : {}),
        remote: { desktopId, taskId, attachmentId: attachment.id },
      });
    } catch (error) {
      notify({ tone: "error", title: zh ? "无法打开这张图片" : "Could not open this image", message: error instanceof Error ? error.message : String(error) });
    } finally {
      if (request === attachmentPreviewRequest.current) setPreviewLoading(false);
    }
  }
  /**
   * The two things anyone does with a picture, offered from the picture.
   *
   * There is no toolbar for them on either side of a link: a picture is opened
   * to be looked at, and what it is turned into afterwards is the same two
   * actions whether the file is on this machine or on the other one.
   */
  function showAttachmentImageMenu() {
    const preview = attachmentPreview;
    if (!preview || preview.mode !== "image") return;
    if (preview.remote) window.shun.showRemoteAttachmentImageMenu(preview.remote.desktopId, preview.remote.taskId, preview.remote.attachmentId);
    else window.shun.showAttachmentImageMenu(preview.attachment.taskId, preview.attachment.id);
  }
  function settingsForTask(target: Task): Settings {
    return taskModelSettings(settingsRef.current, target);
  }
  function runPrompt(
    prompt: string,
    base = turns,
    target = task,
    replay?: { history: Turn[]; evidence: Turn[] },
    attached: AttachmentRef[] = pendingAttachmentsByTask[target?.id || ""] || [],
    skill?: SkillState,
    action?:
      | { kind: "interrupt" }
      | { kind: "revision"; targetMessageId: string; revisedFromId: string },
    identity?: { runId: string; messageId: string },
    acceptance?: (result: Promise<{ accepted: boolean }>) => void,
    fromQueue = false,
  ) {
    if (target && taskActions.current.has(target.id)) return false;
    if ((!prompt.trim() && !attached.length) || (!action && runningByTask[target?.id || ""]) || !target) return false;
    if (target.conversationSource === 'service') {
      if (action || replay || skill) {
        notify({ tone: 'error', title: 'Could not send', message: 'Editing or retrying a shared turn is not available yet. Send a follow-up instead.' });
        return false;
      }
      const originalDraft = prompt;
      setText('', target.id);
      setRunningByTask(active => ({ ...active, [target.id]: 'sending' }));
      void window.shunHost.call('task.send', { taskId: target.id, text: prompt, desktopAttachments: attached.map(item => item.id) }).then(result => {
        setRunningByTask(active => ({ ...active, [target.id]: result.runId }));
        setPendingAttachmentsByTask(items => ({ ...items, [target.id]: [] }));
      }).catch(error => {
        if (!tasksRef.current.find(item => item.id === target.id)?.draft) setText(originalDraft, target.id);
        setRunningByTask(active => { const next = { ...active }; delete next[target.id]; return next; });
        notify({ tone: 'error', title: 'Could not send', message: error instanceof Error ? error.message : String(error) });
      });
      return true;
    }
    if (target.workspace && unavailableWorkspaces[target.workspace]) {
      if (target.id === currentId) notify({
        tone: "error",
        title: zh ? "Workspace 已移动或删除" : "Workspace moved or deleted",
        message: zh ? "请先重新定位文件夹。" : "Relocate the folder before continuing.",
      });
      return false;
    }
    const cleanup = taskCleanup.current.get(target.id);
    if (cleanup) {
      void cleanup.then(() => runPrompt(prompt, base, target, replay, attached, skill, action, identity)).catch((error) => {
        notify({ tone: "error", title: "Task cleanup did not finish", message: error instanceof Error ? error.message : String(error) });
      });
      return true;
    }
    const taskSettings = settingsForTask(target);
    if (!settings.providers.length || !settings.endpoint.trim() || !taskSettings.model.trim()) {
      setShowSettings(true);
      return false;
    }
    const generateTitle = !replay && target.title === "New task" && !base.some((turn) => turn.role === "user"),
      fallbackTitle = (prompt.trim() || attached.map(item => item.name).join(', ')).replace(/\s+/g, " ").slice(0, 46),
      runId = identity?.runId || uid(),
      now = Date.now(),
      userId = replay ? "" : identity?.messageId || uid(),
      conversation = replay?.history || base,
      evidence = replay?.evidence || base,
      next: Turn[] = replay
        ? [
            ...base,
            {
              id: runId,
              role: "assistant",
              content: "",
              phase: "Thinking",
              startedAt: now,
              lastActivityAt: now,
              lastProgressAt: now,
            },
          ]
        : [
            ...base,
            {
              id: userId,
              role: "user",
              content: prompt.trim(),
              attachments: attached,
              ...(skill ? { skillId: skill.id } : {}),
              ...(action?.kind === "revision" ? { revisedFromId: action.revisedFromId } : {}),
            },
            {
              id: runId,
              role: "assistant",
              content: "",
              phase: "Thinking",
              startedAt: now,
              lastActivityAt: now,
              lastProgressAt: now,
            },
          ];
    if (generateTitle)
      titleFallbacks.current.set(runId, { taskId: target.id, title: fallbackTitle });
    runTasks.current.set(runId, target.id);
    if (target.id === currentId) {
      feedScrollMode.current = 'follow-stream';
      pendingScrollTurn.current = userId || runId;
      runLayoutTask.current = target.id;
    }
    updateImmediately(target.id, (x) => ({
      ...x,
      title:
        generateTitle && x.title === "New task"
          ? fallbackTitle
          : x.title,
      turns: next,
      awaitingFirstRemoteMessage: undefined,
      ...(action?.kind === "revision" ? { summary: undefined, compactedAt: undefined } : {}),
      updatedAt: Date.now(),
    }));
    if (target.id === currentId) setText("");
    setPendingAttachmentsByTask((pending) => ({ ...pending, [target.id]: [] }));
    setRunningByTask((active) => ({ ...active, [target.id]: runId }));
    const skillInvocationName = skill?.origin === "plugin" ? skill.id : skill?.name,
      requestText = skillInvocationName ? `/skill:${skillInvocationName} ${prompt.trim()}`.trim() : prompt.trim();
    if (skill) setSelectedSkillByTask((selected) => {
      if (selected[target.id]?.id !== skill.id) return selected;
      const next = { ...selected };
      delete next[target.id];
      return next;
    });
    const request = {
      id: runId,
      taskId: target.id,
      resumePaused: !fromQueue,
      messageId: userId || undefined,
      text: requestText,
      attachments: attached,
      history: conversation
        .filter((x) => x.content)
        .map(({ role, content }) => ({ role, content })),
      settings: taskSettings,
      capabilities: skill ? { ...target.capabilities, skillIds: [skill.id] } : target.capabilities,
      ...(generateTitle ? { generateTitle: true } : {}),
      summary: action?.kind === "revision" ? undefined : target.summary,
      compactedAt: action?.kind === "revision" ? undefined : target.compactedAt,
      ...(action?.kind === "revision" ? { revision: { targetMessageId: action.targetMessageId } } : {}),
      web: webHistory(evidence),
      ...(replay || hasContinuationState(evidence)
        ? { resume: { ...resumeHistory(evidence), intent: replay ? "retry" as const : "followup" as const } }
        : {}),
    };
    if (action?.kind === "interrupt") {
      void window.shun.interrupt(request).catch((error) => {
        setRunningByTask((active) => finishTaskRun(active, runId));
        onEvent({ id: runId, type: "error", text: error instanceof Error ? error.message : String(error) });
        notify({ tone: "error", title: zh ? "无法立即发送" : "Could not send now", message: error instanceof Error ? error.message : String(error) });
      });
    } else if (action?.kind === "revision") {
      void window.shun.revise(request).catch((error) => {
        setRunningByTask((active) => finishTaskRun(active, runId));
        onEvent({ id: runId, type: "error", text: error instanceof Error ? error.message : String(error) });
        notify({ tone: "error", title: zh ? "无法从修改处继续" : "Could not continue from edit", message: error instanceof Error ? error.message : String(error) });
      });
    } else {
      const submission = window.shun.run(request);
      acceptance?.(submission);
      void submission.then((result) => {
      if (result.accepted) return;
      titleFallbacks.current.delete(runId);
      runTasks.current.delete(runId);
      const observed = runStateOverrides.current.get(target.id);
      setRunningByTask((active) => {
        const withoutRejected = finishTaskRun(active, runId);
        return observed
          ? applyAgentRunState(withoutRejected, observed)
          : applyAgentRunState(withoutRejected, {
              taskId: target.id,
              runId: result.activeRunId,
              active: true,
            });
      });
      const optimisticIds = new Set([userId, runId].filter(Boolean));
      updateImmediately(target.id, (item) => ({
        ...item,
        turns: item.turns.filter((turn) => !optimisticIds.has(turn.id)),
        updatedAt: Date.now(),
      }));
      if (!replay) setQueued((items) => [...items, {
        id: uid(),
        taskId: target.id,
        text: prompt.trim(),
        attachments: attached,
        skill,
      }]);
      else notify({
        tone: "info",
        title: zh ? "任务仍在运行" : "Task is still running",
        message: zh ? "当前回复结束后即可重试。" : "Retry after the current response finishes.",
      });
    }).catch((error) => {
      setRunningByTask((active) => finishTaskRun(active, runId));
      onEvent({ id: runId, type: "error", text: error instanceof Error ? error.message : String(error) });
    });
    }
    return true;
  }
  function selectComposerModel(model: ProviderModel) {
    setSettings((current) => ({ ...selectModelSettings(current, { workspace: current.workspace, model: model.id }) }));
    if (task) update(task.id, current => ({ ...current, model: model.id, updatedAt: Date.now() }));
    setModelMenu(false);
  }
  function executeSlashCommand(prompt: string) {
    // The palette is offered in Remote too, so the commands that describe this
    // machine's own surface have to leave Remote for it — otherwise the panel
    // they open never appears.
    if (showRemote && (prompt === "/plugins" || prompt === "/skills" || prompt === "/settings")) {
      setPluginSurface(prompt === "/skills" ? "skills" : "plugins");
      setShowPlugins(prompt !== "/settings");
      setShowSettings(prompt === "/settings");
      setShowRemote(false);
      setSearching(false);
      setItemMenu("");
      remote.setDraft("");
      return true;
    }
    if (showRemote && (prompt === "/archive" || prompt === "/compact")) {
      const target = remote.open;
      if (!target) return false;
      remote.setDraft("");
      void remote.command(prompt === "/archive" ? "task.archive" : "task.context.compact", { taskId: target.taskId });
      return true;
    }
    // The other machine's own surfaces, reached here the way they are reached
    // there: its workbench for the branch, its processes for what is running, and
    // the one drawer that hands a file back to this Mac. The header shows one
    // pair on both sides of a link; this is where the rest stays reachable.
    if (showRemote && (prompt === "/review" || prompt === "/status" || prompt === "/files")) {
      if (!remote.open) return false;
      remote.setDraft("");
      if (prompt === "/review") {
        void remote.openPluginView({ pluginId: "git-workbench", viewId: "git-workbench.history", title: zh ? "Git 工作台" : "Git Workbench" });
        return true;
      }
      const next = prompt === "/status" ? "resources" : "files", same = remote.panel === next;
      remote.setPanel(same ? "none" : next);
      if (!same) prompt === "/status" ? void remote.loadResources() : void remote.loadFiles();
      return true;
    }
    if (prompt === "/settings") {
      setShowSettings(true);
      setText("");
      return true;
    }
    if (prompt === "/model") {
      setModelMenu(true);
      setText("");
      return true;
    }
    if (prompt === "/new") {
      newTask();
      return true;
    }
    if (prompt === "/rename" || prompt === "/name") {
      setText("");
      if (task) beginRename(task);
      return true;
    }
    const rename = prompt.match(/^\/(?:rename|name)\s+(.+)$/);
    if (rename) {
      update(currentId, (x) => ({
        ...x,
        title: rename[1].trim() || x.title,
        updatedAt: Date.now(),
      }));
      setText("");
      return true;
    }
    if (prompt.startsWith("/compact")) {
      setText("");
      void compact(prompt.slice(8).trim());
      return true;
    }
    if (prompt === "/archive") {
      setText("");
      if (!running) archiveTask(currentId, true);
      return true;
    }
    if (prompt === "/review") {
      setText("");
      if (!running && task?.workspace) void review();
      return true;
    }
    if (prompt === "/status") {
      setText("");
      setShowEnvironment(true);
      return true;
    }
    if (prompt === "/plugins" || prompt === "/skills") {
      setText("");
      setPluginSurface(prompt === "/skills" ? "skills" : "plugins");
      setShowPlugins(true);
      setSearching(false);
      setItemMenu("");
      return true;
    }
    if (prompt === "/copy") {
      const last = [...turns]
        .reverse()
        .find((x) => x.role === "assistant" && x.content);
      if (last) void copyText(last.content);
      setText("");
      return true;
    }
    if (prompt === "/export") {
      setText("");
      void exportTask();
      return true;
    }
    if (prompt === "/import") {
      setText("");
      void importTask();
      return true;
    }
    if (prompt === "/clear" && !running) {
      update(currentId, (x) => ({
        ...x,
        turns: [],
        attachments: [],
        summary: undefined,
        compactedAt: undefined,
        updatedAt: Date.now(),
      }));
      setPendingAttachmentsByTask((pending) => ({ ...pending, [currentId]: [] }));
      const cleanup = window.shun.deleteTaskData(currentId);
      taskCleanup.current.set(currentId, cleanup);
      void cleanup.catch((error) => notify({ tone: "error", title: "Some cached task data could not be removed", message: error instanceof Error ? error.message : String(error) })).finally(() => {
        if (taskCleanup.current.get(currentId) === cleanup) taskCleanup.current.delete(currentId);
      });
      setText("");
      return true;
    }
    return false;
  }
  function selectSlashCommand(command: (typeof matchingCommands)[number]) {
    if (command.disabled) return;
    if (command.remoteSkill) {
      // The name is what travels; the run it belongs to happens on the machine
      // that holds the Skill, which resolves the name against its own task.
      remote.chooseSkill({ id: command.remoteSkill.id, name: command.remoteSkill.name });
      remote.setDraft("");
      requestAnimationFrame(() => input.current?.focus());
      return;
    }
    if (command.skill) {
      setSelectedSkillByTask((selected) => ({ ...selected, [currentId]: command.skill! }));
      setText("");
      requestAnimationFrame(() => input.current?.focus());
      return;
    }
    if (command.args) {
      setText(`${command.name} `);
      requestAnimationFrame(() => input.current?.focus());
      return;
    }
    executeSlashCommand(command.name);
  }
  function submit(immediate = settings.sendWhileRunning !== 'queue') {
    const prompt = text.trim();
    if (!prompt && !pendingAttachments.length) return;
    if (prompt && executeSlashCommand(prompt)) return;
    if (compacting) {
      notify({ tone: "info", title: zh ? "正在压缩上下文" : "Compacting context", message: zh ? "压缩完成后才能发送消息。" : "Messages can be sent once compaction finishes." });
      return;
    }
    if (running) {
      if (immediate) {
        runPrompt(prompt, turns, task, undefined, pendingAttachments, selectedSkill, { kind: "interrupt" });
        return;
      }
      setQueued((x) => [...x, { id: uid(), taskId: currentId, text: prompt, attachments: pendingAttachments, skill: selectedSkill }]);
      setText("");
      setPendingAttachmentsByTask((pending) => ({ ...pending, [currentId]: [] }));
      setSelectedSkillByTask((selected) => {
        const next = { ...selected };
        delete next[currentId];
        return next;
      });
      return;
    }
    runPrompt(prompt, turns, task, undefined, pendingAttachments, selectedSkill);
  }
  function sendQueuedNow(item: { id: string; taskId: string; text: string; attachments?: AttachmentRef[]; skill?: SkillState }) {
    const target = tasks.find((candidate) => candidate.id === item.taskId);
    if (!target) return;
    setQueued((items) => items.filter((candidate) => candidate.id !== item.id));
    runPrompt(item.text, target.turns, target, undefined, item.attachments || [], item.skill, { kind: "interrupt" }, { runId: uid(), messageId: item.id });
  }
  function editQueuedPrompt(item: { id: string; taskId: string; text: string; attachments?: AttachmentRef[]; skill?: SkillState }) {
    if (item.taskId !== currentId) return;
    const draft = text,
      draftAttachments = pendingAttachments,
      draftSkill = selectedSkill,
      hasDraft = Boolean(draft.trim() || draftAttachments.length || draftSkill);
    setQueued((items) => items.flatMap((candidate) => candidate.id !== item.id
      ? [candidate]
      : hasDraft
        ? [{ id: uid(), taskId: currentId, text: draft, attachments: draftAttachments, skill: draftSkill }]
        : []));
    setText(item.text);
    setPendingAttachmentsByTask((pending) => ({ ...pending, [currentId]: item.attachments || [] }));
    setSelectedSkillByTask((selected) => {
      const next = { ...selected };
      if (item.skill) next[currentId] = item.skill;
      else delete next[currentId];
      return next;
    });
    requestAnimationFrame(() => input.current?.focus());
  }
  async function revisePrompt(messageId: string, value: string) {
    if (!task) return;
    const index = task.turns.findIndex((turn) => turn.id === messageId && turn.role === "user"),
      original = task.turns[index];
    if (index < 0 || !original || (!value.trim() && !original.attachments?.length)) return;
    let preview;
    try {
      preview = await window.shun.revisionPreview(task.id, messageId, task.workspace);
    } catch (error) {
      notify({ tone: "error", title: zh ? "无法检查回退点" : "Could not inspect checkpoint", message: error instanceof Error ? error.message : String(error) });
      return;
    }
    if (!preview.available || !preview.complete) {
      notify({
        tone: "error",
        title: zh ? "这条消息无法安全编辑" : "This message cannot be edited safely",
        message: preview.warning || (zh ? "没有完整的文件检查点。" : "No complete workspace checkpoint is available."),
      });
      return;
    }
    const laterMessages = task.turns.length - index - 1,
      changedFiles = preview.changedFiles.length,
      originalSkill = original.skillId ? availableSkills.find((skill) => skill.id === original.skillId) : undefined,
      apply = () => {
        setQueued((items) => items.filter((item) => item.taskId !== task.id));
        runPrompt(
          value,
          task.turns.slice(0, index),
          task,
          undefined,
          original.attachments || [],
          originalSkill,
          { kind: "revision", targetMessageId: messageId, revisedFromId: messageId },
        );
      };
    if (!laterMessages && !changedFiles && !running) {
      apply();
      return;
    }
    const wording = restartQuestion(laterMessages, changedFiles, uiLanguage);
    setConfirmAction({ title: wording.title, body: wording.body, label: wording.label, action: apply });
  }

  /**
   * Answering a question with "no" is an answer: a machine waiting on one is told,
   * which is why dismissing a question from the other machine denies it.
   */
  function dismissConfirmAction() {
    const cancel = confirmAction?.cancel;
    setConfirmAction(null);
    if (cancel) void cancel();
  }
  async function copyText(value: string) {
    try {
      await navigator.clipboard.writeText(value);
      notify({ tone: "success", title: zh ? "已复制" : "Copied" });
    } catch {
      notify({ tone: "error", title: zh ? "复制失败" : "Copy failed" });
    }
  }
  async function compact(instructions = "") {
    if (running) {
      notify({ tone: "info", title: zh ? "任务仍在运行" : "Task is still running", message: zh ? "请等待当前回复完成后再压缩上下文。" : "Wait for the current response to finish before compacting." });
      return;
    }
    if (compactingTaskId === currentId) {
      notify({ tone: "info", title: zh ? "正在压缩上下文" : "Compacting context" });
      return;
    }
    if (turns.length < 2) {
      notify({ tone: "info", title: zh ? "暂时无需压缩" : "Nothing to compact", message: zh ? "当前任务的上下文已经很精简。" : "This task's context is already compact." });
      return;
    }
    const target = task;
    const progressToast = notify({
      tone: "info",
      title: zh ? "正在压缩上下文…" : "Compacting context…",
      message: zh ? `当前已使用 ${contextPercent}%` : `${contextPercent}% currently used`,
    });
    // The conversation carries the compaction state instead of only a toast, and
    // the meter keeps the same reading until the summary replaces it.
    const previousContext = activeContext;
    setCompactingTaskId(target.id);
    publishCompaction(target.id, previousContext ? { ...previousContext, state: "compacting" } : undefined);
    update(target.id, (x) => ({
      ...x,
      turns: previousContext
        ? applyTurnCompaction(x.turns, { state: "compacting", context: previousContext })
        : x.turns,
    }));
    try {
      const result = await window.shun.compact(
        {
          id: uid(),
          taskId: target.id,
          text: "",
          history,
          settings: settingsForTask(target),
          capabilities: target.capabilities,
        },
        instructions,
      );
      dismissToast(progressToast);
      if (!result.summary) {
        settleCompaction(target.id, previousContext);
        notify({ tone: "info", title: zh ? "暂时无需压缩" : "Nothing to compact", message: zh ? "当前任务的上下文已经很精简。" : "This task's context is already compact." });
        return;
      }
      settleCompaction(target.id, previousContext, result);
      update(target.id, (x) => ({
        ...x,
        summary: result.summary,
        compactedAt: x.turns.length,
        updatedAt: Date.now(),
      }));
      notify({ tone: "success", title: zh ? "上下文已压缩" : "Context compacted" });
    } catch (error) {
      dismissToast(progressToast);
      settleCompaction(target.id, previousContext);
      const message = error instanceof Error ? error.message : String(error);
      if (/nothing to compact|already compacted|session too small/i.test(message)) {
        notify({ tone: "info", title: zh ? "暂时无需压缩" : "Nothing to compact", message: zh ? "当前任务的上下文已经很精简。" : "This task's context is already compact." });
      } else {
        notify({ tone: "error", title: zh ? "上下文压缩失败" : "Could not compact context", message });
      }
    } finally {
      setCompactingTaskId((id) => id === target.id ? "" : id);
    }
  }
  /**
   * Say that this machine is compacting its own context.
   *
   * A compaction is not a model turn, so nothing a run emits describes it. A
   * window driving this machine would otherwise show a conversation whose context
   * changed underneath it, a meter still on the number from before, and a
   * composer that offers a message this machine is going to refuse. What travels
   * is the reading together with what it was taken for — the same shape a run's
   * own reading has — so the same notice, the same number, and the same closed
   * composer appear on both machines.
   */
  function publishCompaction(taskId: string, context?: ContextUsage) {
    if (!context) return;
    void window.shun.publishRemoteTaskState(taskId, {
      kind: "context.compaction",
      state: context.state,
      used: context.usedTokens ?? context.usedCharacters,
      total: context.budgetTokens ?? context.budgetCharacters,
    });
  }
  /**
   * Explicit compaction does not run a model turn, so the summary is not the only
   * thing that has to land: the conversation loses its notice and the meter drops
   * to the post-compaction reading before the next model request reports one.
   */
  function settleCompaction(taskId: string, previousContext: ContextUsage | undefined, compaction?: { tokensBefore: number; tokensAfter: number }) {
    const compacted = previousContext && compaction ? contextAfterCompaction(previousContext, compaction) : undefined;
    // The other machine is told what this one now shows: the reading that
    // replaces the running notice, or the reading that was there all along when
    // the compaction did not happen after all.
    publishCompaction(taskId, compacted || previousContext);
    update(taskId, (x) => ({
      ...x,
      turns: compacted
        ? applyTurnCompaction(x.turns, { state: "compacted", context: compacted })
        : applyTurnCompaction(x.turns, { state: "reverted", context: previousContext }),
    }));
  }
  function retry(id: string) {
    const index = turns.findIndex((x) => x.id === id),
      userIndex = turns.findLastIndex((x, i) => i < index && x.role === "user"),
      user = turns[userIndex];
    const activeRun = task && runningByTask[task.id];
    if (activeRun && activeRun !== id && turns.some(turn => turn.id === activeRun)) {
      notify({ tone: 'info', title: zh ? '任务仍在运行' : 'Task is still running', message: zh ? '当前回复结束后即可重试。' : 'Retry after the current response finishes.' });
      return;
    }
    if (index >= 0 && user)
      runPrompt(user.content, turns, task, {
        history: turns.slice(0, userIndex),
        evidence: turns.slice(0, index + 1),
      }, user.attachments || [], undefined, activeRun ? { kind: "interrupt" } : undefined);
  }
  async function exportTask() {
    if (task) await window.shun.exportTask(task);
  }
  async function importTask() {
    const next = await window.shun.importTask();
    if (!next) return;
    setTasks((x) => [next, ...x]);
    setCurrentId(next.id);
    setShowSettings(false);
  }
  function review() {
    if (!task?.workspace) return;
    openGitWorkbench();
  }
  function activateUpdate() {
    if (!appUpdate) return;
    if (appUpdate.status === "available") void window.shun.downloadUpdate();
    else if (appUpdate.status === "ready") void window.shun.installUpdate();
    else if (appUpdate.status === "error") void window.shun.checkForUpdate();
  }
  const showUpdate = appUpdate && (
    appUpdate.status === "available" ||
    appUpdate.status === "downloading" ||
    appUpdate.status === "ready" ||
    (appUpdate.status === "error" && appUpdate.targetVersion)
  );
  useEffect(() => {
    const handleRemoteRequest = async (request: RemoteBridgeRequest) => {
    const payload = request.payload || {};
    const currentTasks = tasksRef.current;
    /**
     * The Skills this machine may be asked to run, resolved the way its own
     * palette resolves them: installed, enabled, and allowed by the task they
     * would run in.
     *
     * Listing and resolving read this one rule, so a name a controller was
     * offered is one this machine accepts — and a run started from a link picks
     * a Skill the same way a run started here does, rather than by a second
     * reading of what a Skill is. A place to run in is a workspace and what that
     * task allows, which is why a draft that has no task yet can still be told
     * what it may name.
     */
    const offeredSkills = async (place: Pick<Task, "workspace" | "capabilities"> | undefined) => {
      const allowed = place?.capabilities?.skillIds
        ? new Set(place.capabilities.skillIds.map(id => id.toLowerCase()))
        : undefined;
      return (await window.shun.skills({ ...settings, workspace: place?.workspace || "" }))
        .filter(skill => skill.installed && skill.enabled && (!allowed
          || allowed.has(skill.id.toLowerCase())
          || allowed.has(skill.name.toLowerCase())
          || allowed.has(`skill:${skill.name.toLowerCase()}`)))
        .sort((a, b) => a.name.localeCompare(b.name));
    };
    /** The Skill a request names, or nothing: a request that names none runs without one. */
    const requestedSkill = async (value: unknown, place: Pick<Task, "workspace" | "capabilities"> | undefined) => {
      const id = String(value || "").trim();
      if (!id) return undefined;
      const skill = (await offeredSkills(place)).find(candidate => candidate.id === id);
      if (!skill) throw Error("That Skill is not available for this task.");
      return skill;
    };
    if (request.kind === "tasks.list") return remoteTaskList(currentTasks.map(task => ({ ...task, model: settingsRef.current.model })), runningByTask, compactingTaskId);
    /**
     * The plugins this machine has, as this machine is offering them.
     *
     * A controller draws one rail on both sides of a link, and which views a
     * rail is showing is not a fact about a package — it is a fact about this
     * window: what this person has opened, and where. So the window answers,
     * with the same rule it applies to its own rail, and the controller draws
     * what it is told rather than a second opinion about it.
     */
    if (request.kind === "plugin.views.list") {
      const workspace = String(payload.workspace || "");
      const views = pluginViewsRef.current;
      const inRail = new Set(pluginRailViewsForWorkspace(views, workspace, pluginViewRecentsRef.current).map(pluginViewKey));
      const open = pluginViewSessionsRef.current[currentIdRef.current];
      // The view somebody has open is in the rail even when it was never
      // remembered there: it is the one thing the rail is certainly showing.
      if (open && (open.boundWorkspace === workspace || !workspace)) inRail.add(pluginViewKey(open));
      const icons = await pluginIconDataUrls(views);
      return views.map(view => ({
        pluginId: view.pluginId,
        viewId: view.viewId,
        title: view.title,
        location: view.location,
        entry: new URL(view.url).pathname,
        icon: view.icon,
        // A package's icon is a file in its own package, and the scheme that
        // names a package only exists on the machine the package is installed
        // on. Handing that address to a controller drew a broken picture where
        // the plugin's own mark belongs, so what travels is the icon itself.
        ...(icons.get(view.pluginId) ? { iconUrl: icons.get(view.pluginId)! } : {}),
        launch: view.launch,
        rail: view.rail,
        workspace: view.workspace,
        permissions: view.permissions,
        inRail: inRail.has(pluginViewKey(view)),
        ...(view.activation?.localEndpoints ? { localEndpoints: true } : {}),
      }));
    }
    if (request.kind === "models.list") {
      const current = settingsRef.current;
      return {
        selected: current.model,
        selectedProvider: current.providerId || current.providers[0]?.id || "",
        // The windows travel too: a controller draws the peer's reading against the
        // peer's model, not against whatever this machine happens to be set to.
        models: (current.providers.find(item => item.id === current.providerId)?.models || []).map(model => ({ id: model.id, name: model.name || model.id, contextWindow: model.contextWindow, maxOutputTokens: model.maxOutputTokens })),
        // Every provider travels, not only the active one: a controller chooses
        // between them and edits the connection of one, and the key stays here.
        providers: remoteProviders(current),
      };
    }
    if (request.kind === "providers.select") {
      const providerId = String(payload.providerId || "");
      const next = selectRemoteProvider(settingsRef.current, providerId);
      if (!next) throw Error("Provider is unavailable.");
      settingsRef.current = next;
      setSettings(next);
      await saveState();
      return { accepted: true };
    }
    if (request.kind === "providers.save") {
      const patch = payload.provider as { id?: string; name?: string; endpoint?: string; api?: ProviderApi; apiKey?: string } | undefined;
      if (!patch?.id) throw Error("Provider id is required.");
      const next = saveRemoteProvider(settingsRef.current, {
        id: String(patch.id),
        ...(patch.name === undefined ? {} : { name: String(patch.name) }),
        ...(patch.endpoint === undefined ? {} : { endpoint: String(patch.endpoint) }),
        ...(patch.api === undefined ? {} : { api: patch.api }),
        ...(patch.apiKey === undefined ? {} : { apiKey: String(patch.apiKey) }),
      });
      if (!next) throw Error("Provider is unavailable.");
      settingsRef.current = next;
      setSettings(next);
      await saveState();
      return { accepted: true };
    }
    /**
     * The Skills a controller may name for a run on this machine.
     *
     * A Skill is invoked by naming it in the message — the agent expands
     * `/skill:<name> …` itself — so what a controller needs is the names, under
     * the rule this window already offers them by: installed, enabled, and
     * allowed by the task the run would happen in. What a Skill contains is not
     * part of that answer: a controller names one, this machine reads it.
     */
    if (request.kind === "skills.list") {
      // A draft has no task yet, and what it may name is a fact about the place
      // it would run in, so a workspace stands in for the task it will become.
      const target = payload.taskId ? currentTasks.find(task => task.id === String(payload.taskId)) : undefined;
      const place = target || { workspace: typeof payload.workspace === "string" ? payload.workspace : "" };
      return (await offeredSkills(place))
        .map(skill => ({ id: skill.id, name: skill.name, description: skill.description }));
    }
    if (request.kind === "workspaces.browse") {
      const requestedPath = typeof payload.path === "string" ? payload.path : undefined;
      return window.shun.browseWorkspaces(requestedPath);
    }
    if (request.kind === "workspace.mkdir") {
      // The name is one segment: the parent is the folder this device is already
      // looking at, so a tap can only ever make a folder inside what it was shown.
      const parent = typeof payload.path === "string" ? payload.path : "";
      const name = typeof payload.name === "string" ? payload.name : "";
      return window.shun.createWorkspaceFolder(parent, name);
    }
    if (request.kind === "task.create") {
      // An explicit empty string means "No workspace". Only a missing field
      // may inherit Desktop's configured default workspace.
      const requestedWorkspace = typeof payload.workspace === "string"
        ? payload.workspace
        : (settings.workspace || "");
      const requestedSettings = selectModelSettings(settingsRef.current, {
        workspace: requestedWorkspace,
        model: typeof payload.model === "string" ? payload.model : undefined,
      });
      const requestedModel = requestedSettings.model;
      settingsRef.current = requestedSettings;
      setSettings(requestedSettings);
      const initialMessage = payload.initialMessage && typeof payload.initialMessage === "object"
        ? payload.initialMessage as { text?: unknown; runId?: unknown; messageId?: unknown }
        : undefined;
      const initialText = initialMessage && typeof initialMessage.text === "string" ? initialMessage.text : "";
      const initialRunId = initialMessage && typeof initialMessage.runId === "string" ? initialMessage.runId : "";
      const initialMessageId = initialMessage && typeof initialMessage.messageId === "string" ? initialMessage.messageId : "";
      if (initialMessage) {
        const validId = /^[A-Za-z0-9_-]{1,180}$/;
        if (!initialText.trim()) throw Error("Initial message is required.");
        if (!validId.test(initialRunId) || !validId.test(initialMessageId)) throw Error("Remote message identity is invalid.");
      }
      const created = {
        ...makeTask(requestedWorkspace),
        model: requestedModel || undefined,
        awaitingFirstRemoteMessage: initialMessage ? undefined : true,
      };
      // Publish the newly-created task to the remote command path
      // synchronously. React state commits on the next render; without this,
      // an immediate first prompt could race task.create and fail as missing.
      const nextTasks = [created, ...currentTasks.filter(hasTaskContent)];
      tasksRef.current = nextTasks;
      setTasks(nextTasks);
      if (initialMessage) {
        // A first message that names a Skill runs with it, exactly as one written
        // here does: the task is the place the run happens, so the Skill is
        // resolved against the task that was just created.
        const skill = await requestedSkill(payload.skillId, created);
        if (!runPrompt(initialText, created.turns, created, undefined, [], skill, undefined, { runId: initialRunId, messageId: initialMessageId })) throw Error("Desktop model is not configured.");
      }
      // A create-only request is durable before acknowledgement. For an atomic
      // first message the run has already started, so persistence continues in
      // parallel and the phone can bind the Desktop-owned id without another
      // relay round trip.
      const persisted = stateForStorage(settings, initialRunId ? tasksRef.current : nextTasks, created.id);
      persisted.currentId = persisted.tasks.some(item => item.id === currentId)
        ? currentId
        : created.id;
      if (initialRunId) void saveState({ tasks: initialRunId ? tasksRef.current : nextTasks, keepId: created.id, currentId: persisted.currentId }).catch(() => {});
      else await saveState({ tasks: nextTasks, keepId: created.id, currentId: persisted.currentId });
      const latest = tasksRef.current.find(item => item.id === created.id) || created;
      return remoteTaskList([latest], initialRunId ? { [created.id]: initialRunId } : {})[0];
    }
    if (request.kind === "task.snapshot") {
      const target = currentTasks.find(item => item.id === payload.taskId);
      if (!target) throw Error("Task not found.");
      // The snapshot content and watermark must describe the same event prefix.
      if (target.conversationSource === 'service') {
        const snapshot = await window.shunHost.call('task.snapshot', { taskId: target.id });
        return remoteTaskSnapshot({ ...target, ...snapshot.task, turns: snapshot.turns, model: settingsRef.current.model }, snapshot.activeRun, snapshot.sequence, [], [], { turnLimit: Number(payload.turnLimit) || undefined });
      }
      const { task: recovered, sequence: latestSeq } = await taskEventRecovery.recover(target, false);
      return remoteTaskSnapshot({ ...recovered, model: settingsRef.current.model }, runningByTask[target.id], latestSeq, queued.filter(item => item.taskId === target.id), [...remoteConfirmations.current.entries()].filter(([, value]) => value.taskId === target.id).map(([id, value]) => ({ id, title: value.title, description: value.description, risk: value.risk, question: value.question })), { turnLimit: Number(payload.turnLimit) || undefined, compacting: compactingTaskId === target.id });
    }
    // Every picture the task holds: a controller reads a page of turns at a time, so
    // a viewer on the other machine is otherwise only as complete as the pages it has
    // read — and it shows fewer pictures the further back the reader looks.
    if (request.kind === 'task.images') {
      const target = currentTasks.find(item => item.id === payload.taskId) || tasks.find(item => item.id === payload.taskId);
      if (!target) throw Error('Task not found.');
      return remoteTaskImages(await withTimeline(target));
    }
    if (request.kind === "task.history") {
      const target = tasks.find(item => item.id === payload.taskId);
      if (!target) throw Error("Task not found.");
      const beforeTurnId = String(payload.beforeTurnId || "");
      if (!beforeTurnId) throw Error("History cursor is required.");
      return remoteTaskHistory(await withTimeline(target), beforeTurnId, Number(payload.turnLimit) || undefined);
    }
    const taskId = String(payload.taskId || "");
    const target = currentTasks.find(item => item.id === taskId);
    if (!target) throw Error("Task not found.");
    const remoteFile = async () => {
      const requested = String(payload.path || '').trim();
      if (!requested) throw Error('File path is required.');
      const info = await window.shun.describeRemoteFile(requested);
      const sourcePath = info.sourcePath || info.path;
      const referenced = target.turns.some(turn => turn.content.includes(sourcePath) || turn.content.includes(encodeURI(sourcePath)) || (!info.sourcePath && turn.content.includes(requested)));
      const workspaceRoot = target.workspace.replace(/[\\/]+$/, '');
      const inWorkspace = Boolean(workspaceRoot && (sourcePath === workspaceRoot || sourcePath.startsWith(`${workspaceRoot}/`)));
      if (!referenced && !inWorkspace) throw Error('This file is not part of the task conversation or workspace.');
      return info;
    };
    if (request.kind === 'file.download.info') {
      const info = await remoteFile();
      return { ...info, lan: await window.shun.offerLanDownload(info.path, info.version) };
    }
    // The task's workspace is the boundary: the controller browses the tree its
    // tools already work in, and the peer resolves every path against it.
    if (request.kind === 'files.browse') {
      if (!target.workspace) throw Error('This task has no workspace to browse.');
      const requested = typeof payload.path === 'string' && payload.path.trim() ? payload.path : target.workspace;
      return window.shun.listWorkspaceFiles(target.workspace, requested, payload.includeHidden === true);
    }
    if (request.kind === 'file.download.chunk') {
      const info = await remoteFile();
      if (payload.version && payload.version !== info.version) throw Error('The file changed during download. Please download it again.');
      return window.shun.readRemoteFileChunk(info.path, Number(payload.offset), Number(payload.length), info.version);
    }
    // A controller that lost pushes re-reads the events it missed, which are the
    // same events the live link carries. Catching up in bounded steps keeps a
    // long conversation resyncing without transferring a whole snapshot.
    if (request.kind === 'task.events') {
      const afterSeq = Math.max(0, Number(payload.afterSeq) || 0);
      const stored = await window.shun.taskEvents(target.id, afterSeq);
      const events: unknown[] = [];
      let bytes = 0;
      for (const envelope of stored) {
        const projected = remoteTaskEvent(envelope);
        const size = JSON.stringify(projected).length;
        if (events.length && bytes + size > 256 * 1024) break;
        events.push(projected);
        bytes += size;
      }
      return { taskId, afterSeq, events, hasMore: events.length < stored.length };
    }
    // A controller clicks one tool row at a time, so the full arguments, output,
    // and diff travel only when someone asked to see them.
    if (request.kind === 'task.tool') {
      const toolId = String(payload.toolId || '');
      if (!toolId) throw Error('Tool id is required.');
      const tool = target.turns.flatMap(turnTools).find(item => item.id === toolId);
      if (!tool) throw Error('This tool call is no longer part of the task.');
      return remoteToolRecord(tool);
    }
    if (request.kind === 'task.rename') {
      const title = String(payload.title || '').trim().slice(0, 120);
      if (!title) throw Error('Task title is required.');
      const nextTasks = currentTasks.map(item => item.id === taskId ? { ...item, title, updatedAt: Date.now() } : item);
      tasksRef.current = nextTasks;
      setTasks(nextTasks);
      return { accepted: true };
    }
    if (request.kind === 'task.model') {
      const model = String(payload.model || '').trim();
      const nextSettings = selectModelSettings(settingsRef.current, { workspace: settingsRef.current.workspace, model });
      settingsRef.current = nextSettings;
      setSettings(nextSettings);
      const nextTasks = currentTasks.map(item => item.id === taskId ? { ...item, model, updatedAt: Date.now() } : item);
      tasksRef.current = nextTasks;
      setTasks(nextTasks);
      await saveState({ tasks: nextTasks });
      return { accepted: true };
    }
    if (request.kind === 'task.archive' || request.kind === 'task.restore') {
      const archived = request.kind === 'task.archive';
      if (!await archiveLocalTask(taskId, archived)) throw Error("Task archive did not complete.");
      return { accepted: true };
    }
    if (request.kind === 'task.delete') {
      if (!await removeLocalTask(taskId)) throw Error("Task deletion did not complete.");
      return { accepted: true };
    }
    const text = String(payload.text || "");
    const commandAttachments = async () => {
      const ids = new Set(Array.isArray(payload.attachments) ? payload.attachments.map(item => String((item as { id?: unknown })?.id || '')) : []);
      if (!ids.size) return [];
      const available = await window.shun.listAttachments(taskId), selected = available.filter(item => ids.has(item.id));
      if (selected.length !== ids.size) throw Error('One or more attachments are unavailable on Desktop.');
      return selected;
    };
    // A message that was written somewhere else carries its own identity, so the
    // turn this machine writes is the turn that window is already showing. Each
    // name a caller gives is checked, and only the ones it gives: a message that is
    // waiting its turn has a name and no run yet, and demanding a run for it refused
    // the whole command instead of queueing the message.
    const runId = String(payload.runId || ''), messageId = String((request.kind === 'task.message.revise' ? payload.replacementMessageId : payload.messageId) || ''), validId = /^[A-Za-z0-9_-]{1,180}$/;
    if (runId && !validId.test(runId)) throw Error('Remote message identity is invalid.');
    if (messageId && !validId.test(messageId)) throw Error('Remote message identity is invalid.');
    const hasIdentity = Boolean(runId && messageId);
    if (hasIdentity && target.turns.some(turn => turn.id === runId || turn.id === messageId)) return { accepted: true, duplicate: true };
    if (request.kind === "task.message.send") {
      // A message that runs is a run and its message together: naming one of them
      // names a turn that cannot be written.
      if (Boolean(runId) !== Boolean(messageId)) throw Error('Remote message identity is invalid.');
      if (target.conversationSource === 'service') {
        const attached = await commandAttachments();
        const result = await window.shunHost.call('task.send', { taskId, text, desktopAttachments: attached.map(item => item.id), ...(hasIdentity ? { runId, messageId } : {}) });
        return { accepted: true, runId: result.runId, duplicate: result.duplicate };
      }
      if (runningByTask[taskId]) throw Error("Task is already running.");
      if (compactingTaskId === taskId) throw Error("Context compaction is already running.");
      // A message that names a Skill is the same run as one started here with
      // that Skill chosen: the resolving happens once, above, and the Skill
      // reaches the agent through the one door that knows what it means.
      const skill = await requestedSkill(payload.skillId, target);
      let submission: Promise<{ accepted: boolean }> | undefined;
      if (!runPrompt(text, target.turns, target, undefined, await commandAttachments(), skill, undefined, hasIdentity ? { runId, messageId } : undefined, result => { submission = result })) throw Error("Desktop model is not configured.");
      if (!submission || !(await submission).accepted) throw Error("Task is already running.");
      // Main has durably appended this message. The full UI snapshot can follow.
      void saveState({ tasks: tasksRef.current }).catch(() => {});
      return { accepted: true };
    }
    if (request.kind === "task.message.enqueue") {
      const attachments = await commandAttachments();
      // The row keeps the name the caller gave it. A controller draws the queued
      // message the moment it is written and then acts on the row it drew, so an
      // id invented here would be a second name for one message — and every
      // action on it would arrive naming a message this queue has never held.
      const queueItemId = String(payload.messageId || '') || uid();
      // A queued message carries the Skill it will run with: the queue is where
      // the run happens later, and what a message is going to do is decided when
      // it is written, not when its turn comes.
      const skill = await requestedSkill(payload.skillId, target);
      setQueued(items => [...items.filter(item => item.id !== queueItemId), { id: queueItemId, taskId, text, attachments, ...(skill ? { skill } : {}) }]);
      return { accepted: true, queueItemId };
    }
    if (request.kind === "task.message.interrupt") {
      const skill = await requestedSkill(payload.skillId, target);
      if (!runPrompt(text, target.turns, target, undefined, await commandAttachments(), skill, { kind: "interrupt" }, hasIdentity ? { runId, messageId } : undefined)) throw Error("Task cannot accept an interrupt.");
      await saveState({ tasks: tasksRef.current });
      return { accepted: true };
    }
    if (request.kind === "task.run.cancel") {
      const runId = runningByTask[taskId];
      if (target.conversationSource === 'service') await window.shunHost.call('task.stop', { taskId });
      else if (runId) window.shun.cancel(runId);
      return { accepted: Boolean(runId) };
    }
    if (request.kind === "task.run.retry") {
      if (target.conversationSource === 'service') {
        const attached = await commandAttachments();
        const result = await window.shunHost.call('task.send', { taskId, text, desktopAttachments: attached.map(item => item.id), ...(hasIdentity ? { runId, messageId } : {}) });
        return { accepted: true, runId: result.runId, duplicate: result.duplicate };
      }
      const assistantMessageId = String(payload.assistantMessageId || "");
      const assistantIndex = target.turns.findIndex(turn => turn.id === assistantMessageId);
      const userIndex = target.turns.findLastIndex((turn, index) => index < assistantIndex && turn.role === "user");
      const user = target.turns[userIndex];
      if (assistantIndex < 0 || !user) throw Error("Retry target not found.");
      const activeRun = runningByTask[taskId];
      if (activeRun && activeRun !== assistantMessageId && target.turns.some(turn => turn.id === activeRun)) throw Error("Task is already running.");
      if (!runPrompt(user.content, target.turns, target, {
        history: target.turns.slice(0, userIndex),
        evidence: target.turns.slice(0, assistantIndex + 1),
      }, user.attachments || [], undefined, activeRun ? { kind: "interrupt" } : undefined, hasIdentity ? { runId, messageId } : undefined)) throw Error("Task cannot be retried.");
      return { accepted: true };
    }
    if (request.kind === "task.queue.sendNow") {
      const item = queued.find(value => value.id === payload.queueItemId && value.taskId === taskId);
      if (!item) throw Error("Queued message not found.");
      sendQueuedNow(item);
      return { accepted: true };
    }
    if (request.kind === "task.queue.update") {
      const queueItemId = String(payload.queueItemId || ''), attachments = await commandAttachments();
      if (!queued.some(item => item.id === queueItemId && item.taskId === taskId)) throw Error("Queued message not found.");
      setQueued(items => items.map(item => item.id === queueItemId && item.taskId === taskId ? { ...item, text, attachments } : item));
      return { accepted: true };
    }
    if (request.kind === "task.queue.remove") {
      setQueued(items => items.filter(item => item.id !== payload.queueItemId || item.taskId !== taskId));
      return { accepted: true };
    }
    if (request.kind === 'task.message.revise') {
      if (runningByTask[taskId]) throw Error('Task is already running.');
      if (compactingTaskId === taskId) throw Error('Context compaction is already running.');
      const messageId = String(payload.messageId || ''), index = target.turns.findIndex(turn => turn.id === messageId && turn.role === 'user'), original = target.turns[index];
      if (index < 0 || !original || (!text.trim() && !original.attachments?.length)) throw Error('Revision target not found.');
      const preview = await window.shun.revisionPreview(taskId, messageId, target.workspace);
      if (!preview.available || !preview.complete) throw Error(preview.warning || 'No complete workspace checkpoint is available.');
      const attachments = Array.isArray(payload.attachments) ? await commandAttachments() : original.attachments || [], laterMessages = target.turns.length - index - 1;
      const apply = () => {
        setQueued(items => items.filter(item => item.taskId !== taskId));
        if (!runPrompt(text, target.turns.slice(0, index), target, undefined, attachments, undefined, { kind: 'revision', targetMessageId: messageId, revisedFromId: messageId }, runId && payload.replacementMessageId ? { runId, messageId: String(payload.replacementMessageId) } : undefined)) throw Error('Task cannot be revised.');
      };
      if ((laterMessages || preview.changedFiles.length) && payload.confirmed !== true) {
        const confirmationId = uid(), description = `This removes ${laterMessages} later message${laterMessages === 1 ? '' : 's'}${preview.changedFiles.length ? ` and restores ${preview.changedFiles.length} changed file${preview.changedFiles.length === 1 ? '' : 's'}` : ''}.`,
          // The words travel for a controller that only reads words. What this one
          // answers in is the question: it is phrased on the machine the person is
          // reading it on, in that machine's language, in the same dialog.
          question: RemoteConfirmation = { kind: 'revision.restart', laterMessages, changedFiles: preview.changedFiles.length };
        remoteConfirmations.current.set(confirmationId, { taskId, title: 'Restart from this message?', description, risk: 'External side effects are not undone.', question, action: apply });
        await window.shun.publishRemoteTaskState(taskId, { kind: 'confirmation.request', id: confirmationId, title: 'Restart from this message?', description, risk: 'External side effects are not undone.', question });
        return { accepted: false, confirmation: { id: confirmationId, title: 'Restart from this message?', description, risk: 'External side effects are not undone.' } };
      }
      apply();
      return { accepted: true };
    }
    if (request.kind === 'task.context.compact') {
      if (runningByTask[taskId]) throw Error('Task is already running.');
      if (target.turns.length < 2) return { compacted: false };
      const previousContext = [...target.turns].reverse().find(turn => turn.contextUsage)?.contextUsage;
      setCompactingTaskId(taskId);
      publishCompaction(taskId, previousContext ? { ...previousContext, state: 'compacting' } : undefined);
      try {
        const result = await window.shun.compact({ id: uid(), taskId, text: '', history: target.turns.filter(turn => turn.content).map(({ role, content }) => ({ role, content })), settings: settingsForTask(target), capabilities: target.capabilities }, String(payload.instructions || ''));
        // The two endings are the ones the machine that asked for it has when it
        // asks for it here: a summary that replaces the reading, or a compaction
        // there was nothing to do — which takes the running notice back instead
        // of leaving it on the conversation for the next run to clear.
        if (!result.summary) {
          settleCompaction(taskId, previousContext);
          return { compacted: false };
        }
        settleCompaction(taskId, previousContext, result);
        update(taskId, item => ({ ...item, summary: result.summary, compactedAt: item.turns.length, updatedAt: Date.now() }));
        return { compacted: true };
      } catch (error) {
        settleCompaction(taskId, previousContext);
        throw error;
      } finally {
        setCompactingTaskId(id => id === taskId ? '' : id);
      }
    }
    if (request.kind === 'task.approval.resolve') {
      const confirmationId = String(payload.approvalId || ''), pending = remoteConfirmations.current.get(confirmationId), decision = payload.decision === 'approve' ? 'approve' : 'deny';
      if (!pending || pending.taskId !== taskId) throw Error('Confirmation is no longer pending.');
      remoteConfirmations.current.delete(confirmationId);
      if (decision === 'approve') await pending.action();
      await window.shun.publishRemoteTaskState(taskId, { kind: 'confirmation.resolved', id: confirmationId, decision });
      return { accepted: decision === 'approve' };
    }
    if (request.kind === "repository.diff") return target.workspace ? remoteDiff(await window.shun.diff(taskId, target.workspace)) : [];
    if (request.kind === "repository.snapshot") return target.workspace ? remoteRepository(await window.shun.repository(target.workspace), target.workspace) : remoteRepository(null, "");
    if (request.kind === "resources.list") {
      const resources = (await window.shun.backgroundListAll()).filter(item => item.sessionId === taskId);
      return {
        processes: resources.map(item => ({
          id: item.id,
          label: item.label,
          command: item.command,
          state: item.state === 'failed' ? 'crashed' : item.state === 'starting' || item.state === 'stopping' ? 'waiting' : item.state,
          cwd: item.workspace,
          startedAt: item.startedAt,
        })),
        endpoints: resources.flatMap(item => item.endpoints.map(url => ({ label: url, url, scheme: url.startsWith('https:') ? 'https' : 'http', state: 'unknown' }))),
        browsers: [],
      };
    }
    if (request.kind === "resource.stop") {
      const resource = (await window.shun.backgroundListAll()).find(item => item.sessionId === taskId && item.id === payload.id);
      if (!resource) throw Error("Resource not found.");
      await window.shun.backgroundStop(resource.sessionId, resource.id);
      return { stopped: true };
    }
      throw Error(`Unsupported remote command: ${request.kind}`);
    };
    if (import.meta.env.DEV) {
      window.__shunDevDispatchRemoteRequest = handleRemoteRequest;
      window.__shunDevOpenTask = setCurrentId;
    }
    const dispose = window.shun.onRemoteRequest(handleRemoteRequest);
    return () => {
      dispose();
      if (window.__shunDevDispatchRemoteRequest === handleRemoteRequest) delete window.__shunDevDispatchRemoteRequest;
      delete window.__shunDevOpenTask;
    };
  }, [tasks, runningByTask, queued, settings, compactingTaskId]);
  const beginSidebarResize = (event: PointerEvent) => {
      if (event.button || !sidebarOpen) return;
      const start = event.clientX,
        original = sidebarWidth,
        handle = event.currentTarget as HTMLElement,
        move = (next: PointerEvent) => setSidebarWidth(clampSidebarWidth(original + next.clientX - start)),
        stop = (next: PointerEvent) => {
          move(next);
          setSidebarResizing(false);
          if (handle.hasPointerCapture(next.pointerId)) handle.releasePointerCapture(next.pointerId);
          removeEventListener("pointermove", move);
          removeEventListener("pointerup", stop);
          removeEventListener("pointercancel", stop);
        };
      event.preventDefault();
      setSidebarResizing(true);
      handle.setPointerCapture(event.pointerId);
      addEventListener("pointermove", move);
      addEventListener("pointerup", stop);
      addEventListener("pointercancel", stop);
    },
    resizeSidebarWithKeyboard = (event: KeyboardEvent) => {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      const step = event.shiftKey ? 40 : 10;
      setSidebarWidth((current) => clampSidebarWidth(current + (event.key === "ArrowRight" ? step : -step)));
    },
    /*
     * What the conversation is handed is the same function every render.
     *
     * A message decides whether it has to be drawn again by what it was handed, and a
     * closure made fresh in this body is a different thing each time even though it does
     * the same work — so every message in the conversation, and every activity row inside
     * it, was asked to redraw on every streamed token and on every keystroke in the
     * composer. These wrappers keep one identity and reach the current closure at the
     * moment they are called, which is what a handler that reads live state needs anyway.
     */
    feedHandlers = useRef<{
      openAttachment: (item: AttachmentRef, page?: number) => Promise<void>;
      openPluginViewRequest: (request: PluginViewRequest) => void;
      openLocalPath: (path: string) => void;
      copyText: (value: string) => Promise<void>;
      retry: (id: string) => void;
      revise: (id: string, value: string) => void | Promise<void>;
      expandTool: (toolId: string) => void;
      openRemoteAttachment: (desktopId: string, taskId: string, attachment: RemoteAttachment) => Promise<void>;
    } | null>(null);
  feedHandlers.current = {
    openAttachment: async (item, page) => { await openAttachmentPreview(item, page); },
    openPluginViewRequest: (request) => { void presentPluginViewRequest(request); },
    openLocalPath: (path) => { void openConversationLocalPath(path); },
    copyText,
    retry,
    revise: revisePrompt,
    expandTool: (toolId) => void remote.loadToolRecord(toolId),
    openRemoteAttachment: openRemoteAttachmentPreview,
  };
  const feedCallbacks = useStableHandlers(feedHandlers.current);
  return (
    <main
      class={`shell ${sidebarOpen ? "" : "sidebar-collapsed"} ${sidebarResizing ? "sidebar-resizing" : ""} ${fullscreen ? "window-fullscreen" : ""} ${pluginViewRailVisible || remoteRailVisible ? "plugin-view-rail-visible" : ""} ${activePluginView || remotePluginViewOpen ? "plugin-view-open" : ""}`}
      style={`--sidebar-width:${sidebarWidth}px`}
    >
      <aside class="sidebar">
        <button
          class="sidebar-toggle"
          aria-label="Hide sidebar"
          title="Hide sidebar"
          onClick={() => setSidebarOpen(false)}
        >
          <PanelLeftClose />
        </button>
        <nav class="nav sidebar-primary" aria-label={zh ? '主要导航' : 'Main navigation'}>
          <button class={task?.purpose === 'assistant' && !showRemote && !showPlugins && !showSchedules && !showArchived ? 'active' : ''} onClick={async () => {
          setShowRemote(false); setShowSchedules(false); setShowPlugins(false); setShowArchived(false); setSearching(false);
          const existing = tasksRef.current.find(item => item.purpose === 'assistant' && !item.archivedAt);
          if (existing) { selectTask(existing); return; }
          const assistant = await window.shun.assistantOpen();
          setTasks(items => { const next = items.some(item => item.id === assistant.id) ? items : [assistant, ...items]; tasksRef.current = next; return next; });
          setShowSchedules(false); setShowPlugins(false); setShowArchived(false); setSearching(false); selectTask(assistant);
        }}><AssistantMark /><span>Shun</span></button>
          <button onClick={() => newTask()}><Plus /><span>{zh ? '新建任务' : 'New task'}</span><kbd>⌘N</kbd></button>
          <button onClick={() => { setShowRemote(false); setSearching(true); setSearchIndex(0); }}><Search /><span>{zh ? '搜索' : 'Search'}</span></button>
        </nav>
        <div class="tasks task-tree">
          {showRemote && (
            <div class="workspace-group loose">
              {/* Managing the relationship, then the machines it is about: one row
                  that manages the whole thing, and the remotes this Mac drives
                  listed under it. Pairing is an act about that list, not one more
                  machine sitting in it. */}
              <button class="task remote-device remote-device-manage" onClick={() => remote.setShowPair(true)}>
                <SlidersHorizontal aria-hidden="true" />
                <span class="task-title">{zh ? "管理远端设备" : "Manage Remotes"}</span>
              </button>
              {remote.desktops.map((desktop) => (
                <div class={`task remote-device ${desktop.id === remote.active?.id ? "active" : ""}`} key={desktop.id}>
                  {/* The link's state is the dot itself: green is a link that is
                      up, a turning amber dot is one coming back, grey is a link
                      that is gone. A word beside it only repeats the colour, in
                      a row that is mostly the machine's name. */}
                  <span
                    class={`remote-dot ${desktop.state}`}
                    role="img"
                    aria-label={linkStateLabel(desktop.state, zh)}
                    title={linkStateLabel(desktop.state, zh)}
                  />
                  <button class="remote-device-pick" onClick={() => remote.selectDesktop(desktop.id)}>
                    <span class="task-title">{desktop.name}</span>
                  </button>
                  <button
                    class="item-menu-trigger remote-device-actions"
                    aria-label={zh ? "设备操作" : "Device actions"}
                    aria-expanded={itemMenu === `device:${desktop.id}`}
                    onClick={(event) => {
                      event.stopPropagation();
                      const trigger = event.currentTarget.getBoundingClientRect();
                      setTaskMenuDirection(innerHeight - trigger.bottom >= 64 ? "down" : "up");
                      setTaskMenuPosition({
                        left: Math.max(10, Math.min(innerWidth - 178, trigger.left - 8)),
                        top: innerHeight - trigger.bottom >= 64 ? trigger.bottom + 5 : trigger.top - 59,
                      });
                      setItemMenu(itemMenu === `device:${desktop.id}` ? "" : `device:${desktop.id}`);
                    }}
                  >
                    <MoreHorizontal />
                  </button>
                </div>
              ))}
              {remote.desktops.map((desktop) => itemMenu === `device:${desktop.id}` && taskMenuPosition && createPortal(
                <div
                  class={`item-menu task-actions device-actions menu-${taskMenuDirection}`}
                  style={{ left: `${taskMenuPosition.left}px`, top: `${taskMenuPosition.top}px` }}
                >
                  <button onClick={() => {
                    setItemMenu("");
                    setTaskMenuPosition(null);
                    remote.selectDesktop(desktop.id);
                  }}>
                    <Monitor />
                    {zh ? "切到这台" : "Switch to this one"}
                  </button>
                  <button class="danger" onClick={() => {
                    setItemMenu("");
                    setTaskMenuPosition(null);
                    setConfirmAction({
                      title: zh ? `断开与“${desktop.name}”的配对？` : `Unpair “${desktop.name}”?`,
                      body: zh
                        ? "这台电脑不再连接那台 Shun。要在那台机器上重新生成配对码才能再连；那台机器上的任务和文件不受影响。"
                        : "This Mac stops connecting to that Shun. Pairing again means showing a new code on it. Its tasks and files are untouched.",
                      label: zh ? "断开配对" : "Unpair",
                      action: () => void remote.unpair(desktop.id),
                    });
                  }}>
                    <Unlink />
                    {zh ? "断开配对" : "Unpair"}
                  </button>
                </div>,
                document.body,
              ))}
              {!!remote.pairedDevices.length && (
                <p class="remote-group">{zh ? "配对了这台机器" : "Paired to this Mac"}</p>
              )}
              {remote.pairedDevices.map((device) => (
                <div class="task remote-device" key={device.id}>
                  <span class={`remote-dot ${device.connected ? "connected" : "offline"}`} />
                  <span class="remote-device-pick">
                    <span class="task-title">{device.name || `#${device.id.slice(0, 8)}`}</span>
                    <span class="remote-device-state">{relative(device.pairedAt, uiLanguage)}</span>
                  </span>
                  <button
                    class="item-menu-trigger remote-device-actions"
                    aria-label={zh ? "设备操作" : "Device actions"}
                    onClick={() => {
                      const name = device.name || `#${device.id.slice(0, 8)}`;
                      setConfirmAction({
                        title: zh ? `让“${name}”断开？` : `Unpair “${name}”?`,
                        body: zh
                          ? "这台机器会关掉它持有的那条链路；那台设备要重新配对才能再连。你的任务与文件不受影响。"
                          : "This Mac closes the link it holds for that device. It has to pair again to reconnect. Your tasks and files are untouched.",
                        label: zh ? "断开配对" : "Unpair",
                        action: () => void remote.forgetDevice(device.id, name),
                      });
                    }}
                  >
                    <Unlink />
                  </button>
                </div>
              ))}
            </div>
          )}
          {showArchived && (
            <div class="archive-heading">
              <Archive />
              <span>{zh ? "已归档" : "Archived"}</span>
            </div>
          )}
          {groups.map((group) => {
            const pageSize = sidebarTaskPageSize(group.workspace), limitKey = sidebarTaskGroupKey(group.workspace, showArchived),
              groupLimit = sidebarTaskLimits[limitKey] || pageSize,
              groupTasks = group.tasks.slice(0, groupLimit),
              hiddenTaskCount = group.tasks.length - groupTasks.length,
              projectLabel = workspaceLabel(group.workspace);
            return <section
              class={`workspace-group ${group.workspace ? "" : "loose"}`}
              key={group.workspace || "recents"}
            >
              {group.workspace ? (
                <div
                  class={`workspace-head ${collapsedWorkspaces.includes(group.workspace) ? "collapsed" : ""}`}
                  title={group.workspace}
                  role="button"
                  tabIndex={0}
                  aria-expanded={!collapsedWorkspaces.includes(group.workspace)}
                  onClick={(event) => {
                    if ((event.target as Element).closest(".workspace-controls")) return;
                    setCollapsedWorkspaces((items) =>
                      items.includes(group.workspace)
                        ? items.filter((item) => item !== group.workspace)
                        : [...items, group.workspace],
                    );
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") event.currentTarget.click();
                  }}
                >
                  <FolderOpen />
                  <span>{projectLabel}</span>
                  <div class="workspace-controls">
                    <button
                      class="item-menu-trigger"
                      aria-label={zh ? "项目操作" : "Project actions"}
                      aria-expanded={itemMenu === `project:${group.workspace}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        setItemMenu(
                          itemMenu === `project:${group.workspace}`
                            ? ""
                            : `project:${group.workspace}`,
                        );
                      }}
                    >
                      <MoreHorizontal />
                    </button>
                    {!showArchived && (
                      <button
                        title={zh ? `在 ${projectLabel} 中新建任务` : `New task in ${projectLabel}`}
                        onClick={() => newTask(group.workspace)}
                      >
                        <Plus />
                      </button>
                    )}
                    {itemMenu === `project:${group.workspace}` && (
                      <div class="item-menu project-actions">
                        <button
                          onClick={() => {
                            setItemMenu("");
                            void window.shun.openWorkspace(group.workspace);
                          }}
                        >
                          <FolderOpen />
                          {navigator.platform.includes("Mac")
                            ? (zh ? "在 Finder 中显示" : "Show in Finder")
                            : navigator.platform.includes("Win")
                              ? (zh ? "在文件资源管理器中显示" : "Show in File Explorer")
                              : (zh ? "在文件管理器中打开" : "Open in File Manager")}
                        </button>
                        <button
                          onClick={() => {
                            setItemMenu("");
                            void copyText(group.workspace);
                          }}
                        >
                          <Copy />
                          {zh ? "复制路径" : "Copy path"}
                        </button>
                        {showArchived ? (
                          <button
                            onClick={() =>
                              archiveProject(group.workspace, false)
                            }
                          >
                            <ArchiveRestore />
                            {zh ? "恢复" : "Restore"}
                          </button>
                        ) : (
                          <button
                            onClick={() =>
                              archiveProject(group.workspace, true)
                            }
                            disabled={group.tasks.some(isRunning)}
                          >
                            <Archive />
                            {zh ? "归档" : "Archive"}
                          </button>
                        )}
                        <button
                          class="danger"
                          onClick={() => deleteProject(group.workspace)}
                          disabled={tasks
                            .filter((x) => x.workspace === group.workspace)
                            .some(isRunning)}
                        >
                          <Trash2 />
                          {zh ? "删除" : "Delete"}
                        </button>
                      </div>
                    )}
                  </div>
                </div>
              ) : (
                <div class="workspace-label">
                  {showArchived ? (zh ? "归档任务" : "ARCHIVED TASKS") : (zh ? "最近任务" : "RECENTS")}
                </div>
              )}
              <div class={`workspace-tasks ${group.workspace && collapsedWorkspaces.includes(group.workspace) ? "collapsed" : ""}`}>
                {groupTasks.map((item) => (
                  <div class="task-row" key={item.id}>
                    <button
                      class={`task ${showRemote ? (item.id === remote.open?.taskId ? "active" : "") : (!showPlugins && !showSchedules && item.id === currentId ? "active" : "")}`}
                      onClick={() => showRemote ? remote.openTask(remote.activeId, item.id) : selectTask(item)}
                    >
                      <span class="task-title">{zh && item.title === "New task" ? "新建任务" : item.title}</span>
                      {isRunning(item) ? (
                        <span class="task-spinner loading-spinner" role="status" aria-label={zh ? "正在运行" : "Running"}>
                          <LoaderCircle aria-hidden="true" />
                        </span>
                      ) : (
                        <small>{relative(item.updatedAt, uiLanguage)}</small>
                      )}
                    </button>
                    <button
                      class="item-menu-trigger task-actions-trigger"
                      aria-label={zh ? "任务操作" : "Task actions"}
                      aria-expanded={itemMenu === `task:${item.id}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        const trigger = e.currentTarget.getBoundingClientRect(),
                          list = e.currentTarget.closest(".tasks")?.getBoundingClientRect(),
                          spaceAbove = list ? trigger.top - list.top : trigger.top,
                          spaceBelow = list ? list.bottom - trigger.bottom : innerHeight - trigger.bottom,
                          opening = itemMenu !== `task:${item.id}`,
                          direction = spaceBelow >= 116 || spaceBelow >= spaceAbove ? "down" : "up",
                          menuWidth = 168,
                          menuHeight = 102;
                        if (!opening) {
                          setItemMenu("");
                          setTaskMenuPosition(null);
                          return;
                        }
                        setTaskMenuDirection(direction);
                        setTaskMenuPosition({
                          left: Math.max(10, Math.min(innerWidth - menuWidth - 10, trigger.left - 8)),
                          top: direction === "down" ? trigger.bottom + 5 : trigger.top - menuHeight - 5,
                        });
                        setItemMenu(`task:${item.id}`);
                      }}
                    >
                      <MoreHorizontal />
                    </button>
                    {itemMenu === `task:${item.id}` && taskMenuPosition && createPortal(
                      <div
                        class={`item-menu task-actions task-actions-popover menu-${taskMenuDirection}`}
                        style={{ left: `${taskMenuPosition.left}px`, top: `${taskMenuPosition.top}px` }}
                      >
                        <button onClick={() => beginRename(item)}>
                          <FilePenLine />
                          {zh ? "重命名" : "Rename"}
                        </button>
                        {item.archivedAt ? (
                          <button onClick={() => archiveTask(item.id, false)}>
                            <ArchiveRestore />
                            {zh ? "恢复" : "Restore"}
                          </button>
                        ) : (
                          <button onClick={() => archiveTask(item.id, true)}>
                            <Archive />
                            {zh ? "归档" : "Archive"}
                          </button>
                        )}
                        <button
                          class="danger"
                          onClick={() => deleteTask(item.id)}
                        >
                          <Trash2 />
                          {zh ? "删除" : "Delete"}
                        </button>
                      </div>,
                      document.body,
                    )}
                  </div>
                ))}
                {hiddenTaskCount > 0 && <button
                  type="button"
                  class="workspace-more"
                  aria-label={zh ? `再显示 ${Math.min(pageSize, hiddenTaskCount)} 个任务` : `Show ${Math.min(pageSize, hiddenTaskCount)} more tasks`}
                  onClick={() => setSidebarTaskLimits(current => ({ ...current, [limitKey]: (current[limitKey] || pageSize) + pageSize }))}
                >
                  <ChevronDown />
                  <span>{zh ? "更多" : "More"}</span>
                  <small>+{Math.min(pageSize, hiddenTaskCount)}</small>
                </button>}
              </div>
            </section>
          })}
          {!visible.length && (
            <div class="no-results">
              {showArchived
                ? (zh ? "没有归档任务" : "No archived tasks")
                : (zh ? "还没有任务" : "No tasks yet")}
            </div>
          )}
        </div>
        <footer class="sidebar-footer">
          <nav class="nav sidebar-utilities" aria-label={zh ? '应用' : 'Application'}>
            <button aria-label={zh ? "插件" : "Plugins"} title={zh ? "插件" : "Plugins"} class={!showSchedules && showPlugins ? "active" : ""} onClick={() => { setShowPlugins(true); setShowSchedules(false); setShowRemote(false); setShowArchived(false); setSearching(false); setItemMenu(''); }}><Blocks /><span>{zh ? '插件' : 'Plugins'}</span></button>
            <details class="sidebar-devices" onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget as Node)) event.currentTarget.removeAttribute('open'); }} onKeyDown={event => { if (event.key === 'Escape') event.currentTarget.removeAttribute('open'); }}>
              <summary aria-label={zh ? "设备" : "Devices"} title={zh ? "设备" : "Devices"} class={showRemote ? 'active' : ''}><Monitor /><span>{zh ? '设备' : 'Devices'}</span><ChevronDown /></summary>
              <div class="device-menu" onClick={event => event.currentTarget.parentElement?.removeAttribute('open')}>
                <button onClick={() => void beginPairing()}><Smartphone /><span>{zh ? '连接手机' : 'Connect phone'}</span></button>
                <button onClick={() => { setShowRemote(true); setShowPlugins(false); setShowSchedules(false); setShowArchived(false); setSearching(false); setItemMenu(''); }}><Monitor /><span>{zh ? '远程电脑' : 'Remote computers'}</span></button>
              </div>
            </details>
            <button aria-label={zh ? "设置" : "Settings"} title={zh ? "设置" : "Settings"} onClick={() => setShowSettings(true)}><SettingsIcon /><span>{zh ? '设置' : 'Settings'}</span></button>
          </nav>
          <details class="sidebar-more" onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget as Node)) event.currentTarget.removeAttribute('open'); }} onKeyDown={event => { if (event.key === 'Escape') { event.currentTarget.removeAttribute('open'); event.currentTarget.querySelector('summary')?.focus(); } }}>
            <summary aria-label={zh ? '更多' : 'More'} title={zh ? '更多' : 'More'}><MoreHorizontal /></summary>
            <div onClick={() => document.querySelector('.sidebar-more')?.removeAttribute('open')}>
              <button onClick={() => { setShowSchedules(true); setShowPlugins(false); setShowRemote(false); setShowArchived(false); setSearching(false); }}><Clock />{zh ? '日程' : 'Schedule'}</button>
              <button onClick={() => { setShowArchived(x => !x); setShowRemote(false); setShowSchedules(false); setShowPlugins(false); setSearching(false); setItemMenu(''); }}><Archive />{zh ? '已归档' : 'Archived'}</button>
            </div>
          </details>
          {showUpdate && appUpdate ? (
            <button
              class={`sidebar-update ${appUpdate.status}`}
              disabled={appUpdate.status === "downloading"}
              aria-label={appUpdate.status === "ready" ? (zh ? "重启并安装更新" : "Restart and install update") : (zh ? "更新 Shun" : "Update Shun")}
              title={appUpdate.message || (appUpdate.targetVersion ? `${zh ? "新版本" : "Version"} ${appUpdate.targetVersion}` : undefined)}
              onClick={activateUpdate}
            >
              {appUpdate.status === "downloading" ? <LoaderCircle class="loading-spinner" /> : <Download />}
              <span>{appUpdate.status === "downloading"
                ? `${zh ? "下载中" : "Downloading"}${appUpdate.percent != null ? ` ${appUpdate.percent}%` : ""}`
                : appUpdate.status === "ready"
                  ? (zh ? "重启更新" : "Restart")
                  : appUpdate.status === "error"
                    ? (zh ? "重试更新" : "Retry")
                    : `${zh ? "更新" : "Update"}${appUpdate.targetVersion ? ` v${appUpdate.targetVersion}` : ""}`}</span>
            </button>
          ) : (
            <span class={`sidebar-version${import.meta.env.DEV ? " development" : ""}`} aria-label={`${zh ? "当前版本" : "Current version"} ${displayedVersion}`}>
              v{displayedVersion}
            </span>
          )}
        </footer>
      </aside>
      {sidebarOpen && <button
        class="sidebar-resizer"
        data-sidebar-resizer
        aria-label={zh ? "调整侧栏宽度" : "Resize sidebar"}
        aria-orientation="vertical"
        title={zh ? "拖动调整宽度 · 双击恢复默认" : "Drag to resize · Double-click to reset"}
        onPointerDown={beginSidebarResize}
        onKeyDown={resizeSidebarWithKeyboard}
        onDblClick={() => setSidebarWidth(defaultSidebarWidth())}
      />}
      {searching && (
        <div
          class="task-search-overlay"
          onPointerDown={(event) => {
            if (event.target === event.currentTarget) {
              setSearching(false);
              setQuery("");
            }
          }}
        >
          <section
            class="task-search-dialog"
            role="dialog"
            aria-modal="true"
            aria-label={zh ? "搜索任务" : "Search tasks"}
          >
            <div class="task-search-input">
              <Search />
              <input
                ref={searchInput}
                autoFocus
                value={query}
                placeholder={zh ? "搜索任务" : "Search tasks"}
                onInput={(event) => {
                  setQuery(event.currentTarget.value);
                  setSearchIndex(0);
                }}
                onKeyDown={(event) => {
                  if (event.key === "ArrowDown") {
                    event.preventDefault();
                    setSearchIndex((value) =>
                      Math.min(Math.max(0, searchMatches.length - 1), value + 1),
                    );
                  } else if (event.key === "ArrowUp") {
                    event.preventDefault();
                    setSearchIndex((value) => Math.max(0, value - 1));
                  } else if (event.key === "Enter" && !isComposingEnter(event, 0) && searchMatches[searchIndex]) {
                    event.preventDefault();
                    const hit = searchMatches[searchIndex];
                    openSearchResult(hit.task, hit.snippet);
                  }
                }}
              />
              <kbd>ESC</kbd>
            </div>
            <div class="task-search-results">
              <small>{zh ? "任务" : "Tasks"}</small>
              {searchMatches.map((match, index) => (
                <button
                  key={match.task.id}
                  class={index === searchIndex ? "active" : ""}
                  onPointerMove={() => setSearchIndex(index)}
                  onClick={() => openSearchResult(match.task, match.snippet)}
                >
                  <MessageCircle />
                  <span class="task-search-copy">
                    <b>{zh && match.task.title === "New task" ? "新建任务" : match.task.title}</b>
                    {match.snippet && (
                      <small class="task-search-snippet">
                        <i>{searchSnippetSource(match.snippet, zh)}</i>
                        <span>{match.snippet.before}<mark>{match.snippet.match}</mark>{match.snippet.after}</span>
                      </small>
                    )}
                  </span>
                  {match.task.workspace && <em>{workspaceLabel(match.task.workspace)}</em>}
                </button>
              ))}
              {!searchMatches.length && (
                <p>{zh ? "没有匹配任务" : "No matching tasks"}</p>
              )}
            </div>
          </section>
        </div>
      )}
      {showAssistantPanel && <AssistantPanel openSchedules={() => { setShowAssistantPanel(false); setShowSchedules(true); setShowPlugins(false); setShowArchived(false); }} language={uiLanguage} close={() => setShowAssistantPanel(false)} openTask={id => { const next = tasksRef.current.find(task => task.id === id); if (next) { selectTask(next); setShowAssistantPanel(false); } }} />}
      <section class="stage">
        {showSchedules ? (
          <ScheduledPage
            schedules={schedules}
            tasks={tasks}
            currentTaskId={currentId}
            language={uiLanguage}
            sidebarOpen={sidebarOpen}
            revealSidebar={() => setSidebarOpen(true)}
            create={async (input) => {
              const schedule = await window.shun.createSchedule(input);
              setSchedules((items) => sortSchedules([schedule, ...items.filter((item) => item.id !== schedule.id)]));
              return schedule;
            }}
            update={async (id, patch) => {
              const schedule = await window.shun.updateSchedule(id, patch);
              setSchedules((items) => sortSchedules(items.map((item) => item.id === id ? schedule : item)));
              return schedule;
            }}
            remove={async (id) => {
              const removed = await window.shun.removeSchedule(id);
              if (removed) setSchedules((items) => items.filter((item) => item.id !== id));
              return removed;
            }}
            runNow={async (id) => {
              const schedule = await window.shun.runSchedule(id);
              setSchedules((items) => sortSchedules(items.map((item) => item.id === id ? schedule : item)));
              return schedule;
            }}
            openTask={(taskId) => {
              const target = tasksRef.current.find((item) => item.id === taskId);
              if (target) selectTask(target);
            }}
            notify={notify}
          />
        ) : showPlugins ? (
          <PluginHub
            value={settings}
            views={pluginViews}
            update={setSettings}
            notify={notify}
            language={uiLanguage}
            initialSurface={pluginSurface}
            focus={pluginFocus}
            sidebarOpen={sidebarOpen}
            revealSidebar={() => setSidebarOpen(true)}
            onSkillsChanged={() => setSkillCatalogRevision((revision) => revision + 1)}
            openView={(view) => { void openPluginView(view).then((opened) => {
              if (!opened) return;
              setShowPlugins(false);
              setShowSchedules(false);
              setShowArchived(false);
            }); }}
          />
        ) : (
          <>
            <header class={task?.purpose === 'assistant' && !showRemote ? 'assistant-header' : ''}>
              {task?.purpose === 'assistant' && !showRemote && <div class="assistant-identity"><AssistantMark /><span class="assistant-presence"><i aria-hidden="true" />{running ? (zh ? '思考中' : 'Thinking') : 'Shun'}</span></div>}
              {!sidebarOpen && (
                <button
                  class="sidebar-reveal"
                  aria-label="Show sidebar"
                  title="Show sidebar"
                  onPointerDown={(event) => {
                    event.preventDefault();
                    event.stopPropagation();
                    setSidebarOpen(true);
                  }}
                  onClick={() => setSidebarOpen(true)}
                >
                  <PanelLeftOpen />
                </button>
              )}
              {!!feedTurns.length && (showRemote || task?.purpose !== 'assistant') && (
                <div class="task-heading" title={showRemote ? (remote.activeTask?.title || "") : (task?.title || (zh ? "新建任务" : "New task"))}>
                <strong>{showRemote
                  ? (remote.activeTask?.title || remote.open?.taskId || remote.active?.name || (zh ? "远端" : "Remote"))
                  : zh && task?.title === "New task" ? "新建任务" : task?.title || (zh ? "新建任务" : "New task")}</strong>
                {!showRemote && task && (
                  <button
                    class="item-menu-trigger header-task-actions"
                    aria-label={zh ? "任务操作" : "Task actions"}
                    aria-expanded={itemMenu === `header:${task.id}`}
                    onClick={(event) => {
                      event.stopPropagation();
                      const key = `header:${task.id}`,
                        opening = itemMenu !== key,
                        trigger = event.currentTarget.getBoundingClientRect(),
                        menuWidth = 168;
                      if (!opening) {
                        setItemMenu("");
                        setTaskMenuPosition(null);
                        return;
                      }
                      setTaskMenuDirection("down");
                      setTaskMenuPosition({
                        left: Math.max(10, Math.min(innerWidth - menuWidth - 10, trigger.left - 8)),
                        top: trigger.bottom + 5,
                      });
                      setItemMenu(key);
                    }}
                  >
                    <MoreHorizontal />
                  </button>
                )}
                {showRemote && remote.activeTask && (
                  // The same menu on both sides of a link, because it is the same
                  // task: whichever machine is showing it, renaming, archiving and
                  // deleting are decided about the task and carried to the machine
                  // that owns it. Which of them a row may offer is the machine's
                  // own rule, so the menu asks rather than deciding here.
                  <button
                    class="item-menu-trigger header-task-actions"
                    aria-label={zh ? "任务操作" : "Task actions"}
                    aria-expanded={itemMenu === "header:remote"}
                    onClick={(event) => {
                      event.stopPropagation();
                      const opening = itemMenu !== "header:remote",
                        trigger = event.currentTarget.getBoundingClientRect(),
                        menuWidth = 168;
                      if (!opening) {
                        setItemMenu("");
                        setTaskMenuPosition(null);
                        return;
                      }
                      setTaskMenuDirection("down");
                      setTaskMenuPosition({
                        left: Math.max(10, Math.min(innerWidth - menuWidth - 10, trigger.left - 8)),
                        top: trigger.bottom + 5,
                      });
                      setItemMenu("header:remote");
                    }}
                  >
                    <MoreHorizontal />
                  </button>
                )}
                {showRemote && remote.activeTask && itemMenu === "header:remote" && taskMenuPosition && createPortal(
                  <div
                    class="item-menu header-task-menu task-actions-popover"
                    style={{ left: `${taskMenuPosition.left}px`, top: `${taskMenuPosition.top}px` }}
                  >
                    <button onClick={() => beginRename({ id: remote.activeTask!.id, title: remote.activeTask!.title || "" })}>
                      <FilePenLine />
                      {zh ? "重命名" : "Rename"}
                    </button>
                    <button onClick={() => archiveTask(remote.activeTask!.id, true)}>
                      <Archive />
                      {zh ? "归档" : "Archive"}
                    </button>
                    <button class="danger" onClick={() => deleteTask(remote.activeTask!.id)}>
                      <Trash2 />
                      {zh ? "删除" : "Delete"}
                    </button>
                  </div>,
                  document.body,
                )}
                {task && itemMenu === `header:${task.id}` && taskMenuPosition && createPortal(
                  <div
                    class="item-menu header-task-menu task-actions-popover"
                    style={{ left: `${taskMenuPosition.left}px`, top: `${taskMenuPosition.top}px` }}
                  >
                    <button onClick={() => beginRename(task)}>
                      <FilePenLine />
                      {zh ? "重命名" : "Rename"}
                    </button>
                    {task.archivedAt ? (
                      <button onClick={() => archiveTask(task.id, false)}>
                        <ArchiveRestore />
                        {zh ? "恢复" : "Restore"}
                      </button>
                    ) : (
                      <button onClick={() => archiveTask(task.id, true)}>
                        <Archive />
                        {zh ? "归档" : "Archive"}
                      </button>
                    )}
                    <button class="danger" onClick={() => deleteTask(task.id)}>
                      <Trash2 />
                      {zh ? "删除" : "Delete"}
                    </button>
                  </div>,
                  document.body,
                )}
                </div>
              )}
              <div class="header-actions">
              {task?.purpose === 'assistant' && !showRemote && <button class="icon assistant-details" aria-label={zh ? '动态与记忆' : 'Activity & memory'} title={zh ? '动态与记忆' : 'Activity & memory'} onClick={() => setShowAssistantPanel(true)}><NotebookText /></button>}
                {/*
                  * One chip, and it names the repository of the task on screen.
                  *
                  * In Remote that is the other machine's checkout. Drawing this
                  * window's own branch here named a different project entirely — the
                  * header belongs to the task being read, not to this Mac.
                  */}
                {showRemote
                  ? Boolean(remote.repository?.branch) && <button
                    class="repository-branch remote"
                    aria-label={zh ? "打开那台机器的 Git 工作台" : "Open the Git workbench on the other machine"}
                    title={`${remote.repository?.branch} · ${zh ? `${remote.repository?.changes} 处改动` : `${remote.repository?.changes} changed`}`}
                    onClick={() => {
                      // The same act as here: the branch opens that machine's own
                      // workbench, where the checkout it names actually is — and the
                      // machine that has the package is the one that knows whether it
                      // can offer it. Asking it directly is also the only version of
                      // this that cannot fall through a branch nobody can see: a peer
                      // that cannot open the view says so, in its own words.
                      void remote.openPluginView({ pluginId: "git-workbench", viewId: "git-workbench.history", title: zh ? "Git 工作台" : "Git Workbench" });
                    }}
                  >
                    <GitBranch />
                    <span>{remote.repository?.branch}</span>
                    {Boolean(remote.repository?.changes) && <em>{remote.repository?.changes}</em>}
                  </button>
                  : task?.purpose !== 'assistant' && repository && <button
                    class="repository-branch"
                    aria-label={zh ? "打开 Git 工作台" : "Open Git Workbench"}
                    title={repository.upstream
                      ? `${repository.head} → ${repository.upstream} · ↑${repository.ahead} ↓${repository.behind}`
                      : repository.head}
                    aria-expanded={Boolean(activePluginView)}
                    onClick={toggleGitWorkbench}
                  >
                    <GitBranch />
                    <span>{repository.head || (zh ? "未命名分支" : "unnamed")}</span>
                    {(repository.ahead > 0 || repository.behind > 0) && <small>↑{repository.ahead} ↓{repository.behind}</small>}
                    {repository.files.length > 0 && <em>{repository.files.length}</em>}
                  </button>}
                {/*
                  * One pair on both sides of a link, in the same order and with the
                  * same meaning: a terminal, and what this task is running. The
                  * other machine's changes and files are not a second, private set
                  * of header controls — they are that machine's own views, reached
                  * the way they are reached there: its branch opens its workbench,
                  * and its file browser is a view in the rail beside this one.
                  */}
                {showRemote && <span class="header-utility-pair remote-utility-pair">
                  {/* A task that is not in a project has no shell to open over there, and
                      says so by not offering one. */}
                  {terminalAvailable && <button
                    class={`terminal-trigger ${remote.terminal ? "active" : ""}`}
                    aria-label={zh ? "终端" : "Terminal"}
                    aria-pressed={remote.terminal}
                    disabled={!remote.active?.connected}
                    title={remote.active?.connected ? (zh ? "在那台机器上打开终端" : "Open a terminal on the other machine") : (zh ? "链路未连接" : "The link is down")}
                    onClick={() => remote.setTerminal(!remote.terminal)}
                  >
                    <SquareTerminal />
                  </button>}
                  <button
                    class={`terminal-trigger ${remote.panel === "resources" ? "active" : ""}`}
                    aria-label={zh ? "进程" : "Processes"}
                    aria-pressed={remote.panel === "resources"}
                    title={zh ? "那台机器上的后台进程" : "Background processes on the other machine"}
                    onClick={() => { const next = remote.panel === "resources" ? "none" : "resources"; remote.setPanel(next); if (next === "resources") void remote.loadResources(); }}
                  >
                    <SlidersHorizontal />
                  </button>
                </span>}
                {!showRemote && task?.purpose !== 'assistant' && <span class="header-utility-pair">
                  {terminalAvailable && <button
                    class={`terminal-trigger ${terminalView?.boundTaskId === currentId ? "active" : ""}`}
                    aria-label={zh ? "打开 Terminal" : "Open Terminal"}
                    title="Terminal"
                    aria-expanded={terminalView?.boundTaskId === currentId}
                    onClick={() => void toggleTerminalView()}
                  >
                    <SquareTerminal />
                  </button>}
                  <button
                    ref={environmentTrigger}
                    class={`background-trigger ${activeBackgroundCount ? "active" : ""}`}
                    aria-label={zh ? "查看当前对话环境" : "View current task environment"}
                    title={zh ? "环境" : "Environment"}
                    aria-expanded={showEnvironment}
                    onClick={() => setShowEnvironment((open) => !open)}
                  >
                    <SlidersHorizontal />
                    {activeBackgroundCount > 0 && <em>{activeBackgroundCount}</em>}
                  </button>
                </span>}
              </div>
            </header>
            <div
              class={`feed ${runLayoutTask.current === feedKey ? "run-anchored" : ""} ${!feedTurns.length ? "empty-state" : ""}`}
              ref={feed}
              onScroll={(e) => {
                const node = e.currentTarget;
                const expected = programmaticScrollTop.current,
                  programmatic = expected !== null && Math.abs(node.scrollTop - expected) < 2,
                  previous = feedLastScrollTop.current,
                  direction = node.scrollTop < previous
                    ? 'backward'
                    : node.scrollTop > previous
                      ? 'forward'
                      : 'none';
                feedLastScrollTop.current = node.scrollTop;
                if (programmatic) programmaticScrollTop.current = null;
                else if (expected !== null) programmaticScrollTop.current = null;
                const latest = feedRunning
                    ? node.querySelector<HTMLElement>(`[data-turn-id="${running}"]`)
                    : null,
                  composerEdge = latest
                    ? node.parentElement?.querySelector<HTMLElement>('.dock > .context-strip, .dock > .composer')
                    : null,
                  nearEnd = feedIsNearEnd({
                    scrollTop: node.scrollTop,
                    scrollHeight: node.scrollHeight,
                    clientHeight: node.clientHeight,
                    threshold: feedScrollResumeThreshold,
                  }) || Boolean(latest && composerEdge && streamedFeedIsCaughtUp({
                    latestBottom: latest.getBoundingClientRect().bottom,
                    composerTop: composerEdge.getBoundingClientRect().top,
                    revealGap: feedStreamRevealGap,
                    threshold: feedScrollResumeThreshold,
                  }));
                const nextMode = feedScrollModeAfterScroll(
                  feedScrollMode.current,
                  {
                    programmatic,
                    direction,
                    nearEnd,
                    streaming: Boolean(feedRunning),
                  },
                );
                feedScrollMode.current = nextMode;
              }}
            >
              {showRemote && !!remote.open && !remote.view?.ready && (
                <div class="remote-loading" role="status" aria-label={zh ? "正在读取那台机器上的对话" : "Reading the conversation from the other machine"}>
                  {Array.from({ length: 5 }, (_, index) => <span class={`remote-skeleton-line w${[38, 92, 74, 84, 52][index]}`} />)}
                  <p class="remote-loading-note">{zh ? "正在读取那台机器上的对话…" : "Reading the conversation from the other machine…"}</p>
                </div>
              )}
              {showRemote && !remote.open && (
                <div class="empty">
                  <BrandMark hero />
                  {/* The dotted name is the project this task will run in — the one
                      thing here that is a choice. The machine is not a choice: it is
                      the link this window is writing over. */}
                  <h1>
                    {zh
                      ? <>在 {remote.active?.name || ""} 上开始一个新任务，项目 <span>{remote.workspace ? workspaceLabel(remote.workspace) : "待选择"}</span>？</>
                      : <>Start a new task on {remote.active?.name || ""} in <span>{remote.workspace ? workspaceLabel(remote.workspace) : "a project"}</span>?</>}
                  </h1>
                  <p>{zh ? "写第一条消息就好；项目也可以先不选。" : "Write the first message; a project is optional."}</p>
                </div>
              )}
              {showRemote && !!remote.open && remote.view?.ready && !feedTurns.length && (
                <div class="empty">
                  <span class="hero-mark">S</span>
                  <h1>{remote.activeTask?.title || remote.open.taskId}</h1>
                  <p>{zh ? "这个任务还没有对话。" : "This task has no conversation yet."}</p>
                </div>
              )}
              {!feedTurns.length && !showRemote && task?.purpose === 'assistant' && (
                <div class="empty personal-welcome">
                  <h1>{zh ? "有什么想聊的？" : "What's on your mind?"}</h1>
                </div>
              )}
              {!feedTurns.length && !showRemote && task?.purpose !== 'assistant' && (
                <div class="empty">
                  <BrandMark hero />
                  <h1>
                    {/* A project is named by its own folder everywhere else in this
                        app; the heading was the one surface still printing the whole
                        path it is reached by. */}
                    {feedWorkspace
                      ? (zh
                          ? <>我们要在 <span>{workspaceLabel(feedWorkspace)}</span> 中构建什么？</>
                          : <>What should we build in <span>{workspaceLabel(feedWorkspace)}</span>?</>)
                      : (zh ? "我们要构建什么？" : "What should we build?")}
                  </h1>
                </div>
              )}
              {!!feedTurns.length && (
                <TaskHistory
                  key={feedKey}
                  turns={feedTurns}
                  personal={task?.purpose === 'assistant' && !showRemote}
                  attachments={showRemote ? [] : (task?.attachments || [])}
                  workspace={feedWorkspace}
                  running={feedRunning}
                  language={uiLanguage}
                  retry={showRemote ? undefined : feedCallbacks.retry}
                  revise={showRemote ? undefined : feedCallbacks.revise}
                  copyText={feedCallbacks.copyText}
                  openAttachment={feedCallbacks.openAttachment}
                  openPluginViewRequest={feedCallbacks.openPluginViewRequest}
                  openLocalPath={feedCallbacks.openLocalPath}
                  hitTurnId={showRemote ? undefined : searchHit?.taskId === currentId ? searchHit.turnId : undefined}
                  onExpandTool={showRemote ? feedCallbacks.expandTool : undefined}
                  renderTurnAttachments={showRemote && remote.open ? (turn: Turn) => {
                    // What a message carried is drawn where the machine that ran it
                    // draws it: in the message's own attachment slot, above its
                    // text, in this app's own card. Only the bytes come over the
                    // link — the local cards only know this machine's files.
                    const carried = remote.view?.turns.find((item) => item.id === turn.id)?.attachments || [];
                    return carried.length ? <RemoteAttachments items={carried} compact desktopId={remote.open!.desktopId} taskId={remote.open!.taskId} open={feedCallbacks.openRemoteAttachment} /> : null;
                  } : undefined}
                  renderTurnExtra={showRemote && remote.open ? (turn: Turn) => {
                    // What a tool produced is drawn with the activity that produced
                    // it, at the size it is drawn on the machine that ran it, and
                    // read over the link by the same viewer.
                    //
                    // A file the conversation already carries is not something a
                    // turn produced: reading a picture somebody attached does not
                    // insert it a second time, and the second copy lands at the end
                    // of the answer, under rows written later — where it reads as a
                    // picture that arrived mid-reply rather than the one already in
                    // the message it belongs to.
                    const carried = new Set((remote.view?.turns || []).flatMap((item) => (item.attachments || []).map((attachment) => attachment.id)));
                    const source = remote.view?.turns.find((item) => item.id === turn.id);
                    const produced = (source?.timeline || []).flatMap((entry) => entry.type === "tool" ? entry.tool.attachments || [] : []).filter((attachment) => !carried.has(attachment.id));
                    return produced.length ? <RemoteAttachments items={produced} desktopId={remote.open!.desktopId} taskId={remote.open!.taskId} open={feedCallbacks.openRemoteAttachment} /> : null;
                  } : undefined}
                />
              )}
            </div>
            <div class="dock" ref={dock}>
              {showRemote && remote.open && !!remote.view?.queue.length && (
                <QueuedMessages
                  items={remote.view.queue}
                  language={uiLanguage}
                  edit={remote.recallQueued}
                  sendNow={remote.sendQueuedNow}
                  remove={remote.discardQueued}
                />
              )}
              {!showRemote && task?.purpose !== 'assistant' && projectMenu && !isTaskWorkspaceLocked(task) && (
                <div class="project-menu">
                  <div class="project-search">
                    <Search />
                    <input
                      autoFocus
                      value={projectQuery}
                      placeholder="Search projects"
                      onInput={(e) => setProjectQuery(e.currentTarget.value)}
                    />
                  </div>
                  <button
                    class={!task?.workspace ? "active" : ""}
                    onClick={() => setDraftWorkspace("")}
                  >
                    <MessageCircle />
                    <span>Standalone task</span>
                    {!task?.workspace && <Check />}
                  </button>
                  {matchingWorkspaces.map((path) => (
                    <button
                      class={path === task?.workspace ? "active" : ""}
                      title={path}
                      onClick={() => setDraftWorkspace(path)}
                    >
                      <FolderOpen />
                      <span>{workspaceLabel(path)}</span>
                      {path === task?.workspace && <Check />}
                    </button>
                  ))}
                  <div class="project-menu-line" />
                  <button onClick={chooseWorkspace}>
                    <Plus />
                    <span>New project</span>
                  </button>
                </div>
              )}
              {!showRemote && workspaceUnavailable && task?.workspace && (
                <div class="workspace-unavailable" role="alert">
                  <TriangleAlert />
                  <span>
                    <b>{zh ? "Workspace 已移动或删除" : "Workspace moved or deleted"}</b>
                    <small title={task.workspace}>{task.workspace}</small>
                  </span>
                  <button disabled={Boolean(running) || relocatingWorkspace} onClick={() => void relocateCurrentWorkspace()}>
                    {relocatingWorkspace ? (zh ? "正在重新关联…" : "Relocating…") : (zh ? "重新定位文件夹" : "Relocate folder")}
                  </button>
                </div>
              )}
              {showRemote && !remote.open && (
                <div class="context-strip">
                  {/* A task on the other machine belongs to one of its folders, and
                      the folder is chosen there: its own tasks name the projects it
                      works in, and any other folder is walked to over the link. */}
                  <div class="draft-project-control">
                    <button
                      class="project-trigger"
                      title={remote.workspace || (zh ? "选择那台机器上的项目" : "Choose a project on the other machine")}
                      onClick={() => setRemoteProjectMenu((open) => !open)}
                    >
                      <FolderOpen />
                      <span>{remote.workspace ? workspaceLabel(remote.workspace) : (zh ? "选择项目" : "Choose project")}</span>
                      <ChevronDown />
                    </button>
                    {!!remote.workspace && (
                      <button
                        class="detach-project"
                        aria-label={zh ? "不在项目里" : "No project"}
                        title={zh ? "不在项目里" : "No project"}
                        onClick={() => chooseRemoteWorkspace("")}
                      >
                        <X />
                      </button>
                    )}
                  </div>
                </div>
              )}
              {showRemote && !remote.open && remoteProjectMenu && (
                <div class="project-menu">
                  <div class="project-search">
                    <Search />
                    <input
                      autoFocus
                      value={remoteProjectQuery}
                      placeholder={zh ? "搜索那台机器上的项目" : "Search projects over there"}
                      onInput={(e) => setRemoteProjectQuery(e.currentTarget.value)}
                    />
                  </div>
                  <button class={!remote.workspace ? "active" : ""} onClick={() => { setRemoteProjectQuery(""); chooseRemoteWorkspace(""); }}>
                    <MessageCircle />
                    <span>{zh ? "不指定项目" : "Standalone task"}</span>
                    {!remote.workspace && <Check />}
                  </button>
                  {matchingRemoteWorkspaces.map((path) => (
                    <button
                      class={path === remote.workspace ? "active" : ""}
                      title={path}
                      key={path}
                      onClick={() => { setRemoteProjectQuery(""); chooseRemoteWorkspace(path); }}
                    >
                      <FolderOpen />
                      <span>{workspaceLabel(path)}</span>
                      {path === remote.workspace && <Check />}
                    </button>
                  ))}
                  <div class="project-menu-line" />
                  <button onClick={() => { setRemoteProjectQuery(""); setRemoteProjectMenu(false); void remote.browseWorkspace(); }}>
                    <Plus />
                    <span>{zh ? "浏览那台机器的文件夹…" : "Browse folders over there…"}</span>
                  </button>
                </div>
              )}
              {/* This strip names *this* machine's project, and a task that already
                  has messages is locked to its project, so it belongs to the draft.
                  Remote keeps the local surface mounted, so unguarded it put this
                  machine's project chip beside the one that names the other
                  machine's folder. */}
              {!showRemote && task?.purpose !== 'assistant' && !turns.length && (
                <div class="context-strip">
                  <div class="draft-project-control">
                    <button
                      class="project-trigger"
                      title={task?.workspace || "Choose project"}
                      onClick={() => setProjectMenu((x) => !x)}
                    >
                      <FolderOpen />
                      <span>{workspace}</span>
                      <ChevronDown />
                    </button>
                    {!!task?.workspace && (
                      <button
                        class="detach-project"
                        aria-label={zh ? "移除关联项目" : "Detach project"}
                        title={zh ? "移除关联项目" : "Detach project"}
                        onClick={detachWorkspace}
                      >
                        <X />
                      </button>
                    )}
                  </div>
                </div>
              )}
              {!!queued.filter((x) => x.taskId === currentId).length && !showRemote && (
                <QueuedMessages
                  items={queued.filter((x) => x.taskId === currentId)}
                  language={uiLanguage}
                  edit={editQueuedPrompt}
                  sendNow={sendQueuedNow}
                  remove={(item) => setQueued((q) => q.filter((y) => y.id !== item.id))}
                />
              )}
              {!!matchingCommands.length && (
                <div ref={slashMenu} class="slash-menu" role="listbox" aria-label={zh ? "命令" : "Commands"}>
                  {matchingCommands.map((command, index) => {
                    const Icon = command.icon;
                    return (
                    <Fragment key={command.id}>
                    {isSkillCommand(command) && !isSkillCommand(matchingCommands[index - 1]) && <div class="slash-menu-section">{zh ? "Skills" : "Skills"}</div>}
                    <button
                      key={command.id}
                      type="button"
                      role="option"
                      aria-selected={index === slashIndex}
                      disabled={command.disabled}
                      class={index === slashIndex ? "selected" : ""}
                      onPointerMove={() => setSlashIndex(index)}
                      onClick={() => {
                        selectSlashCommand(command);
                      }}
                    >
                      <Icon />
                      <span>
                        <b>{zh ? command.labelZh : command.label}</b>
                        {/* A Skill is named, not typed: its row carries the name and
                            what it does, and no slug — the word after the slash is
                            the peer's to resolve, and one built from a display name
                            wrapped the row it was drawn in. */}
                        {!isSkillCommand(command) && <code>{command.name}</code>}
                      </span>
                      <small>{zh ? command.detailZh : command.detail}</small>
                    </button>
                    </Fragment>
                  )})}
                </div>
              )}
              <div
                class={`composer ${attachmentDrag ? "attachment-drag" : ""}`}
                onDragEnter={(event) => { if (event.dataTransfer?.types.includes('Files')) { event.preventDefault(); setAttachmentDrag(true); } }}
                onDragOver={(event) => { if (event.dataTransfer?.types.includes('Files')) { event.preventDefault(); event.dataTransfer.dropEffect = 'copy'; } }}
                onDragLeave={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node)) setAttachmentDrag(false); }}
                onDrop={(event) => { event.preventDefault(); setAttachmentDrag(false); const files = Array.from(event.dataTransfer?.files || []); if (showRemote) void remote.attachFilesFrom(files); else void importDroppedAttachments(files); }}
              >
                {attachmentDrag && <div class="attachment-drop-hint"><Upload />{zh ? "拖放文件到这里" : "Drop files here"}</div>}
                {selectedSkill && <div class="selected-skill-chip"><span class={`plugin-logo selected-skill-logo ${selectedSkill.icon || "plugin"}`} aria-hidden="true"><PluginLogoGlyph icon={selectedSkill.icon || "plugin"} /></span><b>{selectedSkill.name}</b><button type="button" aria-label={zh ? `取消 ${selectedSkill.name}` : `Remove ${selectedSkill.name}`} onClick={() => setSelectedSkillByTask((selected) => { const next = { ...selected }; delete next[currentId]; return next; })}><X /></button></div>}
                {/* The same chip for a Skill the other machine holds: it is chosen
                    here and run there, so what this window shows is the name it is
                    about to hand over, and taking it back is the same click. */}
                {showRemote && remote.selectedSkill && <div class="selected-skill-chip remote"><span class="plugin-logo selected-skill-logo plugin" aria-hidden="true"><PluginLogoGlyph icon="plugin" /></span><b>{remote.selectedSkill.name}</b><button type="button" aria-label={zh ? `取消 ${remote.selectedSkill.name}` : `Remove ${remote.selectedSkill.name}`} onClick={() => remote.chooseSkill(null)}><X /></button></div>}
                {/* A file is in the composer from the moment it was pasted, dropped,
                    or chosen, on either side of a link: the cards a remote message
                    carries are the same cards this machine draws its own in, and
                    what is still on its way is the same card with the spinner. */}
                {showRemote && !!remote.pendingAttachments.length && (
                  <div class="attachment-cards remote-media">
                    {remote.pendingAttachments.map((item) => (
                      <RemoteAttachmentCard
                        key={item.key}
                        desktopId={item.desktopId}
                        taskId={item.taskId}
                        attachment={{ id: item.id, name: item.name, kind: item.kind, sizeBytes: item.size, ...(item.preview ? { preview: item.preview } : {}) }}
                        pending={!item.id}
                        compact={false}
                        remove={() => remote.setPendingAttachments((current) => current.filter((entry) => entry.key !== item.key))}
                        open={openRemoteAttachmentPreview}
                      />
                    ))}
                  </div>
                )}
                {!showRemote && !!pendingAttachments.length && <AttachmentCards items={pendingAttachments} remove={(item) => void removePendingAttachment(item)} open={(item) => void openAttachmentPreview(item)} compact={false} />}
                {!showRemote && modelMenu && (
                  <div class="picker model-picker">
                    {composerModels.primary.map(
                      (model) => (
                        <button
                          class={model.id === selectedModelId ? "active" : ""}
                          onClick={() => selectComposerModel(model)}
                        >
                          <Cpu />
                          <span>
                            <b>{model.name || model.id}</b>
                            <small>{provider?.name || "Provider"}</small>
                          </span>
                          <Check />
                        </button>
                      ),
                    )}
                    {!!composerModels.older.length && <button class={`model-more ${showOlderModels ? "open" : ""}`} onClick={() => setShowOlderModels((current) => !current)}><ListRestart /><span><b>{zh ? "更多模型" : "More models"}</b><small>{composerModels.older.length} {zh ? "个历史或次要模型" : "older or secondary"}</small></span><ChevronDown /></button>}
                    {showOlderModels && <div class="model-picker-history">{composerModels.older.map((model) => <button class={model.id === selectedModelId ? "active" : ""} onClick={() => selectComposerModel(model)}><Cpu /><span><b>{model.name || model.id}</b><small>{provider?.name || "Provider"}</small></span><Check /></button>)}</div>}
                    <div class="model-picker-separator" />
                    <button
                      onClick={() => {
                        setModelMenu(false);
                        setShowSettings(true);
                      }}
                    >
                      <SettingsIcon />
                      <span>
                        <b>{zh ? "模型设置" : "Model settings"}</b>
                      </span>
                    </button>
                  </div>
                )}
                <textarea
                  ref={input}
                  rows={1}
                  value={showRemote ? remote.draft : text}
                  placeholder={
                    showRemote
                      ? (remote.open
                        ? (zh ? "继续这个对话…" : "Continue this conversation…")
                        : (zh ? `在 ${remote.active?.name || "那台 Shun"} 上开始新任务…` : `Start a new task on ${remote.active?.name || "that Shun"}…`))
                      : task?.workspace
                        ? (zh ? "让 Shun 构建、检查或修复…" : "Ask Shun to build, inspect, or fix…")
                        : (zh ? "询问 Shun…" : "Ask Shun anything…")
                  }
                  disabled={showRemote && (!remote.active?.connected || remote.sending)}
                  onInput={(e) => showRemote ? remote.setDraft(e.currentTarget.value) : setText(e.currentTarget.value)}
                  onPaste={(event) => pasteIntoComposer(event)}
                  onCompositionStart={() => { compositionEndedAt.current = Number.POSITIVE_INFINITY; }}
                  onCompositionEnd={() => { compositionEndedAt.current = Date.now(); }}
                  onKeyDown={(e) => {
                    // Enter belongs to the input method while it is composing, so
                    // submitting here would send a half-typed word.
                    if (isComposingEnter(e, compositionEndedAt.current)) return;
                    if (matchingCommands.length) {
                      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                        e.preventDefault();
                        const direction = e.key === "ArrowDown" ? 1 : -1;
                        setSlashIndex((index) => (index + direction + matchingCommands.length) % matchingCommands.length);
                        return;
                      }
                      if ((e.key === "Enter" && !e.shiftKey) || e.key === "Tab") {
                        e.preventDefault();
                        selectSlashCommand(matchingCommands[slashIndex] || matchingCommands[0]);
                        return;
                      }
                    }
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      if (showRemote) {
                        const prompt = remote.draft.trim();
                        if (prompt && executeSlashCommand(prompt)) return;
                        // Command/Ctrl + Enter explicitly queues; plain Enter follows settings.
                        void (remote.open ? remote.send(!(e.metaKey || e.ctrlKey) && settings.sendWhileRunning !== 'queue') : remote.startRemoteTask());
                      }
                      else submit(!(e.metaKey || e.ctrlKey) && settings.sendWhileRunning !== 'queue');
                    }
                  }}
                />
                <div class={`bar${showRemote ? " remote-bar" : ""}`}>
                  {showRemote ? <>
                    <button
                      class="attach-file"
                      title={zh ? "把文件发送到那台机器" : "Send files to the other machine"}
                      aria-label={zh ? "添加文件" : "Attach files"}
                      disabled={!remote.active?.connected || remote.sending}
                      onClick={() => void remote.attachFiles()}
                    >
                      <Paperclip />
                    </button>
                    {/* The meter is what carries the bar's right-hand placement: every
                        other conversation renders it whether or not there is a reading
                        yet, and leaving it out here put the controls in a row on the
                        left the moment a new task was being written. */}
                    <ContextMeter
                      value={remoteContext}
                      modelWindow={remoteModelWindow || settings.contextWindow}
                      maxOutputTokens={remoteModelOutput || settings.maxTokens}
                      language={uiLanguage}
                    />
                    <button class="model-btn" aria-expanded={remote.modelMenu} disabled={!remote.open} onClick={() => remote.toggleModelMenu()}>
                      <span class="model-label">{remote.remoteModels.selected || (zh ? "模型" : "Model")}</span>
                      <ChevronDown />
                    </button>
                    {remote.modelMenu && <div class="picker model-picker">
                      {remote.remoteModels.models.map((model) => (
                        <button class={model.id === remote.remoteModels.selected ? "active" : ""} key={model.id} onClick={() => void remote.selectModel(model.id)}>
                          <Cpu />
                          <span><b>{model.name || model.id}</b><small>{remote.active?.name || "Remote"}</small></span>
                          <Check />
                        </button>
                      ))}
                      {!remote.remoteModels.models.length && <button disabled><Cpu /><span><b>{zh ? "那台机器还没有可用的模型" : "The other machine has no models"}</b><small>{zh ? "需要在那台机器上配置" : "Configure it there"}</small></span></button>}
                    </div>}
                    {remote.open && remote.view?.status === "running" && !remote.draft.trim() && !remote.pendingAttachments.length
                      ? <button class="send stop" aria-label="Stop" title={zh ? "停止" : "Stop"} onClick={() => void remote.command("task.run.cancel", { taskId: remote.open!.taskId })}><Square /></button>
                      : remote.compacting
                        // The other machine is compacting: the same control the
                        // machine that owns the task shows while it does, and the
                        // same reason — a message sent now is one it refuses.
                        ? <button class="send" aria-label={zh ? "正在压缩上下文" : "Compacting context"} disabled><LoaderCircle class="loading-spinner" /></button>
                        : <button
                        class="send"
                        aria-label={remote.active?.connected ? (zh ? "发送" : "Send") : (zh ? "链路断开" : "Link down")}
                        title={remote.active?.connected ? undefined : (zh ? "链路断开，正在自动重连" : "Link down — reconnecting automatically")}
                        disabled={!remote.active?.connected || remote.sending || !remote.draft.trim()}
                        onClick={event => void (remote.open ? remote.send(!(event.metaKey || event.ctrlKey) && settings.sendWhileRunning !== 'queue') : remote.startRemoteTask())}
                      >{remote.sending ? <LoaderCircle class="loading-spinner" /> : <ArrowUp />}</button>}
                  </> : <>
                  <button class="attach-file" title={zh ? "添加文件" : "Attach files"} aria-label={zh ? "添加文件" : "Attach files"} onClick={() => void chooseAttachments()}>
                    <Paperclip />
                  </button>
                  {(showRemote || task?.purpose !== 'assistant') && <ContextMeter
                    value={activeContext}
                    modelWindow={selectedModelDefinition?.contextWindow || settings.contextWindow}
                    maxOutputTokens={selectedModelDefinition?.maxOutputTokens || settings.maxTokens}
                    language={uiLanguage}
                  />}
                  <button
                    class="model-btn"
                    aria-expanded={modelMenu}
                    onClick={() => {
                      setModelMenu(!modelMenu);
                    }}
                  >
                    <span class="model-label">{selectedModelId || (zh ? "配置模型" : "Set up model")}</span>
                    <ChevronDown />
                  </button>
                  {running && !text.trim() && !pendingAttachments.length ? (
                    <button
                      class="send stop"
                      aria-label="Stop"
                      onClick={() => task?.conversationSource === 'service' ? void window.shunHost.call('task.stop', { taskId: task.id }) : window.shun.cancel(running)}
                    >
                      <Square />
                    </button>
                  ) : compacting ? (
                    <button
                      class="send"
                      aria-label={zh ? "正在压缩上下文" : "Compacting context"}
                      disabled
                    >
                      <LoaderCircle class="loading-spinner" />
                    </button>
                  ) : (
                    <button
                    class="send"
                    aria-label="Send"
                    disabled={workspaceUnavailable || (!text.trim() && !pendingAttachments.length)}
                      onClick={event => submit(!(event.metaKey || event.ctrlKey) && settings.sendWhileRunning !== 'queue')}
                    >
                      <ArrowUp />
                    </button>
                  )}
                  </>}
                </div>
              </div>
            </div>
          </>
        )}
        {terminalView?.boundTaskId === currentId && <TerminalPanel view={terminalView} language={uiLanguage} close={closeTerminalView} />}
        {showRemote && <RemotePanels session={remote} language={uiLanguage} notify={notify} confirm={setConfirmAction} />}
      </section>
      {activePluginView && <PluginViewHost
        view={activePluginView}
        fileSelection={activePluginView.pluginId === "file-manager" && task ? pluginFileSelections[task.id] : undefined}
        resourceTarget={activePluginView.activation?.localEndpoints && task ? pluginResourceTargets[task.id] : undefined}
        language={uiLanguage}
        theme={settings.theme}
        accent={settings.accent}
        close={() => closePluginView(currentId)}
      />}
      {/*
        * A view of the other machine's packages, in this window's own chrome.
        *
        * The interface is that machine's file, served through a tunnel this
        * machine answers, so it is the same interface on both machines — and the
        * frame, the resizer, and the full-surface rule are this app's, so it sits
        * here the way any view sits here.
        */}
      {showRemote && (remote.pluginView || remote.pluginViewOpening) && <PluginViewHost
        // The placeholder is the descriptor with nothing behind it yet: the panel
        // is drawn from the title and icon the rail already knows, and its body
        // says what is happening until the interface itself arrives.
        view={remote.pluginView?.view || {
          pluginId: remote.pluginViewOpening!.pluginId,
          viewId: remote.pluginViewOpening!.viewId,
          title: remote.pluginViewOpening!.title,
          ...(remote.pluginViewOpening!.icon ? { icon: remote.pluginViewOpening!.icon } : {}),
          ...(remote.pluginViewOpening!.iconUrl ? { iconUrl: remote.pluginViewOpening!.iconUrl } : {}),
          location: "workspace.right",
          url: "",
          permissions: [],
          workspace: "required",
          rail: "workspace",
          launch: ["user"],
          accessToken: "",
          boundWorkspace: "",
          boundTaskId: remote.open?.taskId || "",
          workspaceRoot: "",
        } as PluginViewContribution}
        frameUrl={remote.pluginView?.frameUrl}
        invoke={remote.pluginView ? remote.invokePluginView : undefined}
        language={uiLanguage}
        theme={settings.theme}
        accent={settings.accent}
        close={() => remote.closePluginView()}
      />}
      {remoteRailVisible && <nav class="plugin-view-activity" aria-label={zh ? "插件视图" : "Plugin views"}>
        <div>{remoteRailViews.map((view) => {
          const key = `${view.pluginId}:${view.viewId}`, active = key === remoteRailOpenKey;
          return <button class={active ? "active" : ""} aria-label={view.title} aria-pressed={active} title={view.title} onClick={() => toggleRemotePluginView(view)}>{view.pluginId === "file-manager" ? <Folder /> : <PluginLogoGlyph icon={view.icon || "plugin"} iconUrl={view.iconUrl} />}</button>;
        })}</div>
      </nav>}
      {pluginViewRailVisible && <nav class="plugin-view-activity" aria-label={zh ? "插件视图" : "Plugin views"}>
        <div>{pluginRailViews.map((view) => {
          const key = `${view.pluginId}:${view.viewId}`, active = key === openPluginViewId;
          return <button class={active ? "active" : ""} aria-label={view.title} aria-pressed={active} title={view.title} onClick={() => active ? closePluginView(currentId) : void openPluginView(view)}>{view.pluginId === "file-manager" ? <Folder /> : <PluginLogoGlyph icon={view.icon} iconUrl={view.iconUrl} />}</button>;
        })}</div>
        <button class="plugin-view-manage" aria-label={zh ? "管理插件" : "Manage plugins"} title={zh ? "管理插件" : "Manage plugins"} onClick={() => { closePluginView(currentId); setShowPlugins(true); setPluginSurface("plugins"); }}><Blocks /></button>
      </nav>}
      {showSettings && (
        <SettingsPage
          value={settings}
          models={models}
          close={() => setShowSettings(false)}
          update={setSettings}
          exportTask={exportTask}
          importTask={importTask}
          notify={notify}
        />
      )}
      {showEnvironment && (
        <EnvironmentPanel
          items={backgrounds}
          output={backgroundOutput}
          task={task}
          repository={repository}
          changeCount={repository?.files.length ?? changeCount}
          attachments={task?.attachments || []}
          trigger={environmentTrigger.current}
          language={uiLanguage}
          close={() => setShowEnvironment(false)}
          review={() => { setShowEnvironment(false); review(); }}
          openAttachment={(attachment) => { setShowEnvironment(false); void openAttachmentPreview(attachment); }}
          openEndpoint={(url) => { if (task) { setShowEnvironment(false); void openBrowserPreview(url, task); } }}
          stop={(item) => void window.shun.backgroundStop(item.sessionId, item.id)}
        />
      )}
      {renameTarget && (
        <div
          class="veil rename-veil"
          onPointerDown={(event) => event.target === event.currentTarget && setRenameTarget(null)}
        >
          <form
            class="rename-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="rename-title"
            onPointerDown={(event) => event.stopPropagation()}
            onSubmit={(event) => {
              event.preventDefault();
              commitRename();
            }}
          >
            <h2 id="rename-title">{zh ? "重命名任务" : "Rename task"}</h2>
            <input
              ref={renameInput}
              autoFocus
              value={renameTarget.value}
              maxLength={120}
              onInput={(event) => setRenameTarget({ ...renameTarget, value: event.currentTarget.value })}
              onKeyDown={(event) => {
                if (event.key === "Escape") setRenameTarget(null);
              }}
            />
            <div>
              <button type="button" onClick={() => setRenameTarget(null)}>
                {zh ? "取消" : "Cancel"}
              </button>
              <button class="primary" type="submit" disabled={!renameTarget.value.trim()}>
                {zh ? "保存" : "Save"}
              </button>
            </div>
          </form>
        </div>
      )}

      {confirmAction && (
        <div
          class="veil confirm-veil"
          onPointerDown={(e) =>
            e.target === e.currentTarget && dismissConfirmAction()
          }
        >
          <div
            class="confirm-dialog"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="confirm-title"
            onPointerDown={(e) => e.stopPropagation()}
          >
            <div class="confirm-icon">
              <Trash2 />
            </div>
            <h2 id="confirm-title">{confirmAction.title}</h2>
            <p>{confirmAction.body}</p>
            <div>
              <button onClick={dismissConfirmAction}>{zh ? "取消" : "Cancel"}</button>
              <button
                class="danger"
                onClick={() => {
                  const action = confirmAction.action;
                  setConfirmAction(null);
                  void action();
                }}
              >
                {confirmAction.label}
              </button>
            </div>
          </div>
        </div>
      )}
      {(attachmentPreview || previewLoading) && (
        <div class="veil attachment-preview-veil" onPointerDown={(event) => { if (event.target === event.currentTarget) closeAttachmentPreview(); }}>
          <section
            class={`attachment-preview-dialog ${navigator.platform.includes("Mac") ? "mac-titlebar" : ""} ${previewImage ? "image-preview" : "text-preview"}`}
            role="dialog"
            aria-modal="true"
            aria-label={zh ? "附件预览" : "Attachment preview"}
            onPointerDown={(event) => event.stopPropagation()}
          >
            {/* A picture's viewer is the picture, and nothing frames it: no header,
                no title, no toolbar — one control, floating, that leaves. What is
                done with the file itself is on the picture, where the right-click
                menu already offers it. A document keeps its header, because its
                name and its size are what tell one attachment from another. */}
            {previewImage
              ? <button class="attachment-preview-close" aria-label={zh ? "关闭" : "Close"} onClick={closeAttachmentPreview}><X /></button>
              : <header>
                <span class="attachment-preview-title"><i><AttachmentTypeIcon item={attachmentPreview?.attachment} /></i><span><b>{attachmentPreview?.attachment.name || (zh ? "正在载入…" : "Loading…")}</b>{attachmentPreview && <small>{attachmentLabel(attachmentPreview.attachment)} · {formatAttachmentSize(attachmentPreview.attachment.size)}</small>}</span></span>
                <span class="attachment-preview-actions">
                  <button aria-label={zh ? "关闭" : "Close"} onClick={closeAttachmentPreview}><X /></button>
                </span>
              </header>}
            <div class={`attachment-preview-body ${attachmentPreview?.mode || "loading"}`}>
              {previewLoading && !attachmentPreview ? <LoaderCircle class="attachment-preview-spinner loading-spinner" /> : attachmentPreview?.mode === 'image' ? <div ref={imagePreviewStage} class={`attachment-image-stage ${imageViewport.zoom > 1 ? "zoomed" : ""} ${imagePanning ? "panning" : ""}`} onClick={closeImagePreviewFromBlank} onWheel={(event) => { event.preventDefault(); zoomImageBy(Math.exp(-event.deltaY * 0.0015), event.clientX, event.clientY); }} onPointerDown={beginImagePan} onPointerMove={moveImagePan} onPointerUp={endImagePan} onPointerCancel={endImagePan} onDblClick={resetImageViewport}><div class="attachment-image-backdrop" aria-hidden="true" style={{ backgroundImage: `url(data:${attachmentPreview.mimeType};base64,${attachmentPreview.data})` }} /><img ref={imagePreviewImage} draggable={false} src={`data:${attachmentPreview.mimeType};base64,${attachmentPreview.data}`} alt={attachmentPreview.attachment.name} style={{ width: imageFit.width ? `${imageFit.width}px` : "auto", height: imageFit.height ? `${imageFit.height}px` : "auto", transform: `translate3d(${imageViewport.x}px,${imageViewport.y}px,0) scale(${imageViewport.zoom})` }} onLoad={() => { resetImageViewport(); fitImageToStage(); }} onDragStart={(event) => event.preventDefault()} onContextMenu={(event) => { event.preventDefault(); showAttachmentImageMenu(); }} /></div> : <pre>{attachmentPreview?.content || attachmentPreview?.warning || (zh ? "没有可预览的内容。" : "No previewable content.")}</pre>}
            </div>
            {attachmentPreview?.pages && attachmentPreview.pages > 1 && <footer><button disabled={(attachmentPreview.page || 1) <= 1 || previewLoading} onClick={() => void openAttachmentPreview(attachmentPreview.attachment, (attachmentPreview.page || 1) - 1)}><ChevronUp />{zh ? "上一页" : "Previous"}</button><span>{attachmentPreview.page || 1} / {attachmentPreview.pages}</span><button disabled={(attachmentPreview.page || 1) >= attachmentPreview.pages || previewLoading} onClick={() => void openAttachmentPreview(attachmentPreview.attachment, (attachmentPreview.page || 1) + 1)}>{zh ? "下一页" : "Next"}<ChevronDown /></button></footer>}
          </section>
        </div>
      )}
      {pairingDialog && (
        <PairingDialog
          state={pairingDialog}
          language={uiLanguage}
          close={() => setPairingDialog(null)}
          retry={() => void beginPairing()}
        />
      )}
      <ToastViewport items={toasts} />
    </main>
  );
}

const remotePreviewCache = new Map<string, Promise<string>>();

/**
 * What a link's dot means, in words for the people who cannot see the colour.
 *
 * The dot is the state of a paired machine, so it is the dot that carries it:
 * green is a link that is up, a turning amber dot is one that is coming back,
 * grey is one that is gone. The label is what a screen reader and a hover read,
 * instead of a second copy of it printed in the row.
 */
function linkStateLabel(state: RemoteDesktopState["state"], zh: boolean) {
  if (state === "connected") return zh ? "已连接" : "Connected";
  if (state === "connecting") return zh ? "正在连接" : "Connecting";
  return zh ? "已断开" : "Offline";
}

/**
 * The context meter on a remote conversation reads the other machine's own
 * number: the latest reading it reported, whichever turn carried it. The
 * window it is drawn against stays this machine's, because that is the meter
 * the person is looking at.
 */
function remoteContextMeter(view: RemoteTaskView | null) {
  const turns = view?.turns || [];
  for (let index = turns.length - 1; index >= 0; index -= 1) {
    const reading = turns[index].context;
    const used = reading?.used || 0, total = reading?.total || 0;
    if (!used && !total) continue;
    const categories = reading?.breakdown;
    return {
      state: "ready" as const,
      usedTokens: used,
      budgetTokens: total,
      usedCharacters: used * 3,
      budgetCharacters: total * 3,
      // The peer's reading, in the shape this window's own popover reads: the
      // breakdown belongs to the machine that took it, so it travels rather than
      // being estimated again here from a prompt this window cannot see.
      ...(categories
        ? {
            breakdown: {
              systemTokens: categories.system,
              toolTokens: categories.tools,
              mcpTokens: categories.mcp,
              conversationTokens: categories.conversation,
              estimated: true as const,
            },
          }
        : {}),
    };
  }
  return undefined;
}

function remotePreviewUrl(desktopId: string, taskId: string, attachmentId: string) {
  const key = `${desktopId}:${taskId}:${attachmentId}`;
  const cached = remotePreviewCache.get(key);
  if (cached) return cached;
  if (remotePreviewCache.size > 24) {
    const oldest = remotePreviewCache.keys().next().value;
    if (oldest) remotePreviewCache.delete(oldest);
  }
  const value = window.shun.requestRemoteDesktop(desktopId, "attachment.preview", { taskId, attachmentId })
    .then((result) => {
      const preview = result as { mimeType: string; data: string };
      return `data:${preview.mimeType};base64,${preview.data}`;
    })
    .catch((error) => {
      remotePreviewCache.delete(key);
      throw error;
    });
  remotePreviewCache.set(key, value);
  return value;
}

/**
 * A file on the other machine, drawn in the card this app draws a file in.
 *
 * It is the same card a local file gets — the compact one for what a message
 * carried, the wider tool frame for what a tool produced, the composer's own card
 * for one waiting to be sent — because it is the same thing to the person reading
 * it: only the bytes come over the link. A picture is shown from whichever bytes
 * are nearest: this window's own memory for one still being sent, the other
 * machine's for one it already has.
 */
function RemoteAttachmentCard({ desktopId, taskId, attachment, pending = false, compact, adaptive = false, remove, open }: {
  desktopId: string;
  taskId: string;
  attachment: { id: string; name: string; kind: RemoteAttachment['kind']; sizeBytes?: number; width?: number; height?: number; preview?: File };
  /** Not on the other machine yet: the card is here, the file is on its way. */
  pending?: boolean;
  compact: boolean;
  /** The only picture in its group: it is drawn at its own shape, not in a tile. */
  adaptive?: boolean;
  remove?: () => void;
  open: (desktopId: string, taskId: string, attachment: RemoteAttachment) => void;
}) {
  const image = attachment.kind === "image",
    // The shape comes from whoever knows it first: the attachment, which the
    // machine that stored it measured, or the picture itself when it arrives.
    // Until then the card keeps the tile it has always had rather than guessing.
    [measured, setMeasured] = useState<ImageDimensions | undefined>(),
    shape = attachment.width && attachment.height ? { width: attachment.width, height: attachment.height } : measured,
    thumb = image
      ? <RemoteImageThumb desktopId={desktopId} taskId={taskId} attachmentId={attachment.id} name={attachment.name} preview={attachment.preview} onImageDimensions={adaptive ? setMeasured : undefined} />
      : <><span class={`attachment-thumb ${attachment.kind}`}><AttachmentTypeIcon item={attachment} /></span><span class="attachment-copy"><b>{attachment.name}</b><small>{remoteAttachmentDetail(attachment)}</small></span></>;
  return <div
    class={`attachment-card ${compact ? "compact" : ""} ${image ? "image-card" : ""} ${adaptive && shape ? "adaptive-image-card" : ""} ${pending ? "pending" : ""}`}
    style={adaptive ? adaptiveImageCardStyle(shape) : undefined}
    // A picture from the other machine is copied or saved the way one from this
    // machine is, and the file is fetched over the link when one of those is
    // chosen. A card still on its way has nothing over there to act on.
    onContextMenu={image && !pending ? (event) => { event.preventDefault(); window.shun.showRemoteAttachmentImageMenu(desktopId, taskId, attachment.id); } : undefined}
  >
    {pending
      // A card is what a file looks like here, so a file still on its way is the
      // same card without the affordance to open what is not there yet.
      ? <div class="attachment-open attachment-static" title={attachment.name}>{thumb}</div>
      : <button type="button" class="attachment-open" title={attachment.name} aria-label={attachment.name} onClick={() => open(desktopId, taskId, attachment)}>{thumb}</button>}
    {pending
      ? <span class="attachment-uploading" role="status" aria-label={attachment.name}><LoaderCircle class="loading-spinner" /></span>
      : remove && <button type="button" class="attachment-remove" aria-label={`Remove ${attachment.name}`} onClick={remove}><X /></button>}
  </div>;
}

/** A picture, from this window's memory or from the machine that has it. */
function RemoteImageThumb({ desktopId, taskId, attachmentId, name, preview, onImageDimensions }: { desktopId?: string; taskId?: string; attachmentId?: string; name: string; preview?: File; onImageDimensions?: (value: ImageDimensions) => void }) {
  const [fetched, setFetched] = useState("");
  const [local, setLocal] = useState("");
  const [failed, setFailed] = useState(false);
  // A file this window pasted is shown from its own bytes, and those bytes exist
  // exactly as long as the card that shows them.
  useEffect(() => {
    if (!preview) {
      setLocal("");
      return;
    }
    const url = URL.createObjectURL(preview);
    setLocal(url);
    return () => URL.revokeObjectURL(url);
  }, [preview]);
  useEffect(() => {
    if (local || !attachmentId || !desktopId || !taskId) return;
    let live = true;
    void remotePreviewUrl(desktopId, taskId, attachmentId)
      .then((url) => { if (live) setFetched(url); })
      .catch(() => { if (live) setFailed(true); });
    return () => { live = false; };
  }, [desktopId, taskId, attachmentId, local]);
  const image = local || fetched;
  return <span class={`attachment-thumb ${image && !failed ? "has-image" : "image"}`}>
    {/*
      * A picture that is not here yet is a quiet grey block rather than the
      * browser's missing-picture glyph: a file still arriving and a file that
      * could not be read look the same to whoever is waiting for it, and neither
      * of them is a picture of a picture.
      */}
    {image && !failed
      ? <img src={image} alt={name} loading="lazy" onLoad={(event) => onImageDimensions?.({ width: event.currentTarget.naturalWidth, height: event.currentTarget.naturalHeight })} onError={() => setFailed(true)} />
      : <span class="attachment-skeleton" aria-hidden="true" />}
  </span>;
}

/** What a file the other machine holds says about itself, in this app's own words. */
function remoteAttachmentDetail(item: { kind: string; name: string; mimeType?: string; sizeBytes?: number }) {
  return item.sizeBytes ? `${attachmentLabel(item)} · ${formatAttachmentSize(item.sizeBytes)}` : attachmentLabel(item);
}

function RemoteAttachments({ items, compact = false, desktopId, taskId, open }: { items: RemoteAttachment[]; compact?: boolean; desktopId: string; taskId: string; open: (desktopId: string, taskId: string, attachment: RemoteAttachment) => void }) {
  if (!items.length) return null;
  // One picture is a picture, and is drawn at its own shape; several are a row of
  // tiles, which is what makes a row of them scannable. A picture the machine
  // that holds it measured says so in the attachment, and the shape is the same
  // fact on both sides of the link.
  const onlyPicture = items.filter((item) => item.kind === "image").length === 1;
  const cards = items.map((item) => <RemoteAttachmentCard key={item.id} compact={compact} adaptive={onlyPicture} desktopId={desktopId} taskId={taskId} attachment={item} open={open} />);
  return compact
    ? <div class="attachment-cards compact remote-media">{cards}</div>
    : <div class="tool-media remote-media"><div class="attachment-cards">{cards}</div></div>;
}

function RemoteDiffLines({ hunks, zh }: { hunks: RemoteDiffHunk[]; zh: boolean }) {
  if (!hunks.length) return <p class="remote-hint">{zh ? "没有可显示的差异（可能是新文件或仅格式变化）" : "The other Shun reported no diff lines for this file."}</p>;
  // The same line vocabulary the app's own diff view uses, so a remote diff and a
  // local one read identically.
  return <div class="inline-diff">
    {hunks.map((hunk, index) => <Fragment key={`${hunk.header}-${index}`}>
      <div class="hunk"><span>@</span><code>{hunk.header}</code></div>
      {hunk.lines.map((line, position) => <div key={position} class={line.type === "add" ? "add" : line.type === "remove" ? "del" : "context"}>
        <span>{line.type === "add" ? "+" : line.type === "remove" ? "-" : " "}</span>
        <code>{line.text}</code>
      </div>)}
    </Fragment>)}
  </div>;
}

function prettyRemoteInput(input: string) {
  try {
    return JSON.stringify(JSON.parse(input), null, 2);
  } catch {
    return input;
  }
}

/**
 * One tool call on the other Shun, drawn with this app's own activity rows.
 *
 * The streamed row carries a bounded preview on purpose; opening it asks the
 * peer for the whole record — arguments, output, and diff — which is where a
 * long build log or a change actually becomes readable.
 */
function RemoteToolRow({ tool, record, zh, expanded, toggle }: { tool: RemoteTool; record?: RemoteToolRecord | null; zh: boolean; expanded: boolean; toggle: () => void }) {
  const kind = toolGroupKind({ id: tool.id, name: tool.name, input: "", state: tool.state === "running" ? "running" : tool.state === "error" ? "error" : "done" });
  const Icon = kind === "research" || kind === "inspection" ? Search : kind === "change" ? FilePenLine : SquareTerminal;
  const title = remoteToolTitle(tool, zh);
  const detail = remoteToolDetail(tool);
  const output = record ? record.output : remoteToolOutput(tool);
  const running = tool.state === "running";
  const fanout = fanoutForDisplay(tool.fanout, running);
  return <section class={`activity action-summary kind-${kind} ${running ? "active executing" : ""} ${tool.state === "error" ? "has-error" : ""} ${tool.fanout?.running ? "has-fanout" : ""}`}>
    <button class="activity-head" aria-expanded={expanded} onClick={toggle}>
      <Icon />
      <span>
        <b>{title}</b>
        {fanout
          // The controller is where a parallel research run is watched longest: the counters and
          // the clock are the difference between waiting and wondering.
          ? <small class="activity-live-detail fanout-summary"><FanoutSummary fanout={fanout} language={zh ? "zh" : "en"} />{fanout.running && <span class="fanout-pulse" aria-hidden="true" />}</small>
          : !!detail && <small>{detail}</small>}
      </span>
      {expanded ? <ChevronUp /> : <ChevronDown />}
    </button>
    {expanded && <div class="activity-list">
      {fanout ? <FanoutLines fanout={fanout} language={zh ? "zh" : "en"} /> : (
        <div class={`tool-row state-${tool.state}`}>
          <div class="tool-row-body">
            <div class="tool-kind">{record?.diff ? (zh ? "变更" : "Changes") : (zh ? "输出" : "Output")}</div>
            {record?.diff ? <InlineDiff text={record.diff} /> : <pre>{record?.input ? `${prettyRemoteInput(record.input)}\n\n${output}` : output || (zh ? "没有输出" : "No output")}</pre>}
            <div class={`tool-result state-${tool.state}`}>{running ? (zh ? "运行中" : "Running") : tool.state === "error" ? (zh ? "失败" : "Failed") : (zh ? "✓ 成功" : "✓ Success")}</div>
          </div>
        </div>
      )}
    </div>}
  </section>;
}

function remoteAssistantTexts(turn: RemoteTurn) {
  const texts = turn.timeline.filter((entry): entry is Extract<RemoteTimelineEntry, { type: "text" }> => entry.type === "text" && Boolean(entry.text));
  if (!texts.length && turn.content) return [{ id: `${turn.id}-content`, type: "text" as const, text: turn.content }];
  return texts;
}

/**
 * Another Shun, driven from this one.
 *
 * The view never derives the conversation: it applies the events the execution
 * node emitted, in order, and when a sequence jumps it asks for exactly what it
 * missed (`task.events`) before it falls back to a snapshot. That is what keeps
 * a long, still-running conversation honest — no invented order, no hole.
 */
/**
 * The surfaces that exist only because the task is on another machine: the
 * peer's changes, its workspace, its processes, its terminal, and the pairing
 * that attaches one.
 *
 * They are panels over the app's own surface rather than a page of their own, so
 * the conversation, the composer, and the task list stay exactly what they are.
 */
function RemotePanels({ session, language, notify, confirm }: { session: RemoteSession; language: UiLanguage; notify: (input: ToastInput) => string; confirm: (input: { title: string; body: string; label: string; action: () => void | Promise<void> }) => void }) {
  const {
    open, view, panel, changes, files, resources, browsing, terminal, showPair, pairCode, pairing, pairError,
    setPanel, setBrowsing, setPairCode, setShowPair, setPairError, chooseWorkspace, setExpandedChange, setTerminal,
    loadChanges, loadFiles, loadResources, saveFile, command,
    desktops, pairedDevices, selectDesktop, unpair, forgetDevice,
  } = session;
  const zh = language === "zh";
  const desktopName = session.desktops.find((item) => item.id === open?.desktopId)?.name || "";
  const attach = async (path: string) => {
    const result = await saveFile(path);
    if (!result || !("saved" in result) || !result.saved) return;
    notify({ tone: "success", title: zh ? "已保存到本机" : "Saved to this Mac", message: `${result.name} · ${formatAttachmentSize(result.bytes)}` });
  };
  return <>
    {showPair && <div class="pairing-dialog-backdrop" onPointerDown={(event) => event.target === event.currentTarget && setShowPair(false)}>
      <section class="pairing-dialog remote-pair-dialog" role="dialog" aria-modal="true" aria-labelledby="remote-pair-title">
        <header>
          <span />
          <h2 id="remote-pair-title">{zh ? "管理远端设备" : "Manage Remotes"}</h2>
          <button aria-label={zh ? "关闭" : "Close"} onClick={() => { setShowPair(false); setPairError(""); }}><X /></button>
        </header>
        <div class="pairing-dialog-body remote-pair-body">
          {/* Two directions in one place, because they are one relationship: what
              this Mac drives, and what drives this Mac. Pairing sits under both
              as the act that adds to either list. */}
          <div class="remote-manage-section">
            <div class="remote-manage-head">
              <Monitor />
              <span><b>{zh ? "这台电脑控制的" : "Remotes this Mac controls"}</b><small>{zh ? "这些机器上的任务可以从这里看到并驱动。" : "Tasks on these machines are read and driven from here."}</small></span>
            </div>
            {desktops.length ? desktops.map((desktop) => (
              <div class="remote-manage-row" key={desktop.id}>
                <span class={`remote-dot ${desktop.state}`} role="img" aria-label={linkStateLabel(desktop.state, zh)} title={linkStateLabel(desktop.state, zh)} />
                <span class="remote-manage-name"><b>{desktop.name}</b><small>{linkStateLabel(desktop.state, zh)}</small></span>
                <button onClick={() => { selectDesktop(desktop.id); setShowPair(false); }}>{zh ? "切到这台" : "Switch to"}</button>
                <button class="danger" onClick={() => confirm({
                  title: zh ? `断开与“${desktop.name}”的配对？` : `Unpair “${desktop.name}”?`,
                  body: zh
                    ? "这台电脑不再连接那台 Shun。要在那台机器上重新生成配对码才能再连；那台机器上的任务和文件不受影响。"
                    : "This Mac stops connecting to that Shun. Pairing again means showing a new code on it. Its tasks and files are untouched.",
                  label: zh ? "断开配对" : "Unpair",
                  action: () => void unpair(desktop.id),
                })}>{zh ? "断开配对" : "Unpair"}</button>
              </div>
            )) : <p class="remote-hint">{zh ? "还没有控制任何远端。在下面粘贴一台机器的配对码就能开始。" : "This Mac does not control a remote yet. Paste a code below to start."}</p>}
          </div>
          <div class="remote-manage-section">
            <div class="remote-manage-head">
              <Smartphone />
              <span><b>{zh ? "配对了这台电脑的" : "Paired to this Mac"}</b><small>{zh ? "这些设备可以读到并驱动这台机器上的任务。" : "These devices can read and drive the tasks on this Mac."}</small></span>
            </div>
            {pairedDevices.length ? pairedDevices.map((device) => {
              const name = device.name || `#${device.id.slice(0, 8)}`;
              return (
                <div class="remote-manage-row" key={device.id}>
                  <span class={`remote-dot ${device.connected ? "connected" : "offline"}`} />
                  <span class="remote-manage-name"><b>{name}</b><small>{relative(device.pairedAt, language)}</small></span>
                  <button class="danger" onClick={() => confirm({
                    title: zh ? `让“${name}”断开？` : `Unpair “${name}”?`,
                    body: zh
                      ? "这台机器会关掉它持有的那条链路；那台设备要重新配对才能再连。你的任务与文件不受影响。"
                      : "This Mac closes the link it holds for that device. It has to pair again to reconnect. Your tasks and files are untouched.",
                    label: zh ? "断开配对" : "Unpair",
                    action: () => void forgetDevice(device.id, name),
                  })}>{zh ? "断开配对" : "Unpair"}</button>
                </div>
              );
            }) : <p class="remote-hint">{zh ? "还没有设备配对到这台电脑。" : "No device is paired to this Mac yet."}</p>}
          </div>
          <div class="remote-manage-section">
            <div class="remote-manage-head">
              <Link />
              <span><b>{zh ? "配对另一台 Shun" : "Pair another Shun"}</b><small>{zh ? "在那台机器上生成配对码，粘贴到这里。" : "Show a code on that machine and paste it here."}</small></span>
            </div>
            <p class="pairing-copy">{zh
              ? "在那台电脑上打开 Shun → 配对，把那里的配对码粘贴到这里。配对码里带着那台机器的身份，只有它能接上这条链路；有效期 5 分钟。"
              : "On that machine, open Shun → Pair, and paste its code here. The code carries that machine's identity, and only that identity can attach to this link. It is good for five minutes."}</p>
            <textarea
              class="remote-pair-code"
              value={pairCode}
              rows={4}
              spellcheck={false}
              placeholder='{"version":1,"relay":"wss://…","channelId":"…"}'
              onInput={(event) => setPairCode((event.target as HTMLTextAreaElement).value)}
            />
            {!!pairError && <p class="remote-pair-error">{pairError}</p>}
          </div>
        </div>
        <footer>
          <button onClick={async () => {
            try {
              const value = await navigator.clipboard.readText();
              if (value.trim()) { setPairCode(value.trim()); setPairError(""); }
            } catch {
              notify({ tone: "info", title: zh ? "无法读取剪贴板" : "Could not read the clipboard", message: zh ? "请手动粘贴配对码。" : "Paste the code by hand instead." });
            }
          }}><Copy />{zh ? "粘贴" : "Paste"}</button>
          <button class="primary" disabled={pairing || !pairCode.trim()} onClick={() => void session.pair()}>{pairing ? <LoaderCircle class="loading-spinner" /> : null}{pairing ? (zh ? "连接中…" : "Connecting…") : (zh ? "连接" : "Connect")}</button>
        </footer>
      </section>
    </div>}
    {!!browsing && <div class="remote-browse">
      <header>
        <b>{zh ? "选择远端工作区" : "Choose a workspace on the other Shun"}</b>
        <button aria-label={zh ? "关闭" : "Close"} onClick={() => setBrowsing(null)}><X /></button>
      </header>
      <p class="remote-hint">{browsing.path}</p>
      <div class="remote-browse-list">
        {browsing.parent && <button onClick={() => void session.browseWorkspace(browsing.parent)}><ArrowUp />..</button>}
        {browsing.entries.map((entry) => <button key={entry.path} onClick={() => void session.browseWorkspace(entry.path)}><Folder />{entry.name}</button>)}
        {!browsing.entries.length && <p class="remote-hint">{zh ? "这个文件夹里没有子文件夹。" : "No folders inside."}</p>}
      </div>
      <footer>
        <button class="primary" onClick={() => { chooseWorkspace(browsing.path); setBrowsing(null); }}>{zh ? "用这个文件夹" : "Use this folder"}</button>
        <button class="ghost" onClick={() => setBrowsing(null)}>{zh ? "取消" : "Cancel"}</button>
      </footer>
    </div>}
    {panel !== "none" && !!open && <aside class="remote-drawer">
      <header>
        <b>{panel === "changes" ? (zh ? "变更" : "Changes") : panel === "files" ? (zh ? "工作区" : "Workspace") : (zh ? "进程" : "Processes")}</b>
        <button aria-label={zh ? "关闭" : "Close"} onClick={() => setPanel("none")}><X /></button>
      </header>
      <div class="remote-drawer-content">
        {panel === "changes" ? <>
          <p class="remote-hint">{changes?.loading
            ? (zh ? "读取中…" : "Loading…")
            : changes?.error || (changes?.branch ? `${zh ? "分支" : "Branch"} ${changes.branch}` : "")}</p>
          {!changes?.loading && !changes?.entries.length && <p class="remote-hint">{zh ? "这个任务还没有改动。" : "This task has no changes yet."}</p>}
          {changes?.entries.map((entry) => <section class="remote-change" key={entry.path}>
            <div class="remote-change-row">
              <span class={`remote-change-kind ${entry.kind}`}>{changeKindLabel(entry.kind, zh)}</span>
              <button class="remote-change-path" title={entry.path} onClick={() => setExpandedChange((current) => current === entry.path ? "" : entry.path)}>{entry.path}</button>
              <button onClick={() => void attach(entry.path)}>{zh ? "存到本机" : "Save"}</button>
            </div>
            {session.expandedChange === entry.path && <RemoteDiffLines hunks={changeDiffFor(changes, entry.path)} zh={zh} />}
          </section>)}
        </> : panel === "files" ? <>
          <div class="remote-files-head">
            <p class="remote-hint" title={files?.path}>{files?.path || (zh ? "读取中…" : "Loading…")}</p>
            <button
              class={session.includeHidden ? "active" : ""}
              aria-pressed={Boolean(session.includeHidden)}
              onClick={() => void session.setIncludeHidden(!session.includeHidden)}
            >{zh ? "隐藏项" : "Hidden"}</button>
          </div>
          <div class="remote-files">
            {files?.parent && <button onClick={() => void loadFiles(files.parent!)}><ArrowUp />..</button>}
            {files?.entries.map((entry) => entry.kind === "directory"
              ? <button key={entry.path} onClick={() => void loadFiles(entry.path)}><Folder />{entry.name}</button>
              : <div class="remote-file-row" key={entry.path}>
                <span title={entry.path}>{entry.name}</span>
                <small>{entry.size === undefined ? "" : formatAttachmentSize(entry.size)}</small>
                <button onClick={() => void attach(entry.path)}>{zh ? "存到本机" : "Save"}</button>
              </div>)}
          </div>
          {!!files?.hiddenCount && !session.includeHidden && <p class="remote-hint">{zh
            ? `已隐藏 ${files.hiddenCount} 项生成目录或点开头的文件。`
            : `${files.hiddenCount} generated or dotfile entr${files.hiddenCount === 1 ? "y is" : "ies are"} hidden.`}</p>}
          {!!files?.truncated && <p class="remote-hint">{zh ? "这个文件夹里的条目太多，只列出了前面一部分。" : "This folder holds more entries than shown."}</p>}
          {!!files && !files.entries.length && <p class="remote-hint">{zh ? "这个文件夹是空的。" : "This folder is empty."}</p>}
        </> : <>
          <p class="remote-hint">{resources === null ? (zh ? "读取中…" : "Loading…") : (zh ? "每个进程都在那台机器上运行。" : "Every process runs on the other Shun.")}</p>
          {resources?.length === 0 && <p class="remote-hint">{zh ? "没有后台进程。" : "No background processes."}</p>}
          {resources?.map((item) => <section class="remote-change" key={item.id}>
            <div class="remote-change-row">
              <span class={`remote-change-kind ${item.state}`}>{item.state}</span>
              <button class="remote-change-path" title={item.command}>{item.label || item.command}</button>
              <button onClick={async () => { if (await command("resource.stop", { taskId: open.taskId, id: item.id })) void loadResources(); }}>{zh ? "停止" : "Stop"}</button>
            </div>
            {!!item.cwd && <p class="remote-hint">{item.cwd}</p>}
          </section>)}
        </>}
      </div>
    </aside>}
    {terminal && !!open && !!view?.workspace && <RemoteTerminalPanel
      desktopId={open.desktopId}
      taskId={open.taskId}
      workspace={view.workspace}
      desktopName={desktopName}
      language={language}
      close={() => setTerminal(false)}
    />}
  </>;
}

function PairingDialog({
  state,
  language,
  close,
  retry,
}: {
  state: PairingDialogState;
  language: UiLanguage;
  close: () => void;
  retry: () => void;
}) {
  const zh = language === "zh",
    now = useElapsedClock(state.status === "ready"),
    seconds = state.pairing ? Math.max(0, Math.ceil((state.pairing.expiresAt - now) / 1000)) : 0,
    expired = state.status === "ready" && seconds === 0,
    minutes = Math.floor(seconds / 60),
    remaining = `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => event.key === "Escape" && close();
    addEventListener("keydown", onKeyDown);
    return () => removeEventListener("keydown", onKeyDown);
  }, []);
  return (
    <div class="pairing-dialog-backdrop" onPointerDown={(event) => event.target === event.currentTarget && close()}>
      <section class="pairing-dialog" role="dialog" aria-modal="true" aria-labelledby="pairing-dialog-title" onPointerDown={(event) => event.stopPropagation()}>
        <header>
          <span />
          <h2 id="pairing-dialog-title">{zh ? "配对设备" : "Pair a device"}</h2>
          <button aria-label={zh ? "关闭" : "Close"} onClick={close}><X /></button>
        </header>
        <div class="pairing-dialog-body">
          {state.status === "loading" && <div class="pairing-loading"><LoaderCircle class="loading-spinner" /><span>{zh ? "正在创建安全连接…" : "Creating a secure connection…"}</span></div>}
          {state.status === "error" && <div class="pairing-error"><Smartphone /><strong>{zh ? "无法开始配对" : "Could not start pairing"}</strong><p>{state.error}</p><button onClick={retry}><RotateCcw />{zh ? "重试" : "Try again"}</button></div>}
          {state.status === "ready" && state.image && state.pairing && <>
            <div class={`pairing-qr${expired ? " expired" : ""}`}>
              <img src={state.image} alt={zh ? "配对二维码" : "Pairing QR code"} />
              {expired && <button onClick={retry}><RotateCcw />{zh ? "刷新二维码" : "Refresh code"}</button>}
            </div>
            <div class="pairing-copy">
              <strong>{zh ? "用 Shun Mobile 扫码，或在另一台 Shun 里粘贴配对码" : "Scan with Shun Mobile, or paste this code into another Shun"}</strong>
              <p>{zh ? "手机扫这个二维码即可连上；在另一台电脑的 Shun 里选择配对，粘贴下面的配对码也可以。" : "Your phone can scan this code. Another Shun on your network can paste the code below instead."}</p>
              <small>{expired ? (zh ? "二维码已过期" : "Code expired") : `${zh ? "有效期" : "Expires in"} ${remaining}`}</small>
            </div>
          </>}
        </div>
        {state.status === "ready" && state.pairing && <footer>
          <button disabled={expired} onClick={() => void navigator.clipboard.writeText(state.pairing!.qr)}><Copy />{zh ? "复制配对码" : "Copy pairing code"}</button>
        </footer>}
      </section>
    </div>
  );
}

function ToastViewport({ items }: { items: ToastMessage[] }) {
  return <div class="toast-viewport" aria-live="polite" aria-relevant="additions">
    {items.map((toast) => <section class={`app-toast ${toast.tone}`} role={toast.tone === "error" ? "alert" : "status"}>
      <span class="toast-mark">{toast.tone === "success" ? <Check /> : toast.tone === "error" ? <X /> : <span />}</span>
      <span class="toast-copy"><b>{toast.title}</b>{toast.message && <span class="toast-detail">{toast.message}</span>}</span>
    </section>)}
  </div>;
}

function EnvironmentPanel({
  items,
  output,
  task,
  repository,
  changeCount,
  attachments,
  trigger,
  language,
  close,
  review,
  openAttachment,
  openEndpoint,
  stop,
}: {
  items: BackgroundTask[];
  output: Record<string, BackgroundOutputChunk[]>;
  task?: Task;
  repository: RepositorySnapshot | null;
  changeCount: number;
  attachments: AttachmentRef[];
  trigger: HTMLButtonElement | null;
  language: UiLanguage;
  close: () => void;
  review: () => void;
  openAttachment: (attachment: AttachmentRef) => void;
  openEndpoint: (url: string) => void;
  stop: (item: BackgroundTask) => void;
}) {
  const activeItems = items.filter((item) => ['starting', 'running', 'stopping'].includes(item.state)),
    now = useElapsedClock(activeItems.length > 0),
    zh = language === 'zh',
    [expandedId, setExpandedId] = useState<string | null>(null),
    activeCount = activeItems.length,
    workspaceName = workspaceLabel(task?.workspace, zh ? '无项目' : 'No project'),
    status: Record<BackgroundTask['state'], string> = zh
      ? { starting: '启动中', running: '运行中', stopping: '停止中', stopped: '已停止', exited: '已退出', failed: '失败' }
      : { starting: 'Starting', running: 'Running', stopping: 'Stopping', stopped: 'Stopped', exited: 'Exited', failed: 'Failed' };
  const [position, setPosition] = useState(() => environmentPopoverPosition(trigger));
  useEffect(() => {
    const update = () => setPosition(environmentPopoverPosition(trigger));
    update();
    addEventListener('resize', update);
    const observer = new ResizeObserver(update);
    if (trigger) observer.observe(trigger);
    return () => { removeEventListener('resize', update); observer.disconnect(); };
  }, [trigger]);
  return (
    <div class="background-popover-layer" onPointerDown={(event) => event.target === event.currentTarget && close()}>
      <section class="background-manager" style={{ left: `${position.left}px`, top: `${position.top}px` }} role="dialog" aria-label={zh ? '当前对话环境' : 'Current task environment'} onPointerDown={(event) => event.stopPropagation()}>
        <header>
          <span><b>{zh ? '环境' : 'Environment'}</b></span>
        </header>
        <div class="background-manager-list">
          <div class={`environment-context${activeItems.length > 0 ? ' has-processes' : ''}`}>
            <button disabled={!task?.workspace} onClick={review}><FileDiff /><span>{zh ? '更改' : 'Changes'}</span><em>{changeCount}</em></button>
            <div><FolderOpen /><span>{workspaceName}</span><small>{zh ? '本地' : 'Local'}</small></div>
            {repository && <div><GitBranch /><span>{repository.head || (zh ? '未命名分支' : 'Unnamed branch')}</span>{(repository.ahead > 0 || repository.behind > 0) && <small>↑{repository.ahead} ↓{repository.behind}</small>}</div>}
          </div>
          {activeItems.length > 0 && <div class="background-section-label"><span>{zh ? '后台程序' : 'Background processes'}</span><small>{activeCount}</small></div>}
          {activeItems.map((item) => {
            const active = ['starting', 'running', 'stopping'].includes(item.state),
              seconds = Math.max(0, Math.floor(((item.finishedAt || now) - (item.startedAt || item.createdAt)) / 1000)),
              tail = (output[item.id] || []).slice(-16).map((chunk) => chunk.text).join('').trim(),
              expanded = expandedId === item.id;
            return (
              <article class={`background-process state-${item.state}`} key={item.id}>
                <div class="background-process-head">
                  <i />
                  <button class="background-process-summary" aria-expanded={expanded} onClick={() => setExpandedId(expanded ? null : item.id)}>
                    <span><b>{item.label}</b><small>{task?.title || workspaceName}</small></span>
                    <em>{status[item.state]}</em>
                    {expanded ? <ChevronUp /> : <ChevronDown />}
                  </button>
                </div>
                {expanded && <div class="background-process-detail">
                  <div class="background-process-meta"><time>{seconds}s{item.pid ? ` · PID ${item.pid}` : ''}</time>{active && <button class="background-stop" aria-label={zh ? `停止 ${item.label}` : `Stop ${item.label}`} disabled={item.state === 'stopping'} onClick={() => stop(item)}><Square />{zh ? '停止' : 'Stop'}</button>}</div>
                  <code class="background-command">$ {item.command}</code>
                  {!!item.endpoints.length && <div class="background-endpoints">{item.endpoints.map((url) => <button key={url} onClick={() => openEndpoint(url)}>{url}</button>)}</div>}
                  {active && <p>{item.lastOutputAt ? (zh ? `最近输出：${Math.max(0, Math.floor((now - item.lastOutputAt) / 1000))} 秒前` : `Last output ${Math.max(0, Math.floor((now - item.lastOutputAt) / 1000))}s ago`) : (zh ? '进程仍在运行，暂无输出' : 'Process running; no output yet')}</p>}
                  {tail && <pre>{tail}</pre>}
                  {item.error && <p>{item.error}</p>}
                </div>}
              </article>
            );
          })}
          {attachments.length > 0 && <>
            <div class="background-section-label environment-sources-label"><span>{zh ? '来源' : 'Sources'}</span><small>{attachments.length}</small></div>
            <div class="environment-sources">
              {attachments.map((attachment) => <button class="environment-source" key={attachment.id} onClick={() => openAttachment(attachment)}>
                <AttachmentThumbnail item={attachment} className="environment-source-thumb" />
                <span class="environment-source-copy"><b>{attachment.name}</b><small>{attachmentLabel(attachment)} · {formatAttachmentSize(attachment.size)}</small></span>
              </button>)}
            </div>
          </>}
        </div>
      </section>
    </div>
  );
}

function environmentPopoverPosition(trigger: HTMLButtonElement | null) {
  const viewportPadding = 12,
    gap = 8,
    width = Math.min(360, Math.max(0, innerWidth - viewportPadding * 2)),
    rect = trigger?.getBoundingClientRect(),
    desiredLeft = rect ? rect.right - width : innerWidth - width - 18,
    left = Math.max(viewportPadding, Math.min(desiredLeft, innerWidth - width - viewportPadding)),
    top = Math.max(viewportPadding, Math.min((rect?.bottom ?? 41) + gap, innerHeight - 80));
  return { left: Math.round(left), top: Math.round(top) };
}

type ScheduleFilter = 'all' | LocalSchedule['status'];
type ScheduleEditorDraft = { taskId: string; name: string; prompt: string; mode: 'once' | 'hourly' | 'daily' | 'weekdays' | 'weekly' | 'custom'; at: string; time: string; weekday: string; cron: string; timezone: string; missedPolicy: LocalSchedule['missedPolicy'] };

function ScheduledPage({ schedules, tasks, currentTaskId, language, sidebarOpen, revealSidebar, create, update, remove, runNow, openTask, notify }: {
  schedules: LocalSchedule[]; tasks: Task[]; currentTaskId: string; language: UiLanguage; sidebarOpen: boolean; revealSidebar: () => void;
  create: (input: LocalScheduleInput) => Promise<LocalSchedule>; update: (id: string, patch: LocalSchedulePatch) => Promise<LocalSchedule>; remove: (id: string) => Promise<boolean>; runNow: (id: string) => Promise<LocalSchedule>; openTask: (taskId: string) => void; notify: (input: ToastInput) => string;
}) {
  const zh = language === 'zh', [query, setQuery] = useState(''), [filter, setFilter] = useState<ScheduleFilter>('all'), [editing, setEditing] = useState<LocalSchedule | 'new' | null>(null),
    normalized = query.trim().toLowerCase(), visible = schedules.filter((item) => (filter === 'all' || item.status === filter) && (!normalized || `${item.name} ${item.prompt} ${tasks.find(task => task.id === item.taskId)?.title || ''}`.toLowerCase().includes(normalized))),
    counts = { all: schedules.length, active: schedules.filter(item => item.status === 'active').length, paused: schedules.filter(item => item.status === 'paused').length, completed: schedules.filter(item => item.status === 'completed').length };
  return <div class="scheduled-page">
    <header class="scheduled-toolbar">{!sidebarOpen && <button class="sidebar-reveal" aria-label={zh ? '显示侧边栏' : 'Show sidebar'} onClick={revealSidebar}><PanelLeftOpen /></button>}<strong>{zh ? '定时任务' : 'Schedule'}</strong><button class="scheduled-create" onClick={() => setEditing('new')}><Plus />{zh ? '创建' : 'Create'}</button></header>
    <div class="scheduled-scroll"><div class="scheduled-content">
      <div class="scheduled-intro"><h1>{zh ? '定时任务' : 'Schedule'}</h1><p>{zh ? '安排未来任务、设置提醒，或按计划持续监控变化。' : 'Schedule future work, set reminders, or monitor for updates.'}</p></div>
      <label class="scheduled-search"><Search /><input value={query} onInput={(event) => setQuery(event.currentTarget.value)} placeholder={zh ? '搜索定时任务' : 'Search scheduled tasks'} /></label>
      <div class="scheduled-filters">{(['all', 'active', 'paused', 'completed'] as const).map(value => <button class={filter === value ? 'active' : ''} onClick={() => setFilter(value)}>{zh ? ({ all: '全部', active: '运行中', paused: '已暂停', completed: '已完成' } as const)[value] : ({ all: 'All', active: 'Active', paused: 'Paused', completed: 'Completed' } as const)[value]}<small>{counts[value]}</small></button>)}</div>
      <div class="scheduled-list">{visible.map(schedule => {
        const target = tasks.find(task => task.id === schedule.taskId), running = schedule.lastStatus === 'queued' || schedule.lastStatus === 'running';
        return <button class={`scheduled-row status-${schedule.status}`} onClick={() => setEditing(schedule)} key={schedule.id}><span class={`scheduled-run-icon${running ? ' running' : ''}`}>{running ? <LoaderCircle class="loading-spinner" /> : <Play />}</span><span class="scheduled-row-copy"><b>{schedule.name}</b><small>{scheduleSummary(schedule, language)}</small></span><span class="scheduled-row-target"><em>{target?.title || (zh ? '任务已删除' : 'Missing task')}</em><small>{workspaceLabel(target?.workspace, zh ? '独立任务' : 'Standalone')}</small></span><span class={`scheduled-status state-${schedule.lastStatus || schedule.status}`}>{scheduleStatus(schedule, language)}</span><ChevronDown /></button>;
      })}{!visible.length && <div class="scheduled-empty"><Clock /><h2>{query ? (zh ? '没有匹配的定时任务' : 'No matching scheduled tasks') : (zh ? '还没有定时任务' : 'No scheduled tasks yet')}</h2><p>{zh ? '创建一个任务，让 Shun 在指定时间继续工作。' : 'Create one and let Shun continue the work at the right time.'}</p>{!query && <button onClick={() => setEditing('new')}><Plus />{zh ? '创建定时任务' : 'Create scheduled task'}</button>}</div>}</div>
    </div></div>
    {editing && <ScheduleEditor schedule={editing === 'new' ? undefined : editing} tasks={tasks} initialTaskId={currentTaskId} language={language} close={() => setEditing(null)}
      save={async (draft) => { try { const trigger = scheduleTriggerFromDraft(draft), saved = editing === 'new' ? await create({ taskId: draft.taskId, name: draft.name, prompt: draft.prompt, trigger, missedPolicy: draft.missedPolicy }) : await update(editing.id, { name: draft.name, prompt: draft.prompt, trigger, missedPolicy: draft.missedPolicy, status: editing.status }); setEditing(saved); notify({ tone: 'success', title: zh ? '定时任务已保存' : 'Scheduled task saved' }); } catch (error) { notify({ tone: 'error', title: zh ? '无法保存定时任务' : 'Could not save scheduled task', message: error instanceof Error ? error.message : String(error) }); } }}
      pause={editing === 'new' ? undefined : async () => { try { const saved = await update(editing.id, { status: editing.status === 'active' ? 'paused' : 'active' }); setEditing(saved); } catch (error) { notify({ tone: 'error', title: zh ? '无法更新状态' : 'Could not update status', message: error instanceof Error ? error.message : String(error) }); } }}
      runNow={editing === 'new' ? undefined : async () => { try { const saved = await runNow(editing.id); setEditing(saved); notify({ tone: 'success', title: zh ? '已加入执行队列' : 'Scheduled run queued' }); } catch (error) { notify({ tone: 'error', title: zh ? '无法立即运行' : 'Could not run now', message: error instanceof Error ? error.message : String(error) }); } }}
      remove={editing === 'new' ? undefined : async () => { if (!confirm(zh ? `删除“${editing.name}”？` : `Delete “${editing.name}”?`)) return; try { await remove(editing.id); setEditing(null); } catch (error) { notify({ tone: 'error', title: zh ? '无法删除定时任务' : 'Could not delete scheduled task', message: error instanceof Error ? error.message : String(error) }); } }} openTask={editing === 'new' ? undefined : () => openTask(editing.taskId)} />}
  </div>;
}

type ScheduleOption = { value: string; label: string; detail?: string };

function ScheduleSelect({ value, options, onChange, disabled = false, placement = 'down', label }: { value: string; options: ScheduleOption[]; onChange: (value: string) => void; disabled?: boolean; placement?: 'down' | 'up'; label: string }) {
  const [open, setOpen] = useState(false), root = useRef<HTMLDivElement>(null), selected = options.find(option => option.value === value) || options[0];
  useEffect(() => {
    if (!open) return;
    const pointer = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); },
      key = (event: KeyboardEvent) => { if (event.key === 'Escape') setOpen(false); };
    addEventListener('pointerdown', pointer);
    addEventListener('keydown', key);
    return () => { removeEventListener('pointerdown', pointer); removeEventListener('keydown', key); };
  }, [open]);
  return <div class={`schedule-choice ${open ? 'open' : ''}`} ref={root}>
    <button type="button" class="schedule-choice-trigger" disabled={disabled} aria-label={label} aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(current => !current)}>
      <span><b>{selected?.label || value}</b>{selected?.detail && <small>{selected.detail}</small>}</span><ChevronDown />
    </button>
    {open && <div class={`schedule-choice-menu place-${placement}`} role="listbox" aria-label={label}>
      {options.map(option => <button type="button" role="option" aria-selected={option.value === value} class={option.value === value ? 'selected' : ''} onClick={() => { onChange(option.value); setOpen(false); }}>
        <span><b>{option.label}</b>{option.detail && <small>{option.detail}</small>}</span>{option.value === value && <Check />}
      </button>)}
    </div>}
  </div>;
}

function ScheduleTaskPicker({ value, tasks, onChange, disabled, language }: { value: string; tasks: Task[]; onChange: (value: string) => void; disabled: boolean; language: UiLanguage }) {
  const zh = language === 'zh', [open, setOpen] = useState(false), [query, setQuery] = useState(''), [activeIndex, setActiveIndex] = useState(0), root = useRef<HTMLDivElement>(null), search = useRef<HTMLInputElement>(null), searchLimit = 18, recentLimit = 6,
    eligible = useMemo(() => [...tasks].filter(task => !task.archivedAt || task.id === value).sort((a, b) => b.updatedAt - a.updatedAt), [tasks, value]),
    selected = useMemo(() => eligible.find(task => task.id === value) || tasks.find(task => task.id === value), [eligible, tasks, value]),
    normalized = query.trim().toLowerCase(),
    newTask = useMemo(() => eligible.find(task => task.title === 'New task' && !hasTaskMessages(task)), [eligible]),
    recent = useMemo(() => eligible.filter(task => hasTaskMessages(task) && task.id !== newTask?.id).slice(0, recentLimit), [eligible, newTask, recentLimit]),
    defaults = useMemo(() => {
      const candidates = newTask ? [newTask, ...recent] : [...recent];
      if (selected && !candidates.some(task => task.id === selected.id)) candidates.splice(newTask ? 1 : 0, 0, selected);
      return candidates;
    }, [newTask, recent, selected]),
    matching = useMemo(() => normalized ? eligible.filter(task => `${task.title} ${task.workspace}`.toLowerCase().includes(normalized)) : defaults, [defaults, eligible, normalized]),
    visible = matching.slice(0, normalized ? searchLimit : recentLimit + 2),
    firstConversation = normalized ? -1 : visible.findIndex(task => hasTaskMessages(task)),
    remaining = Math.max(0, (normalized ? eligible.filter(task => `${task.title} ${task.workspace}`.toLowerCase().includes(normalized)).length : eligible.length) - visible.length);
  useEffect(() => {
    if (!open) return;
    setQuery('');
    setActiveIndex(0);
    requestAnimationFrame(() => search.current?.focus());
    const pointer = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); },
      key = (event: KeyboardEvent) => { if (event.key === 'Escape') setOpen(false); };
    addEventListener('pointerdown', pointer);
    addEventListener('keydown', key);
    return () => { removeEventListener('pointerdown', pointer); removeEventListener('keydown', key); };
  }, [open]);
  const choose = (task?: Task) => { if (!task) return; onChange(task.id); setOpen(false); };
  return <div class={`schedule-task-picker ${open ? 'open' : ''}`} ref={root}>
    <button type="button" class="schedule-task-trigger" disabled={disabled} aria-label={zh ? '选择任务' : 'Choose task'} aria-haspopup="listbox" aria-expanded={open} onClick={() => setOpen(current => !current)}>
      <span><b>{selected?.title || (zh ? '选择任务' : 'Choose task')}</b><small>{scheduleTaskLocation(selected, language)}</small></span><ChevronDown />
    </button>
    {open && <div class="schedule-task-menu">
      <label class="schedule-task-search"><Search /><input ref={search} value={query} placeholder={zh ? '搜索任务或项目' : 'Search tasks or projects'} onInput={(event) => { setQuery(event.currentTarget.value); setActiveIndex(0); }} onKeyDown={(event) => {
        if (event.key === 'ArrowDown') { event.preventDefault(); setActiveIndex(index => Math.min(visible.length - 1, index + 1)); }
        else if (event.key === 'ArrowUp') { event.preventDefault(); setActiveIndex(index => Math.max(0, index - 1)); }
        else if (event.key === 'Enter') { event.preventDefault(); choose(visible[activeIndex]); }
        else if (event.key === 'Escape') { event.preventDefault(); setOpen(false); }
      }} /></label>
      <div class="schedule-task-results" role="listbox" aria-label={zh ? '任务' : 'Tasks'}>
        {visible.map((task, index) => <Fragment key={task.id}>
          {index === firstConversation && <small class="schedule-task-section">{zh ? '最近对话' : 'Recent conversations'}</small>}
          <button type="button" role="option" aria-selected={task.id === value} class={`${task.id === value ? 'selected' : ''} ${index === activeIndex ? 'focused' : ''}`} onPointerEnter={() => setActiveIndex(index)} onClick={() => choose(task)}>
            <span><b>{task.title}</b><small>{scheduleTaskLocation(task, language)}</small></span>{task.id === value && <Check />}
          </button>
        </Fragment>)}
        {!visible.length && <div class="schedule-task-empty">{zh ? '没有匹配的任务' : 'No matching tasks'}</div>}
      </div>
      {remaining > 0 && <small class="schedule-task-limit">{normalized ? (zh ? `显示 ${visible.length} / ${visible.length + remaining} 个匹配结果，请继续输入以缩小范围` : `Showing ${visible.length} of ${visible.length + remaining} matches · keep typing to narrow`) : (zh ? `搜索全部 ${eligible.length} 个任务` : `Search all ${eligible.length} tasks`)}</small>}
    </div>}
  </div>;
}

function scheduleTaskLocation(task: Task | undefined, language: UiLanguage) {
  return workspaceLabel(task?.workspace, language === 'zh' ? '独立任务' : 'Standalone');
}

/** A matched excerpt says where it came from, so a title alone never stands for a body match. */
function searchSnippetSource(snippet: TaskSearchSnippet, zh: boolean) {
  if (snippet.kind === 'tool') return snippet.name || (zh ? '工具' : 'Tool');
  if (snippet.kind === 'assistant') return zh ? '助手' : 'Assistant';
  if (snippet.kind === 'you') return zh ? '你' : 'You';
  return zh ? '任务' : 'Task';
}

function ScheduleTimeControl({ value, onChange, mode, language }: { value: string; onChange: (value: string) => void; mode: 'time' | 'datetime-local'; language: UiLanguage }) {
  return <div class="schedule-time-control"><input type={mode} value={value} aria-label={language === 'zh' ? (mode === 'time' ? '时间' : '运行时间') : (mode === 'time' ? 'Time' : 'Run at')} onInput={(event) => onChange(event.currentTarget.value)} /><Clock /></div>;
}

function ScheduleEditor({ schedule, tasks, initialTaskId, language, close, save, pause, runNow, remove, openTask }: { schedule?: LocalSchedule; tasks: Task[]; initialTaskId: string; language: UiLanguage; close: () => void; save: (draft: ScheduleEditorDraft) => Promise<void>; pause?: () => Promise<void>; runNow?: () => Promise<void>; remove?: () => Promise<void>; openTask?: () => void }) {
  const zh = language === 'zh', [draft, setDraft] = useState(() => scheduleDraft(schedule, initialTaskId)), [saving, setSaving] = useState(false), field = <K extends keyof ScheduleEditorDraft>(key: K, value: ScheduleEditorDraft[K]) => setDraft(current => ({ ...current, [key]: value }));
  useEffect(() => setDraft(scheduleDraft(schedule, initialTaskId)), [schedule?.id, schedule?.updatedAt, initialTaskId]);
  return <div class="veil schedule-editor-veil" onPointerDown={(event) => { if (event.target === event.currentTarget) close(); }}><form class="schedule-editor" onSubmit={async (event) => { event.preventDefault(); setSaving(true); try { await save(draft); } finally { setSaving(false); } }}>
    <div class="schedule-editor-head"><div><h2>{schedule ? (zh ? '编辑定时任务' : 'Edit scheduled task') : (zh ? '创建定时任务' : 'Create scheduled task')}</h2><p>{zh ? '到点后会在所选任务中发送一条普通消息。' : 'At run time, a normal message is sent in the selected task.'}</p></div><button type="button" onClick={close}><X /></button></div>
    <label><span>{zh ? '名称' : 'Name'}</span><input autoFocus value={draft.name} maxLength={120} onInput={(event) => field('name', event.currentTarget.value)} placeholder={zh ? '例如：每日项目简报' : 'For example: Daily project brief'} /></label>
    <div class="schedule-field"><span>{zh ? '任务' : 'Task'}</span><ScheduleTaskPicker value={draft.taskId} tasks={tasks} disabled={Boolean(schedule)} language={language} onChange={(value) => field('taskId', value)} /></div>
    <label><span>{zh ? '要执行的内容' : 'Prompt'}</span><textarea value={draft.prompt} maxLength={20_000} onInput={(event) => field('prompt', event.currentTarget.value)} placeholder={zh ? '描述到点后要完成的工作…' : 'Describe the work to perform when this runs…'} /></label>
    <div class="schedule-editor-grid"><div class="schedule-field"><span>{zh ? '频率' : 'Frequency'}</span><ScheduleSelect label={zh ? '频率' : 'Frequency'} value={draft.mode} options={[{ value: 'once', label: zh ? '一次' : 'Once' }, { value: 'hourly', label: zh ? '每小时' : 'Hourly' }, { value: 'daily', label: zh ? '每天' : 'Daily' }, { value: 'weekdays', label: zh ? '工作日' : 'Weekdays' }, { value: 'weekly', label: zh ? '每周' : 'Weekly' }, { value: 'custom', label: zh ? '自定义 Cron' : 'Custom cron' }]} onChange={(value) => field('mode', value as ScheduleEditorDraft['mode'])} /></div>
      {draft.mode === 'once' ? <div class="schedule-field"><span>{zh ? '运行时间' : 'Run at'}</span><ScheduleTimeControl mode="datetime-local" value={draft.at} language={language} onChange={(value) => field('at', value)} /></div> : draft.mode === 'hourly' ? <label><span>{zh ? '每小时的分钟' : 'Minute of hour'}</span><div class="schedule-number-control"><input type="number" min="0" max="59" value={draft.time.split(':')[1] || '00'} onInput={(event) => field('time', `00:${String(Math.max(0, Math.min(59, Number(event.currentTarget.value) || 0))).padStart(2, '0')}`)} /><small>min</small></div></label> : draft.mode === 'custom' ? <label><span>{zh ? '五段 Cron' : 'Five-field cron'}</span><input value={draft.cron} onInput={(event) => field('cron', event.currentTarget.value)} placeholder="0 9 * * 1-5" /></label> : <div class="schedule-field"><span>{zh ? '时间' : 'Time'}</span><ScheduleTimeControl mode="time" value={draft.time} language={language} onChange={(value) => field('time', value)} /></div>}</div>
    {draft.mode === 'weekly' && <div class="schedule-field"><span>{zh ? '星期' : 'Weekday'}</span><ScheduleSelect placement="up" label={zh ? '星期' : 'Weekday'} value={draft.weekday} options={[0,1,2,3,4,5,6].map(day => ({ value: String(day), label: new Intl.DateTimeFormat(zh ? 'zh-CN' : 'en-US', { weekday: 'long', timeZone: 'UTC' }).format(new Date(Date.UTC(2026, 7, 30 + day))) }))} onChange={(value) => field('weekday', value)} /></div>}
    {draft.mode !== 'once' && <div class="schedule-editor-grid"><label><span>{zh ? '时区' : 'Timezone'}</span><input value={draft.timezone} onInput={(event) => field('timezone', event.currentTarget.value)} placeholder="Asia/Shanghai" /></label><div class="schedule-field"><span>{zh ? '错过执行' : 'If missed'}</span><ScheduleSelect placement="up" label={zh ? '错过执行' : 'If missed'} value={draft.missedPolicy} options={[{ value: 'run_once', label: zh ? '恢复后执行一次' : 'Run once after resume' }, { value: 'skip', label: zh ? '跳过并等下次' : 'Skip until next time' }]} onChange={(value) => field('missedPolicy', value as LocalSchedule['missedPolicy'])} /></div></div>}
    <div class="schedule-editor-actions">{schedule && <><button type="button" class="schedule-delete" onClick={() => void remove?.()}><Trash2 />{zh ? '删除' : 'Delete'}</button><button type="button" onClick={() => void openTask?.()}>{zh ? '打开任务' : 'Open task'}</button><button type="button" onClick={() => void runNow?.()}><Play />{zh ? '立即运行' : 'Run now'}</button>{schedule.status !== 'completed' && <button type="button" onClick={() => void pause?.()}>{schedule.status === 'active' ? (zh ? '暂停' : 'Pause') : (zh ? '恢复' : 'Resume')}</button>}</>}<span /><button type="button" onClick={close}>{zh ? '取消' : 'Cancel'}</button><button class="primary" type="submit" disabled={saving || !draft.name.trim() || !draft.prompt.trim() || !draft.taskId}>{saving ? (zh ? '保存中…' : 'Saving…') : (zh ? '保存' : 'Save')}</button></div>
  </form></div>;
}

function scheduleDraft(schedule: LocalSchedule | undefined, taskId: string): ScheduleEditorDraft {
  const timezone = schedule?.trigger.kind === 'cron' ? schedule.trigger.timezone : Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC', trigger = schedule?.trigger, cron = trigger?.kind === 'cron' ? trigger.expression : '0 9 * * 1-5', hourly = cron.match(/^(\d+) \* \* \* \*$/), parsed = cron.match(/^(\d+) (\d+) \* \* (\*|1-5|[0-6])$/), mode: ScheduleEditorDraft['mode'] = trigger?.kind === 'once' ? 'once' : hourly ? 'hourly' : parsed?.[3] === '*' ? 'daily' : parsed?.[3] === '1-5' ? 'weekdays' : parsed?.[3] && /^[0-6]$/.test(parsed[3]) ? 'weekly' : 'custom', defaultAt = new Date(Date.now() + 3_600_000); defaultAt.setSeconds(0, 0);
  return { taskId: schedule?.taskId || taskId, name: schedule?.name || '', prompt: schedule?.prompt || '', mode, at: trigger?.kind === 'once' ? datetimeLocal(trigger.at) : datetimeLocal(defaultAt.toISOString()), time: hourly ? `00:${hourly[1].padStart(2, '0')}` : parsed ? `${parsed[2].padStart(2, '0')}:${parsed[1].padStart(2, '0')}` : '09:00', weekday: parsed?.[3] && /^[0-6]$/.test(parsed[3]) ? parsed[3] : '1', cron, timezone, missedPolicy: schedule?.missedPolicy || 'run_once' };
}
function scheduleTriggerFromDraft(draft: ScheduleEditorDraft): LocalSchedule['trigger'] { if (draft.mode === 'once') { const timestamp = new Date(draft.at).getTime(); if (!Number.isFinite(timestamp)) throw Error('Choose a valid run time.'); return { kind: 'once', at: new Date(timestamp).toISOString() }; } const [hour, minute] = draft.time.split(':').map(Number), expression = draft.mode === 'hourly' ? `${Number(minute) || 0} * * * *` : draft.mode === 'daily' ? `${Number(minute) || 0} ${Number(hour) || 0} * * *` : draft.mode === 'weekdays' ? `${Number(minute) || 0} ${Number(hour) || 0} * * 1-5` : draft.mode === 'weekly' ? `${Number(minute) || 0} ${Number(hour) || 0} * * ${draft.weekday}` : draft.cron; return { kind: 'cron', expression, timezone: draft.timezone.trim() }; }
function datetimeLocal(value: string) { const date = new Date(value), local = new Date(date.getTime() - date.getTimezoneOffset() * 60_000); return local.toISOString().slice(0, 16); }
function sortSchedules(items: LocalSchedule[]) { return [...items].sort((a, b) => (a.nextRunAt ?? Number.MAX_SAFE_INTEGER) - (b.nextRunAt ?? Number.MAX_SAFE_INTEGER) || b.updatedAt - a.updatedAt); }
function scheduleSummary(schedule: LocalSchedule, language: UiLanguage) { const zh = language === 'zh'; if (schedule.trigger.kind === 'once') return `${zh ? '一次' : 'Once'} · ${new Intl.DateTimeFormat(zh ? 'zh-CN' : 'en-US', { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(schedule.trigger.at))}`; const expression = schedule.trigger.expression, hourly = expression.match(/^(\d+) \* \* \* \*$/), parsed = expression.match(/^(\d+) (\d+) \* \* (\*|1-5|[0-6])$/), time = parsed ? `${parsed[2].padStart(2, '0')}:${parsed[1].padStart(2, '0')}` : ''; if (hourly) return `${zh ? '每小时' : 'Hourly'} · :${hourly[1].padStart(2, '0')}`; if (parsed?.[3] === '*') return `${zh ? '每天' : 'Daily'} · ${time}`; if (parsed?.[3] === '1-5') return `${zh ? '工作日' : 'Weekdays'} · ${time}`; if (parsed?.[3] && /^[0-6]$/.test(parsed[3])) return `${zh ? '每周' : 'Weekly'} · ${time}`; return `${expression} · ${schedule.trigger.timezone}`; }
function scheduleStatus(schedule: LocalSchedule, language: UiLanguage) { const zh = language === 'zh'; if (schedule.lastStatus === 'queued') return zh ? '已排队' : 'Queued'; if (schedule.lastStatus === 'running') return zh ? '运行中' : 'Running'; if (schedule.lastStatus === 'failed') return zh ? '失败' : 'Failed'; if (schedule.status === 'paused') return zh ? '已暂停' : 'Paused'; if (schedule.status === 'completed') return zh ? '已完成' : 'Completed'; if (schedule.nextRunAt) return `${zh ? '下次' : 'Next'} ${relative(schedule.nextRunAt, language)}`; return zh ? '运行中' : 'Active'; }

function BrandMark({ hero }: { hero?: boolean }) {
  return (
    <span class={hero ? "hero-mark" : "mark"}>
      <img src={logo} alt="" />
    </span>
  );
}
function attachmentLabel(item: { kind: string; name: string; mimeType?: string }) {
  if (item.kind === 'pdf') return 'PDF';
  if (item.kind === 'document') return 'Word';
  if (item.kind === 'spreadsheet') return item.name.toLowerCase().endsWith('.csv') ? 'CSV' : 'Spreadsheet';
  if (item.kind === 'presentation') return 'Presentation';
  if (item.kind === 'image') return item.mimeType?.split('/')[1]?.toUpperCase() || 'Image';
  if (item.kind === 'text') return item.name.split('.').pop()?.toUpperCase() || 'Text';
  if (item.kind === 'archive') return 'Archive';
  return 'File';
}
function attachmentCanPreview(item: AttachmentRef) {
  return item.kind === 'image' || item.kind === 'text' || item.kind === 'pdf' || item.kind === 'document' || item.kind === 'spreadsheet' || item.kind === 'presentation';
}
function formatAttachmentSize(bytes: number) {
  return bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(bytes >= 10 * 1024 * 1024 ? 0 : 1)} MB` : `${Math.max(1, Math.ceil(bytes / 1024))} KB`;
}
function AttachmentTypeIcon({ item }: { item?: { kind: string } }) {
  if (!item) return <Files />;
  if (item.kind === 'image') return <FileImage />;
  if (item.kind === 'pdf') return <span class="attachment-pdf-icon"><FileText /><b>PDF</b></span>;
  if (item.kind === 'spreadsheet') return <FileSpreadsheet />;
  if (item.kind === 'presentation') return <Presentation />;
  if (item.kind === 'archive') return <FileArchive />;
  return <FileText />;
}
type ImageDimensions = { width: number; height: number };

function AttachmentThumbnail({ item, className = "", onImageDimensions }: { item: AttachmentRef; className?: string; onImageDimensions?: (value?: ImageDimensions) => void }) {
  const [thumbnail, setThumbnail] = useState<string>('');
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    setThumbnail('');
    setFailed(false);
    onImageDimensions?.();
    if (item.kind !== 'image') return;
    let live = true;
    window.shun.previewAttachment(item.taskId, item.id, 1, 'model').then(preview => {
      if (live && preview.mode === 'image') {
        setThumbnail(`data:${preview.mimeType};base64,${preview.data}`);
        if (preview.width && preview.height) onImageDimensions?.({ width: preview.width, height: preview.height });
      }
    }).catch(() => {});
    return () => { live = false; };
  }, [item.id, item.sha256, onImageDimensions]);
  const image = item.kind === 'image';
  return <span class={`attachment-thumb ${thumbnail && !failed ? 'has-image' : item.kind} ${className}`.trim()}>
    {/* A picture on its way is a grey block, never the glyph that says it is missing. */}
    {image
      ? (thumbnail && !failed
        ? <img src={thumbnail} alt={item.name} onError={() => setFailed(true)} />
        : <span class="attachment-skeleton" aria-hidden="true" />)
      : <AttachmentTypeIcon item={item} />}
  </span>;
}
function adaptiveImageCardStyle(dimensions?: ImageDimensions) {
  if (!dimensions || dimensions.width <= 0 || dimensions.height <= 0) return undefined;
  const ratio = dimensions.width / dimensions.height,
    // A picture in a conversation is read beside the sentence it came with, not
    // instead of it: the card is capped in width and, more importantly, in height,
    // so a wide screenshot and a tall one take comparable room in the feed.
    width = Math.min(360, 260 * ratio);
  return { width: `min(${Math.max(1, Math.round(width))}px, 100%)`, height: 'auto', aspectRatio: `${dimensions.width} / ${dimensions.height}` };
}
/**
 * How this app asks to restart from a message.
 *
 * One wording for one question, wherever it is asked: the machine that runs the
 * task says this in its own dialog, and a question that arrives over a link is
 * said the same way, in the language of the person reading it, in the same
 * dialog — a confirmation is not a different thing to read because it crossed a
 * link.
 */
function restartQuestion(laterMessages: number, changedFiles: number, language: UiLanguage) {
  const zh = language === "zh";
  return {
    title: zh ? "从这里重新开始？" : "Restart from this message?",
    body: zh
      ? `将移除后续 ${laterMessages} 条消息${changedFiles ? `，并恢复 ${changedFiles} 个已变更文件` : ""}。外部副作用（例如已发送消息或已发布内容）不会撤销。`
      : `This removes ${laterMessages} later message${laterMessages === 1 ? "" : "s"}${changedFiles ? ` and restores ${changedFiles} changed file${changedFiles === 1 ? "" : "s"}` : ""}. External side effects, such as sent messages or published content, are not undone.`,
    label: zh ? "回退并继续" : "Revert and continue",
  };
}

/**
 * A follow-up waiting for the run in progress.
 *
 * One row, drawn the same way whether the run it is waiting for is this
 * machine's or the other one's: what a person sees is a message they wrote and
 * have not sent yet, and the three things they can do with it are the same on
 * either side of a link.
 */
function QueuedMessages<T extends { id: string; text: string; attachments?: Array<{ name: string }>; pending?: boolean }>({ items, language, edit, sendNow, remove }: {
  items: T[];
  language: UiLanguage;
  edit: (item: T) => void;
  sendNow: (item: T) => void;
  remove: (item: T) => void;
}) {
  const zh = language === 'zh';
  return <div class="queue">
    {items.map((item) => {
      const wording = item.text || (item.attachments || []).map((entry) => entry.name).join(', ');
      return <div key={item.id} class={item.pending ? 'pending' : ''} aria-busy={item.pending ? 'true' : undefined}>
        {/**
          * A message written on one machine and queued on another is on its way
          * until that machine confirms it. The row says so with the app's own
          * indicator rather than reading as a queue nobody has answered for —
          * and what is being handed over can still be acted on, because both
          * sides are naming the same message and the link keeps its order.
          */}
        <span>{item.pending ? <><LoaderCircle class="loading-spinner" />{zh ? '发送中' : 'Sending'}</> : (zh ? '已排队' : 'Queued')}</span>
        <p title={wording}>{wording}</p>
        <button
          class="queue-edit"
          title={zh ? '拉回输入框编辑' : 'Return to composer and edit'}
          aria-label={zh ? '编辑这条排队消息' : 'Edit queued message'}
          onClick={() => edit(item)}
        >
          <FilePenLine />
        </button>
        <button
          class="queue-send-now"
          title={zh ? '停止当前回复并立即发送' : 'Stop the current response and send now'}
          aria-label={zh ? '立即发送这条消息' : 'Send this message now'}
          onClick={() => sendNow(item)}
        >
          <ArrowUp />
        </button>
        <button
          aria-label={zh ? '取消这条排队消息' : 'Remove queued message'}
          onClick={() => remove(item)}
        >
          <X />
        </button>
      </div>;
    })}
  </div>;
}

function AttachmentCard({ item, remove, open, compact, adaptiveImage = false }: { item: AttachmentRef; remove?: (item: AttachmentRef) => void; open: (item: AttachmentRef) => void; compact: boolean; adaptiveImage?: boolean }) {
  const image = item.kind === 'image', previewable = attachmentCanPreview(item),
    [dimensions, setDimensions] = useState<ImageDimensions | undefined>();
  return <div class={`attachment-card ${compact ? 'compact' : ''} ${image ? 'image-card' : ''} ${adaptiveImage ? 'adaptive-image-card' : ''}`} style={image && adaptiveImage ? adaptiveImageCardStyle(dimensions) : undefined} onContextMenu={image ? (event) => { event.preventDefault(); window.shun.showAttachmentImageMenu(item.taskId, item.id); } : undefined}>
    {previewable ? <button type="button" class="attachment-open" title={item.name} onClick={() => open(item)}>
      <AttachmentThumbnail item={item} onImageDimensions={image && adaptiveImage ? setDimensions : undefined} />
      {!image && <span class="attachment-copy"><b>{item.name}</b><small>{attachmentLabel(item)} · {formatAttachmentSize(item.size)}</small></span>}
    </button> : <div class="attachment-open attachment-static" title={item.name}>
      <AttachmentThumbnail item={item} />
      <span class="attachment-copy"><b>{item.name}</b><small>{attachmentLabel(item)} · {formatAttachmentSize(item.size)}</small></span>
    </div>}
    {remove && <button type="button" class="attachment-remove" aria-label={`Remove ${item.name}`} onClick={() => remove(item)}><X /></button>}
  </div>;
}
const AttachmentCards = memo(function AttachmentCards({ items, remove, open, compact, adaptiveImages = false }: { items: AttachmentRef[]; remove?: (item: AttachmentRef) => void; open: (item: AttachmentRef) => void; compact: boolean; adaptiveImages?: boolean }) {
  return <div class={`attachment-cards ${compact ? 'compact' : ''}`}>{items.map(item => <AttachmentCard key={item.id} item={item} remove={remove} open={open} compact={compact} adaptiveImage={adaptiveImages && item.kind === 'image'} />)}</div>;
});

const ToolMedia = memo(function ToolMedia({ tools, open }: { tools: ToolEvent[]; open: (item: AttachmentRef) => void }) {
  const seen = new Set<string>(), items = tools.flatMap(tool => tool.attachments || []).filter(item => !seen.has(item.id) && seen.add(item.id));
  return items.length ? <div class="tool-media"><AttachmentCards items={items} open={open} compact={false} adaptiveImages /></div> : null;
});

/**
 * One identity for a set of handlers that read live state.
 *
 * The returned object is created once and never changes, so it can be handed to memoized
 * children; each call reaches the handler this render produced, which is what a callback
 * that reads current state has to do anyway.
 */
function useStableHandlers<T extends Record<string, (...args: any[]) => any>>(latest: T): T {
  const box = useRef(latest);
  box.current = latest;
  const stable = useRef<T | null>(null);
  if (!stable.current) {
    const forwarded: Record<string, (...args: any[]) => any> = {};
    for (const key of Object.keys(latest)) forwarded[key] = (...args) => box.current[key](...args);
    stable.current = forwarded as T;
  }
  return stable.current;
}

function TaskHistory({
  personal = false,
  turns,
  attachments,
  workspace,
  running,
  language,
  retry,
  revise,
  copyText,
  openAttachment,
  openPluginViewRequest,
  openLocalPath,
  hitTurnId,
  onExpandTool,
  renderTurnAttachments,
  renderTurnExtra,
}: {
  personal?: boolean;
  turns: Turn[];
  attachments: AttachmentRef[];
  /**
   * What a message carried, drawn in the message's own attachment slot — above
   * its text, where the machine that ran it draws the same files.
   */
  renderTurnAttachments?: (turn: Turn) => any;
  /** Rendered inside a turn's body, after its content. */
  renderTurnExtra?: (turn: Turn) => any;
  workspace: string;
  running: string;
  language: UiLanguage;
  hitTurnId?: string;
  /** Absent when the conversation is not this machine's to edit or retry. */
  retry?: (id: string) => void;
  revise?: (id: string, value: string) => void | Promise<void>;
  copyText: (value: string) => Promise<void>;
  openAttachment: (item: AttachmentRef, page?: number) => Promise<void>;
  openPluginViewRequest: (request: PluginViewRequest) => void;
  openLocalPath: (path: string) => void;
  onExpandTool?: (toolId: string) => void;
}) {
  const zh = language === "zh",
    [firstTurnId, setFirstTurnId] = useState<string | undefined>(() => turns[Math.max(0, turns.length - 24)]?.id),
    [editing, setEditing] = useState<{ id: string; value: string } | null>(null),
    visible = useMemo(() => {
      const index = firstTurnId ? turns.findIndex(turn => turn.id === firstTurnId) : -1;
      return turns.slice(index >= 0 ? index : Math.max(0, turns.length - 24));
    }, [turns, firstTurnId]),
    previousAttachmentNames = useRef<ReadonlyMap<string, string>>(new Map()),
    attachmentNames = useMemo(() => {
      const next = new Map([...attachments, ...visible.flatMap(turn => [...(turn.attachments || []), ...turnTools(turn).flatMap(tool => tool.attachments || [])])].map(item => [item.id, item.name]));
      const held = previousAttachmentNames.current;
      if (next.size === held.size && [...next].every(([id, name]) => held.get(id) === name)) return held;
      previousAttachmentNames.current = next;
      return next;
    }, [attachments, visible]),
    groups = useMemo(() => groupConversationTurns(visible), [visible]),
    hidden = Math.max(0, turns.length - visible.length);
  const historySentinel = useRef<HTMLDivElement>(null);
  const historyAnchor = useRef<{ root: HTMLElement; id: string; top: number; anchoring: string } | null>(null);
  const loadingHistory = useRef(false);
  useLayoutEffect(() => {
    const anchor = historyAnchor.current;
    if (anchor) {
      const node = anchor.root.querySelector<HTMLElement>(`[data-turn-id="${CSS.escape(anchor.id)}"]`);
      if (node) anchor.root.scrollTop += node.getBoundingClientRect().top - anchor.top;
      anchor.root.style.overflowAnchor = anchor.anchoring;
    }
    historyAnchor.current = null;
    loadingHistory.current = false;
  }, [firstTurnId]);
  useEffect(() => {
    const sentinel = historySentinel.current;
    const root = sentinel?.closest<HTMLElement>('.feed');
    if (!sentinel || !root || !hidden) return;
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting) || loadingHistory.current) return;
      const node = root.querySelector<HTMLElement>('[data-turn-id]');
      if (node?.dataset.turnId) {
        historyAnchor.current = { root, id: node.dataset.turnId, top: node.getBoundingClientRect().top, anchoring: root.style.overflowAnchor };
        root.style.overflowAnchor = 'none';
      }
      loadingHistory.current = true;
      setFirstTurnId(turns[Math.max(0, hidden - 24)]?.id);
    }, { root, rootMargin: '600px 0px 0px 0px' });
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [hidden, turns]);
  useEffect(() => {
    if (!hitTurnId) return;
    const target = turns.findIndex(turn => turn.id === hitTurnId);
    if (target >= 0 && target < hidden) setFirstTurnId(hitTurnId);
  }, [hitTurnId, turns, hidden]);
  return (
    <>
      {hidden > 0 && (
        <div ref={historySentinel} class="history-sentinel" aria-hidden="true" style="height:1px;overflow-anchor:none" />
      )}
      {groups.map((group) => (
        <section class="conversation-turn" key={group[0]?.id}>
          {group.map((turn) => (
            // One message is one memo boundary: a streamed token replaces one turn, and
            // this is what keeps that token from asking the other hundred to draw again.
            <ConversationTurn
              key={turn.id}
              turn={turn}
              personal={personal}
              running={running}
              hitTurnId={hitTurnId}
              editing={editing?.id === turn.id ? editing : null}
              setEditing={setEditing}
              language={language}
              workspace={workspace}
              attachmentNames={attachmentNames}
              openAttachment={openAttachment}
              openPluginViewRequest={openPluginViewRequest}
              openLocalPath={openLocalPath}
              copyText={copyText}
              retry={retry}
              revise={revise}
              onExpandTool={onExpandTool}
              renderTurnAttachments={renderTurnAttachments}
              renderTurnExtra={renderTurnExtra}
            />
          ))}
        </section>
      ))}
    </>
  );
}

const ConversationTurn = memo(function ConversationTurn({
  personal = false,
  turn,
  running,
  hitTurnId,
  editing,
  setEditing,
  language,
  workspace,
  attachmentNames,
  openAttachment,
  openPluginViewRequest,
  openLocalPath,
  copyText,
  retry,
  revise,
  onExpandTool,
  renderTurnAttachments,
  renderTurnExtra,
}: {
  personal?: boolean;
  turn: Turn;
  running: string;
  hitTurnId?: string;
  editing: { id: string; value: string } | null;
  setEditing: (next: { id: string; value: string } | null) => void;
  language: UiLanguage;
  workspace: string;
  attachmentNames: ReadonlyMap<string, string>;
  openAttachment: (item: AttachmentRef, page?: number) => Promise<void>;
  openPluginViewRequest: (request: PluginViewRequest) => void;
  openLocalPath: (path: string) => void;
  copyText: (value: string) => Promise<void>;
  retry?: (id: string) => void;
  revise?: (id: string, value: string) => void | Promise<void>;
  onExpandTool?: (toolId: string) => void;
  renderTurnAttachments?: (turn: Turn) => any;
  renderTurnExtra?: (turn: Turn) => any;
}) {
  const zh = language === "zh",
    trailingCompaction = trailingTurnCompaction(turn),
    body = trailingCompaction ? { ...turn, timeline: (turn.timeline || noTimeline).slice(0, -1) } : turn;
  return (
    <article
      class={`${turn.role} ${turn.id === running ? "running-turn" : ""} ${turn.id === hitTurnId ? "search-hit" : ""}`}
      data-turn-id={turn.id}
    >
      <div class={`body${editing?.id === turn.id ? " editing" : ""}`}>
        {editing?.id === turn.id ? (
                <form
                  class="turn-editor"
                  onSubmit={(event) => {
                    event.preventDefault();
                    const next = editing.value;
                    setEditing(null);
                    // Editing exists only where a caller can act on it; a remote
                    // conversation is not this machine's transcript to revise.
                    if (revise) void revise(turn.id, next);
                  }}
                >
                  <textarea
                    autoFocus
                    rows={Math.min(10, Math.max(2, editing.value.split("\n").length))}
                    value={editing.value}
                    onInput={(event) => setEditing({ id: turn.id, value: event.currentTarget.value })}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") setEditing(null);
                      if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
                        event.preventDefault();
                        event.currentTarget.form?.requestSubmit();
                      }
                    }}
                  />
                  <div>
                    <button type="button" onClick={() => setEditing(null)}>{zh ? "取消" : "Cancel"}</button>
                    <button class="primary" type="submit" disabled={!editing.value.trim() && !turn.attachments?.length}>{zh ? "保存并继续" : "Save and continue"}</button>
                  </div>
                </form>
              ) : (
                <>
                  {turn.backgroundUpdate ? <BackgroundUpdate value={turn.backgroundUpdate} language={language} workspace={workspace} openLocalPath={openLocalPath} /> : <TurnContent turn={body} running={running} language={language} workspace={workspace} attachmentNames={attachmentNames} openAttachment={openAttachment} openPluginViewRequest={openPluginViewRequest} openLocalPath={openLocalPath} copyText={copyText} onExpandTool={onExpandTool} renderAttachments={renderTurnAttachments} />}
                  {renderTurnExtra?.(body)}
                </>
              )}
              <ThinkingIndicator turn={turn} running={running} language={language} />
              {!personal && <TurnRuntime turn={turn} running={running} language={language} />}
              {!editing && turn.content && turn.id !== running && (turn.role === "user" || turn.completedAt) && (
                <div class="turn-actions">
                  <button
                    title={zh ? "复制" : "Copy"}
                    onClick={() => void copyText(turn.content)}
                  >
                    <Copy />
                    <span>{zh ? "复制" : "Copy"}</span>
                  </button>
                  {turn.role === "user" && revise && (
                    <button
                      title={zh ? "编辑并从这里继续" : "Edit and continue from here"}
                      onClick={() => setEditing({ id: turn.id, value: turn.content })}
                    >
                      <FilePenLine />
                      <span>{zh ? "编辑" : "Edit"}</span>
                    </button>
                  )}
                  {turn.role === "assistant" && turn.error && retry && (
                    <button onClick={() => retry(turn.id)}>
                      <RotateCcw />
                      {zh ? "重试" : "Retry"}
                    </button>
                  )}
                </div>
              )}
              {trailingCompaction && <ContextNotice value={trailingCompaction} language={language} />}
      </div>
    </article>
  );
});

function BackgroundUpdate({ value, language, workspace, openLocalPath }: { value: NonNullable<Turn['backgroundUpdate']>; language: UiLanguage; workspace: string; openLocalPath: (path: string) => void }) {
  return <aside class="assistant-update">
    <div class="assistant-update-label">{language === 'zh' ? '进展更新' : 'Update'}</div>
    <Message text={value.text} workspace={workspace} openLocalPath={openLocalPath} />
    <a class="assistant-update-link" href={`shun://task/${value.taskId}`}>{language === 'zh' ? '查看任务' : 'View task'}</a>
  </aside>;
}

function groupConversationTurns(turns: Turn[]) {
  const groups: Turn[][] = [];
  for (const turn of turns) {
    if (turn.role === "user" || turn.backgroundUpdate || groups.at(-1)?.[0]?.backgroundUpdate || !groups.length) groups.push([turn]);
    else groups.at(-1)!.push(turn);
  }
  return groups;
}
function TurnRuntime({
  turn,
  running,
  language,
}: {
  turn: Turn;
  running: string;
  language: UiLanguage;
}) {
  if (turn.role !== "assistant" || turn.error || !turn.startedAt) return null;
  if (turn.id === running) return null;
  if (!turn.completedAt) return null;
  return (
    <div class="turn-runtime completed">
      <span>
        {language === "zh" ? "耗时" : "Worked for"}{" "}
        <time>{formatElapsed(turn.completedAt - turn.startedAt)}</time>
      </span>
    </div>
  );
}
const ThinkingElapsed = memo(function ThinkingElapsed({ startedAt }: { startedAt?: number }) {
  const elapsedRef = useRef<HTMLTimeElement>(null);
  useEffect(() => {
    let timer = 0;
    const update = () => {
      const now = Date.now(),
        elapsed = startedAt ? Math.max(0, now - startedAt) : 0;
      if (elapsedRef.current) {
        elapsedRef.current.hidden = elapsed < 1000;
        elapsedRef.current.textContent = elapsed < 1000 ? "" : formatElapsed(elapsed);
      }
      timer = window.setTimeout(update, 1000 - (now % 1000));
    };
    update();
    return () => window.clearTimeout(timer);
  }, [startedAt]);
  return <time ref={elapsedRef} class="thinking-elapsed" hidden />;
});
function ThinkingIndicator({
  turn,
  running,
  language,
}: {
  turn: Turn;
  running: string;
  language: UiLanguage;
}) {
  const runningTurn = turn.id === running && Boolean(turn.phase) && !turnIsCompacting(turn),
    runningTool = turnTools(turn).some((tool) => tool.state === "running"),
    awaitingOutput = turnAwaitsModelOutput(turn),
    [quietAfterText, setQuietAfterText] = useState(false);
  useEffect(() => {
    setQuietAfterText(false);
    if (!runningTurn || runningTool || awaitingOutput) return;
    const timer = window.setTimeout(() => setQuietAfterText(true), 300);
    return () => window.clearTimeout(timer);
  }, [awaitingOutput, runningTool, runningTurn, turn.content]);
  const active = runningTurn && !runningTool && (awaitingOutput || quietAfterText);
  if (!active) return null;
  return (
    <div class="thinking">
      <ThinkingLabel label={thinkingLabel(turn.phase || "", language)} />
      <ThinkingElapsed key={turn.id} startedAt={turn.startedAt} />
    </div>
  );
}
const ThinkingLabel = memo(function ThinkingLabel({ label }: { label: string }) {
  return (
    <b class="thinking-label text-swipe">
      <SwipeLayers text={label} />
    </b>
  );
});
const fullscreenIcon =
  '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7 3H3v4M13 3h4v4M17 13v4h-4M7 17H3v-4"/></svg>';
function SwipeLayers({ text }: { text: string }) {
  return <span class="swipe-layers">{text}</span>;
}

function settledToolForDisplay(tool: ToolEvent, live: boolean): ToolEvent {
  return live || tool.state !== "running"
    ? tool
    : { ...tool, state: "done" };
}

const TurnContent = memo(function TurnContent({
  turn,
  running,
  language,
  workspace,
  attachmentNames,
  openAttachment,
  openPluginViewRequest,
  openLocalPath,
  copyText,
  onExpandTool,
  renderAttachments,
}: {
  turn: Turn;
  running: string;
  language: UiLanguage;
  workspace: string;
  attachmentNames: ReadonlyMap<string, string>;
  openAttachment: (item: AttachmentRef, page?: number) => Promise<void>;
  openPluginViewRequest: (request: PluginViewRequest) => void;
  openLocalPath: (path: string) => void;
  copyText: (value: string) => Promise<void>;
  onExpandTool?: (toolId: string) => void;
  /**
   * What this message carried, where a message's own attachments are drawn.
   *
   * The files of a message the other machine ran are not this machine's to open,
   * so they are drawn by whoever can read them — in the same slot, above the
   * text, because that is where the machine that ran the message draws them.
   * Nothing is returned for a message that carried nothing.
   */
  renderAttachments?: (turn: Turn) => any;
}) {
  const [expanded, setExpanded] = useState(false),
    timeline = turn.timeline || noTimeline,
    grouped = groupedTimeline(timeline),
    hidden = expanded ? 0 : Math.max(0, grouped.length - 60),
    entries = hidden ? grouped.slice(hidden) : grouped;
  if (timeline.length)
    return (
      <div class="turn-flow">
        {hidden > 0 && (
          <button class="activity-more" onClick={() => setExpanded(true)}>
            {language === "zh"
              ? `显示之前 ${hidden} 项活动`
              : `Show ${hidden} earlier activity items`}
          </button>
        )}
        {entries.map((entry: any, i) => {
          const hasLaterText = entries
            .slice(i + 1)
            .some((later: any) => later.type === "text" && later.text.trim());
          const activityLive = turn.id === running && !hasLaterText;
          return entry.type === "tool-group" ? (
            <Fragment key={`${entry.tools[0]?.batchId || entry.tools[0]?.id}-${entry.kind}`}>
              <ActionGroup
                tools={entry.tools}
                kind={entry.kind}
                language={language}
                workspace={workspace}
                attachmentNames={attachmentNames}
                openAttachment={openAttachment}
                live={activityLive}
                onExpandTool={onExpandTool}
              />
              <PluginViewCards tools={entry.tools} language={language} open={openPluginViewRequest} copy={copyText} />
            </Fragment>
          ) : entry.type === "text" ? (
            <Message
              key={`${hidden + i}-text`}
              text={entry.text}
              workspace={workspace}
              streaming={turn.id === running && i === entries.length - 1}
              openLocalPath={openLocalPath}
            />
          ) : entry.type === "tool" ? (
            <div class="tool-with-media" key={entry.tool.id}>
              <Tool
                tool={settledToolForDisplay(entry.tool, activityLive)}
                attachmentNames={attachmentNames}
              />
              <ToolMedia tools={[entry.tool]} open={(item) => void openAttachment(item)} />
              <PluginViewCards tools={[entry.tool]} language={language} open={openPluginViewRequest} copy={copyText} />
            </div>
          ) : (
            <ContextNotice
              key={`${hidden + i}-context`}
              value={entry.context}
              language={language}
            />
          );
        })}
      </div>
    );
  const tools = turnTools(turn), carried = renderAttachments?.(turn) || null;
  return (
    <>
      {carried}
      {!!turn.attachments?.length && <AttachmentCards items={turn.attachments} open={(item) => void openAttachment(item)} compact adaptiveImages={turn.attachments.filter((item) => item.kind === "image").length === 1} />}
      {!!tools.length && (
        <>
          <ToolGroup
            tools={tools}
            attachmentNames={attachmentNames}
            openAttachment={openAttachment}
            live={turn.id === running && !turn.content.trim()}
          />
          <PluginViewCards tools={tools} language={language} open={openPluginViewRequest} copy={copyText} />
        </>
      )}{" "}
      {turn.content && (turn.role === "user" && (turn.attachments?.length || carried) ? <div class="attachment-message-text"><Message text={turn.content} workspace={workspace} streaming={turn.id === running} openLocalPath={openLocalPath} /></div> : <Message text={turn.content} workspace={workspace} streaming={turn.id === running} openLocalPath={openLocalPath} />)}
    </>
  );
});

const PluginViewCards = memo(function PluginViewCards({ tools, language, open, copy }: { tools: ToolEvent[]; language: UiLanguage; open: (request: PluginViewRequest) => void; copy: (value: string) => Promise<void> }) {
  const requests = [...new Map(tools
    .filter(tool => tool.state === "done" && tool.pluginView)
    .map(tool => [`${tool.pluginView!.pluginId}:${tool.pluginView!.viewId}`, tool.pluginView!])).values()];
  if (!requests.length) return null;
  return <div class="plugin-view-cards">{requests.map(request => {
    const title = request.title || request.viewId, pluginName = request.pluginName || request.pluginId;
    const showPluginName = pluginName.trim().toLocaleLowerCase() !== title.trim().toLocaleLowerCase();
    const externalUrl = request.resource?.url;
    if (externalUrl) return <div class="plugin-view-card has-resource" key={`${request.pluginId}:${request.viewId}`}>
      <span class="plugin-view-card-main plugin-view-card-resource">{request.iconUrl && <span class="plugin-view-card-icon"><img src={request.iconUrl} alt="" /></span>}<span><b>{title}</b><span class="plugin-view-card-address-row"><small class="plugin-view-card-address" title={externalUrl}>{externalUrl}</small><button class="plugin-view-card-copy" type="button" title={language === "zh" ? "复制地址" : "Copy address"} aria-label={`${language === "zh" ? "复制地址" : "Copy address"} ${externalUrl}`} onClick={() => void copy(externalUrl)}><Copy /></button></span></span></span>
      <span class="plugin-view-card-actions">
        <button class="plugin-view-card-action-preview" type="button" onClick={() => open(request)} aria-label={`${language === "zh" ? "预览" : "Preview"} ${title}`}><Eye /><span>Preview</span></button>
        <button class="plugin-view-card-external" type="button" title={language === "zh" ? "在默认浏览器中打开" : "Open in default browser"} aria-label={`${language === "zh" ? "在默认浏览器中打开" : "Open in default browser"} ${externalUrl}`} onClick={() => window.open(externalUrl, "_blank", "noopener,noreferrer")}><ExternalLink /><span>{language === "zh" ? "浏览器" : "Browser"}</span></button>
      </span>
    </div>;
    return <div class="plugin-view-card" key={`${request.pluginId}:${request.viewId}`}><button class="plugin-view-card-preview" type="button" onClick={() => open(request)} aria-label={`${language === "zh" ? "查看" : "View"} ${title}`}><span class="plugin-view-card-main">{request.iconUrl && <span class="plugin-view-card-icon"><img src={request.iconUrl} alt="" /></span>}<span><b>{title}</b>{showPluginName && <small>{pluginName}</small>}</span></span><span class="plugin-view-card-open"><Eye />{language === "zh" ? "查看" : "View"}</span></button></div>;
  })}</div>;
});

function groupedTimeline(entries: NonNullable<Turn["timeline"]>) {
  // One message's activity list is read again on every redraw of its turn, and the entry
  // list itself is only ever replaced. Grouping the same list twice produced the same
  // groups as new arrays to diff each time; grouping it once produces the same arrays, so
  // nothing below them has to be redrawn at all.
  const remembered = groupedTimelines.get(entries)
  if (remembered) return remembered
  const groups = readGroupedTimeline(entries)
  groupedTimelines.set(entries, groups)
  return groups
}
const groupedTimelines = new WeakMap<readonly unknown[], any[]>()
// A turn without a timeline has no list of its own: sharing one empty list keeps the
// grouping above keyed on something whose identity does not change every render.
const noTimeline: NonNullable<Turn["timeline"]> = []
function readGroupedTimeline(entries: NonNullable<Turn["timeline"]>) {
  const result: any[] = [];
  for (let index = 0; index < entries.length; index++) {
    const entry = entries[index];
    if (entry.type === "text" && isActionProgress(entry.text)) continue;
    if (entry.type === "tool") {
      const kind = toolGroupKind(entry.tool),
        target = toolTarget(entry.tool);
      const previous = result.at(-1);
      const refreshesFailedEdit =
        entry.tool.name === "read" &&
        entry.tool.state === "done" &&
        previous?.type === "tool-group" &&
        previous.kind === "change" &&
        previous.target === target &&
        previous.tools.some(isRefreshableEditFailure);
      if (refreshesFailedEdit) {
        previous.tools.push(entry.tool);
        previous.recovered = true;
        continue;
      }
      const sameBatch = Boolean(
        entry.tool.batchId && previous?.batchId === entry.tool.batchId,
      );
      const sameLogicalActivity =
        previous?.type === "tool-group" &&
        previous.kind === kind &&
        (kind !== "change" || previous.target === target);
      if (
        previous?.type === "tool-group" &&
        previous.kind === kind &&
        (sameBatch || sameLogicalActivity)
      )
        previous.tools.push(entry.tool);
      else
        result.push({
          type: "tool-group",
          kind,
          target,
          batchId: entry.tool.batchId,
          tools: [entry.tool],
        });
      continue;
    }
    result.push(entry);
  }
  return result;
}

function isActionProgress(text: string) {
  const value = text.trim();
  if (
    /^(?:Running focused verification\.|Inspecting only the source ranges needed for the next change\.|Reading only the files needed for the next change\.|Applying the next coherent change\.|Recording evidence from the selected official sources\.)$/i.test(
      value,
    )
  )
    return true;
  // Tool rows already show these intermediate actions. Keeping the model's
  // slightly reworded narration between every read prevents related reads
  // from collapsing into one useful activity group.
  return (
    value.length < 260 &&
    /^(?:正在(?:读取|检查|定位|运行|执行|重新运行|修复|实施|准备修改)|类型检查已通过)/.test(
      value,
    )
  );
}
function isShellInspection(tool: ToolEvent) {
  if (!isShellTool(tool)) return false;
  return /^(?:sed\s+-n|grep\b|rg\b|cat\b|head\b|tail\b|ls\b|find\b|wc\b)/i.test(shellCommand(tool));
}
function isVerificationRun(tool: ToolEvent) {
  if (!isShellTool(tool)) return false;
  return /(?:^|&&|;)\s*(?:npm|pnpm|yarn)\s+(?:test|run\s+(?:test|typecheck|build|lint))\b|(?:^|&&|;)\s*(?:npx\s+)?tsc\b|(?:^|&&|;)\s*node\s+--test\b|\b(?:vitest|jest|pytest)\b/i.test(shellCommand(tool));
}
function toolGroupKind(tool: ToolEvent) {
  return tool.name === "web_search" || tool.name === "web_read" || tool.name === "web_history_read" || tool.name === "research_fanout"
    ? "research"
    : productToolPresentation(tool)?.kind === "background"
      ? "background"
      : tool.name === "attachment_save" || tool.name === "write" || tool.name === "edit" || tool.name === "edit_lines" || tool.name === "replace_all"
        ? "change"
        : isVerificationRun(tool)
          ? "verification"
          : isShellTool(tool) && !isShellInspection(tool)
            ? "command"
          : "inspection";
}
function isRefreshableEditFailure(tool: ToolEvent) {
  return (
    (tool.name === "edit" || tool.name === "edit_lines" || tool.name === "replace_all") &&
    tool.state === "error" &&
    /Expected one exact match, found (?:0|[2-9]\d*)/.test(tool.output || "")
  );
}
function recoveredEditGroup(tools: ToolEvent[]) {
  return (
    tools.some(isRefreshableEditFailure) &&
    tools.some(
      (tool) =>
        tool.name === "read" &&
        tool.state === "done" &&
        tools.some(
          (failed) =>
            isRefreshableEditFailure(failed) &&
            toolTarget(failed) === toolTarget(tool),
        ),
    )
  );
}
function isRecoveredBrowserConnectionFailure(tool: ToolEvent, tools: ToolEvent[]) {
  if (
    tool.state !== "error" ||
    productToolPresentation(tool)?.kind !== "browser" ||
    !/(?:not connected|connection (?:changed|closed)|unknown or released Browser Use session)/i.test(tool.output || "")
  ) return false;
  const index = tools.indexOf(tool);
  return tools.slice(index + 1).some(
    (later) => later.state === "done" && productToolPresentation(later)?.kind === "browser",
  );
}
function attachmentToolName(tool: ToolEvent, id: string, names?: ReadonlyMap<string, string>) {
  if (!names) return id
  const known = names.get(id)
  if (known) return known
  try {
    const output = JSON.parse(tool.output || '{}'), name = output?.attachment?.name || output?.details?.attachment?.name
    if (typeof name === 'string' && name.trim()) return name.trim()
  } catch {}
  return 'attachment'
}
/*
 * A tool row's target is a pure reading of one tool record, and a record is replaced
 * when it changes rather than edited in place. Remembering the reading against the
 * record it came from turns every later render of the same row into a lookup — a
 * conversation redraws on every streamed token, and re-parsing the same inputs and
 * re-running the same compaction regexes on each of those redraws is what it was
 * spending its frames on.
 */
function toolTarget(tool: ToolEvent, attachmentNames?: ReadonlyMap<string, string>) {
  const remembered = toolTargets.get(tool)
  if (remembered && remembered.attachmentNames === attachmentNames) return remembered.value
  const value = readToolTarget(tool, attachmentNames)
  toolTargets.set(tool, { attachmentNames, value })
  return value
}
const toolTargets = new WeakMap<ToolEvent, { attachmentNames?: ReadonlyMap<string, string>; value: string }>()
function readToolTarget(tool: ToolEvent, attachmentNames?: ReadonlyMap<string, string>) {
  const product = productToolPresentation(tool);
  if (product) return product.detail;
  try {
    const input = JSON.parse(tool.input || "{}");
    return String(
      tool.name === "web_search" || tool.name === "search"
        ? webSearchQuery(input)
        : tool.name === "web_read"
          ? webReadUrl(input)
          : tool.name === "research_fanout"
            ? Array.isArray(input.questions) ? String(input.questions[0] || "").trim() : ""
            : tool.name === "attachment_list"
            ? "uploaded files"
            : tool.name === "attachment_read" || tool.name === "attachment_view"
              ? attachmentToolName(tool, input.attachment_id || "attachment", attachmentNames)
          : tool.name === "mcp_list"
            ? input.server || "configured MCP servers"
            : tool.name === "mcp_call"
              ? `${input.server || "MCP"}/${input.name || "tool"}`
          : isShellTool(tool)
            ? shellCommand(tool)
            : input.path || ".",
    ).trim();
  } catch {
    return tool.name;
  }
}
function displayToolTarget(tool: ToolEvent, workspace: string, attachmentNames?: ReadonlyMap<string, string>) {
  const remembered = displayedToolTargets.get(tool)
  if (remembered && remembered.workspace === workspace && remembered.attachmentNames === attachmentNames) return remembered.value
  const value = isShellTool(tool)
    ? compactShellActivity(shellCommand(tool), workspace)
    : compactActivityTarget(toolTarget(tool, attachmentNames), workspace)
  displayedToolTargets.set(tool, { workspace, attachmentNames, value })
  return value
}
const displayedToolTargets = new WeakMap<ToolEvent, { workspace: string; attachmentNames?: ReadonlyMap<string, string>; value: string }>()
function actionGroupCopy(
  tools: ToolEvent[],
  kind: "research" | "inspection" | "command" | "change" | "verification" | "background",
  language: UiLanguage,
  workspace: string,
  attachmentNames?: ReadonlyMap<string, string>,
) {
  const zh = language === "zh",
    running = tools.some((tool) => tool.state === "running"),
    recovered = recoveredEditGroup(tools),
    browserOnly = tools.length > 0 && tools.every((tool) => productToolPresentation(tool)?.kind === "browser"),
    pluginDiscoveryOnly = tools.length > 0 && tools.every((tool) => tool.name === "plugin_tool_search"),
    cloudflareOnly = tools.length > 0 && tools.every((tool) => productToolPresentation(tool)?.kind === "cloudflare"),
    backgroundOnly = tools.length > 0 && tools.every((tool) => productToolPresentation(tool)?.kind === "background"),
    failures = tools.filter(
      (tool) =>
        tool.state === "error" &&
        !(recovered && isRefreshableEditFailure(tool)),
    ).length,
    allFailed = summarizedFailureCount(failures, tools.length) > 0;
  const activityTargets = tools.map((tool) => displayToolTarget(tool, workspace, attachmentNames)).filter(Boolean),
    activityDetail = latestActivityDetail(activityTargets, tools.length, language),
    activityMore = latestActivityDetail(activityTargets, tools.length, language, true),
    rawTargets = [
    ...new Set(
      activityTargets,
    ),
  ], meaningfulTargets = rawTargets.filter(target => target !== "."),
    targets = meaningfulTargets.length ? meaningfulTargets : rawTargets;
  const visibleFailures = summarizedFailureCount(failures, tools.length),
    failureText = visibleFailures
    ? zh
      ? `${visibleFailures} 次失败`
      : `${visibleFailures} failed`
    : "";
  const detail = [
    activityDetail,
    failureText,
  ]
    .filter(Boolean)
    .join(" · ");
  if (kind === "change")
    return {
      title: zh
        ? running
          ? targets.length === 1
            ? `正在修改 ${targets[0]}`
            : targets.length > 1
              ? `正在修改 ${targets.length} 个文件`
              : "正在修改"
          : recovered
            ? `已刷新 ${targets[0] || "修改原文"}`
            : allFailed
              ? "修改未成功"
              : targets.length === 1
                ? `已修改 ${targets[0]}`
                : `已修改 ${targets.length} 个文件`
        : running
          ? targets.length === 1
            ? `Changing ${targets[0]}`
            : targets.length > 1
              ? `Changing ${targets.length} files`
              : "Applying changes"
          : recovered
            ? `Refreshed ${targets[0] || "edit source"}`
            : allFailed
              ? "Changes failed"
              : targets.length === 1
                ? `Changed ${targets[0]}`
                : `Changed ${targets.length} files`,
      detail: recovered
        ? zh
          ? "原文已变化 · 已读取当前内容"
          : "Source changed · current content loaded"
        : [activityMore, failureText].filter(Boolean).join(" · "),
    };
  if (kind === "research")
    {
      const opened = new Set(tools.filter((tool) => tool.name === "web_read" && tool.state === "done").map(tool => toolTarget(tool)));
      const reading = tools.some((tool) => tool.name === "web_read" && tool.state === "running"),
        includesRead = tools.some((tool) => tool.name === "web_read"),
        fanoutOnly = tools.length > 0 && tools.every((tool) => tool.name === "research_fanout");
      if (fanoutOnly)
        return {
          title: zh
            ? running
              ? "正在并行调研"
              : allFailed
                ? "并行调研未成功"
                : "已并行调研"
            : running
              ? "Researching in parallel"
              : allFailed
                ? "Parallel research failed"
                : "Researched in parallel",
          detail,
        };
      return {
        title: zh
          ? running
            ? reading ? "正在读取网页" : "正在搜索网页"
            : allFailed
              ? includesRead ? "网页读取未成功" : "网页搜索未成功"
            : opened.size
              ? `已读取 ${opened.size} 个网页`
              : "已搜索网页"
          : running
            ? reading ? "Reading web page" : "Searching web"
            : allFailed
              ? includesRead ? "Web page read failed" : "Web search failed"
            : opened.size
              ? `Read ${opened.size} web ${opened.size === 1 ? "page" : "pages"}`
              : "Searched web",
        detail,
      };
    }
  if (kind === "command")
    return {
      title: zh
        ? running
          ? "正在运行命令"
          : allFailed
            ? "命令未成功"
            : "命令已完成"
        : running
          ? "Running command"
          : allFailed
            ? "Command failed"
            : "Command completed",
      detail,
    };
      if (backgroundOnly)
        {
          const reading = tools.every((tool) => tool.name === "background_output"),
            finished = tools.some((tool) => productToolPresentation(tool)?.title === "Process finished"),
            started = tools.some((tool) => tool.name === "background_start"),
            stopped = tools.some((tool) => tool.name === "background_stop");
          return {
            title: zh
              ? running
                ? "正在观察后台进程"
                : allFailed
                  ? "后台进程操作失败"
                  : reading
                    ? "已读取后台进程输出"
                    : finished
                      ? "进程执行完成"
                    : started
                      ? "已启动后台进程"
                      : stopped
                        ? "已停止后台进程"
                        : "已更新后台进程"
              : running
                ? "Observing background processes"
                : allFailed
                  ? "Background process operation failed"
                  : reading
                    ? "Read background process output"
                    : finished
                      ? "Process finished"
                    : started
                      ? "Started background process"
                      : stopped
                        ? "Stopped background process"
                        : "Updated background processes",
            detail: [activityDetail, failureText].filter(Boolean).join(" · "),
          };
        }
  if (kind === "inspection")
    {
      if (pluginDiscoveryOnly) return {
        title: zh
          ? running ? "正在准备插件工具" : allFailed ? "插件工具准备失败" : "已准备插件工具"
          : running ? "Preparing plugin tools" : allFailed ? "Plugin tool preparation failed" : "Prepared plugin tools",
        detail: [activityMore, failureText].filter(Boolean).join(" · "),
      };
      if (cloudflareOnly) return {
        title: zh
          ? running ? "正在查询 Cloudflare" : allFailed ? "Cloudflare 查询失败" : "已查询 Cloudflare"
          : running ? "Querying Cloudflare" : allFailed ? "Cloudflare query failed" : "Queried Cloudflare",
        detail,
      };
      if (browserOnly) return {
        title: zh
          ? running
            ? "正在检查预览页面"
            : allFailed
              ? "预览页面检查失败"
              : "已检查预览页面"
          : running
            ? "Inspecting preview page"
            : allFailed
              ? "Preview page inspection failed"
              : "Inspected preview page",
        detail,
      };
      const reads = tools.filter((tool) => tool.name === "read" || tool.name === "read_pdf" || tool.name === "attachment_read" || tool.name === "attachment_view" || tool.name === "attachment_list").length,
        searches = tools.length - reads,
        targetAlreadyInTitle = Boolean(reads && !searches && targets.length === 1);
      return {
        title: zh
          ? running
            ? "正在读取或搜索代码"
            : allFailed
              ? "读取或搜索未成功"
            : reads && !searches
              ? reads === 1 && targets[0]
                ? `已读取 ${targets[0]}`
                : targets.length === 1
                  ? `已读取 ${targets[0]} ${reads} 次`
                  : `已读取 ${targets.length} 个文件（${reads} 次）`
              : `已完成 ${tools.length} 项读取/搜索`
          : running
            ? "Reading or searching code"
            : allFailed
              ? "Read or search failed"
            : reads && !searches
              ? reads === 1 && targets[0]
                ? `Read ${targets[0]}`
                : targets.length === 1
                  ? `Read ${targets[0]} ${reads} times`
                  : `Read ${targets.length} files (${reads} reads)`
              : tools.length === 1
                ? "Completed 1 read/search action"
                : `Completed ${tools.length} read/search actions`,
        detail: [targetAlreadyInTitle ? activityMore : activityDetail, failureText].filter(Boolean).join(" · "),
      };
    }
  return {
    title: zh
      ? running
        ? "正在验证"
        : allFailed
          ? "验证未通过"
          : "验证已完成"
      : running
        ? "Verifying"
        : allFailed
          ? "Verification failed"
          : "Verification completed",
    detail: [
      activityDetail,
      !running && !allFailed ? verificationActivityResult(tools.map(tool => tool.output || ""), language) : "",
      failureText,
    ].filter(Boolean).join(" · "),
  };
}

const ActionGroup = memo(function ActionGroup({
  tools: sourceTools,
  language,
  workspace,
  attachmentNames,
  openAttachment,
  kind,
  live,
  onExpandTool,
}: {
  tools: ToolEvent[];
  language: UiLanguage;
  workspace: string;
  attachmentNames: ReadonlyMap<string, string>;
  openAttachment: (item: AttachmentRef, page?: number) => Promise<void>;
  kind: "research" | "inspection" | "command" | "change" | "verification" | "background";
  live: boolean;
  onExpandTool?: (toolId: string) => void;
}) {
  const settledTools = sourceTools.map((tool) => settledToolForDisplay(tool, live)),
    tools = settledTools.filter((tool) => !isRecoveredBrowserConnectionFailure(tool, settledTools));
  const [open, setOpen] = useState(false),
    running = tools.some((tool) => tool.state === "running"),
    executing = tools.some((tool) => tool.state === "running"),
    recovered = recoveredEditGroup(tools),
    failures = tools.filter(
      (tool) =>
        tool.state === "error" &&
        !(recovered && isRefreshableEditFailure(tool)),
    ).length,
    allFailed = failures > 0 && failures === tools.length,
    copy = actionGroupCopy(tools, kind, language, workspace, attachmentNames),
    fanout = kind === "research" ? fanoutForDisplay(mergeFanouts(tools.flatMap((tool) => (tool.fanout ? [tool.fanout] : []))), running) : undefined,
    Icon =
      kind === "research" || kind === "inspection"
        ? Search
        : kind === "change"
          ? FilePenLine
          : SquareTerminal;
  return (
    <section
      class={`activity action-summary kind-${kind} ${running ? "active" : ""} ${executing ? "executing" : ""} ${allFailed ? "has-error" : ""} ${fanout?.running ? "has-fanout" : ""}`}
    >
      <button class="activity-head" aria-expanded={open} onClick={() => setOpen((value) => !value)}>
        <Icon />
        <span>
          <b>{executing ? <SwipeLayers text={copy.title} /> : copy.title}</b>
          {fanout ? (
            // A fan-out names its own progress: the counters and the clock are what tell a person
            // the work is still moving, and they are the reason this card exists at all.
            <small class="activity-live-detail fanout-summary">
              <FanoutSummary fanout={fanout} language={language} />
              {fanout.running && <span class="fanout-pulse" aria-hidden="true" />}
            </small>
          ) : (
            copy.detail && <small key={copy.detail} class={executing ? "activity-live-detail" : ""}>{copy.detail}</small>
          )}
        </span>
        {open ? <ChevronUp /> : <ChevronDown />}
      </button>
      <ToolMedia tools={tools} open={(item) => void openAttachment(item)} />
      {!open && fanout?.running && <FanoutLines fanout={fanout} language={language} />}
      {open && (
        <div class="activity-list">
          {fanout && <FanoutLines fanout={fanout} language={language} />}
          {tools.map((tool) => (
            // A line list already carries the question and what the line brought back, which is
            // the whole of what a fan-out's output holds: showing the same findings again under
            // the tool row is the card telling the person the same thing twice.
            fanout && tool.fanout ? null : (
              <Tool
                key={tool.id}
                tool={tool}
                attachmentNames={attachmentNames}
                recovered={recovered && isRefreshableEditFailure(tool)}
                onExpand={onExpandTool}
              />
            )
          ))}
        </div>
      )}
    </section>
  );
});
function renderMarkdownFragment(text: string) {
  return DOMPurify.sanitize(
    markdown.parse(normalizeMarkdown(text), {
      breaks: true,
      async: false,
    }) as string,
    { ALLOWED_URI_REGEXP: markdownAllowedUri },
  );
}
const Message = memo(function Message({
  text,
  workspace = "",
  streaming = false,
  openLocalPath,
}: {
  text: string;
  workspace?: string;
  streaming?: boolean;
  openLocalPath: (path: string) => void;
}) {
  const node = useRef<HTMLDivElement>(null);
  const streamTarget = useRef(text);
  const streamFrame = useRef(0);
  const lastStreamPaint = useRef(0);
  const [renderedText, setRenderedText] = useState(() => streaming ? "" : text);
  const mermaidUi = useRef(
    new Map<number, { visual: boolean; scrollTop: number; scrollLeft: number }>(),
  );
  streamTarget.current = text;
  useEffect(() => {
    if (!streaming) {
      if (streamFrame.current) cancelAnimationFrame(streamFrame.current);
      streamFrame.current = 0;
      lastStreamPaint.current = 0;
      if (renderedText !== text) setRenderedText(text);
      return;
    }
    if (renderedText === text) return;

    const step = (now: number) => {
      const target = streamTarget.current,
        minimumInterval = target.length > 48_000 ? 100 : target.length > 12_000 ? 50 : 32;
      if (now - lastStreamPaint.current < minimumInterval) {
        streamFrame.current = requestAnimationFrame(step);
        return;
      }
      lastStreamPaint.current = now;
      streamFrame.current = 0;
      setRenderedText((current) => {
        const next = nextStreamingText(current, target);
        if (next !== target && !streamFrame.current)
          streamFrame.current = requestAnimationFrame(step);
        return next;
      });
    };
    if (!streamFrame.current) streamFrame.current = requestAnimationFrame(step);
  }, [text, streaming, renderedText]);
  useEffect(() => () => {
    if (streamFrame.current) cancelAnimationFrame(streamFrame.current);
  }, []);
  const renderedHtml = useMemo(() => renderMarkdownFragment(renderedText), [renderedText]);
  useLayoutEffect(() => {
    // Parsing and sanitizing stays live while tokens arrive. DOM-heavy code,
    // math, and diagram enhancement waits until the message settles.
    if (streaming) return;
    let live = true;
    const cleanups: (() => void)[] = [];
    const root = node.current;
    const bindLocalPath = (element: HTMLElement, path: string) => {
      element.classList.add('local-path-link');
      element.title = 'Open local file or folder';
      if (element.tagName === 'CODE') {
        element.role = 'button';
        element.tabIndex = 0;
      }
      const open = (event: Event) => {
        event.preventDefault();
        event.stopPropagation();
        openLocalPath(path);
      };
      const key = (event: KeyboardEvent) => {
        if (event.key === 'Enter' || event.key === ' ') open(event);
      };
      element.addEventListener('click', open);
      element.addEventListener('keydown', key);
      cleanups.push(() => {
        element.removeEventListener('click', open);
        element.removeEventListener('keydown', key);
      });
    };
    root?.querySelectorAll<HTMLElement>('a').forEach((anchor) => {
      const path = markdownLocalPathCandidate(anchor.getAttribute('href') || '', workspace);
      if (path) {
        if (localPathCandidate(anchor.textContent || '')) anchor.textContent = localPathDisplayName(path);
        bindLocalPath(anchor, path);
      }
    });
    root?.querySelectorAll<HTMLElement>('code:not(pre code)').forEach((code) => {
      const path = localPathCandidate(code.textContent || '');
      if (path) bindLocalPath(code, path);
    });
    const mathNodes = [...(node.current?.querySelectorAll<HTMLElement>(".math-source[data-katex]") || [])];
    if (mathNodes.length) void import("katex")
      .then(({ default: katex }) => {
        if (!live) return;
        for (const element of mathNodes) {
          const source = decodeURIComponent(element.dataset.katex || "");
          katex.render(source, element, {
            displayMode: element.dataset.display === "true",
            throwOnError: false,
            strict: "ignore",
          });
        }
      })
      .catch(() => {});
    const completedMermaidBlocks = completedMermaidBlockCount(renderedText);
    let mermaidBlockIndex = 0;
    node.current?.querySelectorAll("pre").forEach((pre, index) => {
      if (pre.parentElement?.classList.contains("code-shell")) return;
      const code = pre.querySelector("code"),
        source = code?.textContent || "",
        lang =
          [...(code?.classList || [])]
            .find((x) => x.startsWith("language-"))
            ?.slice(9) || "text";
      const localPath = lang !== "mermaid" ? localPathCandidate(source) : "";
      if (localPath) {
        const link = document.createElement("button");
        link.type = "button";
        link.className = "local-file-link";
        link.textContent = localPathDisplayName(localPath);
        bindLocalPath(link, localPath);
        pre.replaceWith(link);
        return;
      }
      const
        shell = document.createElement("div"),
        head = document.createElement("div"),
        label = document.createElement("span"),
        copy = document.createElement("button");
      shell.className = `code-shell${lang === "mermaid" ? " mermaid-shell" : ""}`;
      head.className = "code-head";
      label.textContent = lang;
      copy.textContent = "Copy";
      copy.onclick = async () => {
        await navigator.clipboard.writeText(source);
        copy.textContent = "Copied";
        setTimeout(() => (copy.textContent = "Copy"), 1200);
      };
      head.append(label);
      pre.before(shell);
      if (lang !== "mermaid") {
        head.append(copy);
        shell.append(head, pre);
        return;
      }
      const blockIndex = mermaidBlockIndex;
      const blockComplete = blockIndex < completedMermaidBlocks;
      mermaidBlockIndex += 1;
      const diagram = document.createElement("div"),
        stage = document.createElement("div"),
        diagramButton = document.createElement("button"),
        codeButton = document.createElement("button"),
        expandButton = document.createElement("button");
      diagram.className = "mermaid-view";
      stage.className = "mermaid-stage";
      diagramButton.textContent = "Diagram";
      codeButton.textContent = "Code";
      const ui = mermaidUi.current.get(blockIndex) || {
        visual: true,
        scrollTop: 0,
        scrollLeft: 0,
      };
      const show = (visual: boolean) => {
        ui.visual = visual;
        mermaidUi.current.set(blockIndex, ui);
        shell.classList.toggle("show-code", !visual);
        diagramButton.classList.toggle("active", visual);
        codeButton.classList.toggle("active", !visual);
      };
      let rendered = "",
        modal: HTMLDivElement | null = null,
        previousFocus: HTMLElement | null = null;
      const closeModal = () => {
        if (!modal) return;
        modal.remove();
        modal = null;
        if (!document.querySelector(".diagram-modal"))
          document.body.classList.remove("diagram-open");
        previousFocus?.focus({ preventScroll: true });
        previousFocus = null;
      };
      const openModal = () => {
        closeModal();
        previousFocus = document.activeElement as HTMLElement;
        const overlay = document.createElement("div"),
          dialog = document.createElement("div"),
          modalHead = document.createElement("div"),
          actions = document.createElement("div"),
          visualButton = document.createElement("button"),
          sourceButton = document.createElement("button"),
          modalCopy = document.createElement("button"),
          zoomControls = document.createElement("div"),
          zoomOut = document.createElement("button"),
          zoomReset = document.createElement("button"),
          zoomIn = document.createElement("button"),
          close = document.createElement("button"),
          canvas = document.createElement("div"),
          modalStage = document.createElement("div"),
          sourceView = document.createElement("pre"),
          sourceCode = document.createElement("code");
        modal = overlay;
        overlay.className = "diagram-modal";
        dialog.className = "diagram-dialog";
        dialog.role = "dialog";
        dialog.ariaModal = "true";
        dialog.ariaLabel = "Diagram viewer";
        modalHead.className = "diagram-modal-head";
        actions.className = "diagram-modal-actions";
        canvas.className = "diagram-modal-canvas";
        modalStage.className = "diagram-modal-stage";
        sourceView.className = "diagram-modal-code";
        zoomControls.className = "diagram-zoom-controls";
        visualButton.textContent = "Diagram";
        sourceButton.textContent = "Code";
        modalCopy.textContent = "Copy";
        zoomOut.textContent = "−";
        zoomOut.ariaLabel = "Zoom out";
        zoomIn.textContent = "+";
        zoomIn.ariaLabel = "Zoom in";
        zoomReset.textContent = "Fit";
        zoomReset.ariaLabel = "Fit diagram to view";
        close.className = "diagram-modal-close";
        close.innerHTML =
          '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m4 4 12 12M16 4 4 16"/></svg>';
        close.ariaLabel = "Close diagram";
        sourceCode.textContent = source;
        sourceView.append(sourceCode);
        modalStage.innerHTML =
          rendered || '<span class="mermaid-pending">Drawing diagram…</span>';
        const display = (visual: boolean) => {
          overlay.classList.toggle("show-code", !visual);
          visualButton.classList.toggle("active", visual);
          sourceButton.classList.toggle("active", !visual);
        };
        let zoom = 1;
        const diagramSvg = () => modalStage.querySelector<SVGSVGElement>("svg");
        const svgSize = () => {
          const svg = diagramSvg();
          if (!svg) return null;
          const viewBox = svg.viewBox.baseVal;
          const width = viewBox.width || Number(svg.getAttribute("width")) || 1;
          const height = viewBox.height || Number(svg.getAttribute("height")) || 1;
          return { svg, width, height };
        };
        const updateZoomControls = () => {
          zoomReset.textContent = `${Math.round(zoom * 100)}%`;
          zoomOut.disabled = zoom <= 0.2;
          zoomIn.disabled = zoom >= 3;
        };
        const center = () =>
          requestAnimationFrame(() => {
            canvas.scrollLeft = Math.max(
              0,
              (canvas.scrollWidth - canvas.clientWidth) / 2,
            );
            canvas.scrollTop = Math.max(
              0,
              (canvas.scrollHeight - canvas.clientHeight) / 2,
            );
          });
        const setZoom = (next: number, recenter = false) => {
          const size = svgSize();
          if (!size) return;
          const oldWidth = Math.max(canvas.scrollWidth, 1);
          const oldHeight = Math.max(canvas.scrollHeight, 1);
          const centerX = (canvas.scrollLeft + canvas.clientWidth / 2) / oldWidth;
          const centerY = (canvas.scrollTop + canvas.clientHeight / 2) / oldHeight;
          zoom = Math.max(0.2, Math.min(3, next));
          size.svg.style.width = `${size.width * zoom}px`;
          size.svg.style.height = `${size.height * zoom}px`;
          updateZoomControls();
          if (recenter) {
            center();
            return;
          }
          requestAnimationFrame(() => {
            canvas.scrollLeft = Math.max(0, centerX * canvas.scrollWidth - canvas.clientWidth / 2);
            canvas.scrollTop = Math.max(0, centerY * canvas.scrollHeight - canvas.clientHeight / 2);
          });
        };
        const fit = () => requestAnimationFrame(() => {
          const size = svgSize();
          if (!size) return;
          const availableWidth = Math.max(1, canvas.clientWidth - 80);
          const availableHeight = Math.max(1, canvas.clientHeight - 80);
          setZoom(Math.min(1, availableWidth / size.width, availableHeight / size.height), true);
        });
        let startX = 0,
          startY = 0,
          scrollX = 0,
          scrollY = 0;
        canvas.onpointerdown = (event) => {
          if (event.button) return;
          startX = event.clientX;
          startY = event.clientY;
          scrollX = canvas.scrollLeft;
          scrollY = canvas.scrollTop;
          canvas.classList.add("dragging");
          canvas.setPointerCapture(event.pointerId);
        };
        canvas.onpointermove = (event) => {
          if (!canvas.classList.contains("dragging")) return;
          canvas.scrollLeft = scrollX - event.clientX + startX;
          canvas.scrollTop = scrollY - event.clientY + startY;
        };
        canvas.onpointerup = canvas.onpointercancel = (event) => {
          canvas.classList.remove("dragging");
          if (canvas.hasPointerCapture(event.pointerId))
            canvas.releasePointerCapture(event.pointerId);
        };
        canvas.onwheel = (event) => {
          if (!event.ctrlKey && !event.metaKey) return;
          event.preventDefault();
          setZoom(zoom * (event.deltaY > 0 ? 0.9 : 1.1));
        };
        visualButton.onclick = () => {
          display(true);
          fit();
        };
        sourceButton.onclick = () => display(false);
        modalCopy.onclick = copy.onclick;
        zoomOut.onclick = () => setZoom(zoom / 1.2);
        zoomIn.onclick = () => setZoom(zoom * 1.2);
        zoomReset.onclick = fit;
        close.onclick = closeModal;
        overlay.onclick = (event) => {
          if (event.target === overlay) closeModal();
        };
        zoomControls.append(zoomOut, zoomReset, zoomIn);
        actions.append(zoomControls, visualButton, sourceButton, modalCopy, close);
        modalHead.append(actions);
        canvas.append(modalStage);
        dialog.append(modalHead, canvas, sourceView);
        overlay.append(dialog);
        document.body.append(overlay);
        document.body.classList.add("diagram-open");
        const currentTheme =
          document.documentElement.dataset.theme === "light" ? "light" : "dark";
        const currentAccent =
          (document.documentElement.dataset.accent || "blue") as Settings["accent"];
        syncMermaidTheme(currentTheme, currentAccent);
        display(true);
        fit();
        close.focus({ preventScroll: true });
      };
      const escape = (event: KeyboardEvent) => {
        if (event.key === "Escape" && modal) closeModal();
      };
      addEventListener("keydown", escape);
      cleanups.push(() => {
        removeEventListener("keydown", escape);
        closeModal();
      });
      diagramButton.onclick = () => show(true);
      codeButton.onclick = () => show(false);
      expandButton.className = "diagram-expand";
      expandButton.innerHTML = fullscreenIcon;
      expandButton.ariaLabel = "Open diagram in a large view";
      expandButton.title = "Open diagram";
      expandButton.onclick = openModal;
      head.append(diagramButton, codeButton, copy);
      diagram.append(stage, expandButton);
      shell.append(head, diagram, pre);
      show(ui.visual);
      pre.scrollTop = ui.scrollTop;
      pre.scrollLeft = ui.scrollLeft;
      const rememberCodeScroll = () => {
        ui.scrollTop = pre.scrollTop;
        ui.scrollLeft = pre.scrollLeft;
        mermaidUi.current.set(blockIndex, ui);
      };
      pre.addEventListener("scroll", rememberCodeScroll, { passive: true });
      cleanups.push(() => pre.removeEventListener("scroll", rememberCodeScroll));
      if (streaming && !blockComplete) {
        stage.innerHTML =
          '<span class="mermaid-pending">Drawing diagram…</span>';
        return;
      }
      const insertDiagram = (svg: string) => {
        rendered = svg;
        stage.innerHTML = rendered;
        const modalStage = modal?.querySelector(".diagram-modal-stage");
        if (modalStage) modalStage.innerHTML = rendered;
        const currentTheme =
          document.documentElement.dataset.theme === "light" ? "light" : "dark";
        const currentAccent =
          (document.documentElement.dataset.accent || "blue") as Settings["accent"];
        syncMermaidTheme(currentTheme, currentAccent);
      };
      const cached = cachedMermaidRender(source);
      if (cached.svg) insertDiagram(cached.svg);
      else {
        stage.innerHTML =
          '<span class="mermaid-pending">Drawing diagram…</span>';
      }
      cached.promise
        .then((svg) => {
          if (!live) return;
          insertDiagram(svg);
        })
        .catch(() => {
          if (!live) return;
          show(false);
          stage.innerHTML =
            '<span class="mermaid-error">Unable to draw this diagram</span>';
        });
    });
    return () => {
      live = false;
      cleanups.forEach((cleanup) => cleanup());
    };
  }, [renderedText, streaming, workspace, openLocalPath]);
  return <div
    ref={node}
    class="copy"
    onClick={(event) => {
      const anchor = (event.target as HTMLElement).closest('a');
      if (!anchor) return;
      const path = markdownLocalPathCandidate(anchor.getAttribute('href') || '', workspace);
      if (!path) return;
      event.preventDefault();
      event.stopPropagation();
      openLocalPath(path);
    }}
    dangerouslySetInnerHTML={{ __html: renderedHtml }}
  />;
});

async function renderMermaid(source: string) {
  const light = document.documentElement.dataset.theme === "light",
    accent = accentColor(document.documentElement.dataset.accent);
  const normalized = normalizeMermaid(source);
  const palette = {
    bg: light ? "#ffffff" : "#111111",
    fg: light ? "#1e1e1e" : "#ececec",
    line: light ? "#1e1e1e" : "#ececec",
    accent,
    muted: light ? "#8d8d8d" : "#9f9f9f",
    surface: "transparent",
    border: light ? "#bbbbbb" : "#7a7a7a",
  };
  const { renderExcalidrawFlow } = await (excalidrawMermaidClient ||=
    import("./mermaid/excalidraw-flow"));
  const excalidraw = await renderExcalidrawFlow(normalized, palette);
  if (excalidraw) return excalidraw;
  const { default: render } = await (mermaidClient ||=
    import("./mermaid/svg.js"));
  return render(normalized, palette);
}
function normalizeMermaid(source: string) {
  return source.replace(/^\s*(?:style|classDef)\s+.+$/gim, "").trim();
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

function normalizeMarkdown(text: string) {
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

function localPathCandidate(value: string) {
  const candidate = value.trim();
  if (!candidate || candidate.includes('\n')) return '';
  if (/^file:\/\/\//i.test(candidate) || /^\/(?!\/)/.test(candidate) || /^[A-Za-z]:[\\/]/.test(candidate)) return candidate;
  return '';
}
function markdownLocalPathCandidate(value: string, workspace: string) {
  const absolute = localPathCandidate(value);
  if (absolute) return absolute;
  let candidate = value.trim();
  if (!workspace || !candidate || candidate.includes('\n') || /^(?:[a-z][a-z0-9+.-]*:|#|\?|\/\/)/i.test(candidate)) return '';
  try { candidate = decodeURIComponent(candidate); } catch {}
  candidate = candidate.replace(/[?#].*$/, '').replace(/:\d+(?::\d+)?$/, '').replace(/\\/g, '/');
  if (!candidate) return '';
  const relative: string[] = [];
  for (const part of candidate.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') {
      if (!relative.length) return '';
      relative.pop();
    } else relative.push(part);
  }
  if (!relative.length) return '';
  return `${workspace.replace(/[\\/]+$/, '')}/${relative.join('/')}`;
}
function localPathDisplayName(value: string) {
  let candidate = value.trim().replace(/^file:\/\//i, '');
  try { candidate = decodeURIComponent(candidate); } catch {}
  candidate = candidate.replace(/:\d+(?::\d+)?$/, '').replace(/[\\/]+$/, '');
  return candidate.split(/[\\/]/).pop() || candidate;
}
const ToolGroup = memo(function ToolGroup({ tools: sourceTools, attachmentNames, openAttachment, live }: { tools: ToolEvent[]; attachmentNames: ReadonlyMap<string, string>; openAttachment: (item: AttachmentRef, page?: number) => Promise<void>; live: boolean }) {
  const tools = sourceTools.map((tool) => settledToolForDisplay(tool, live));
  const active = tools.some((x) => x.state === "running"),
    executing = tools.some((x) => x.state === "running"),
    kinds = [
      ...new Set(
        tools.map((x) => {
          const product = productToolPresentation(x);
          return product?.kind === "github"
            ? "used GitHub"
            : product?.kind === "figma"
              ? "read Figma"
            : product?.kind === "gmail"
              ? "used Gmail"
            : product?.kind === "render"
              ? "used Render"
            : product?.kind === "cloudflare"
              ? "used Cloudflare"
            : product?.kind === "sites"
              ? "published a site"
            : product?.kind === "godot"
              ? "used Godot"
            : product?.kind === "desktop"
              ? "used this computer"
            : product?.kind === "browser"
              ? "used Chrome"
            : product?.kind === "skill"
              ? "managed Skills"
            : product?.kind === "schedule"
              ? "managed scheduled tasks"
            : product?.kind === "background"
              ? "managed background processes"
            : isShellTool(x)
            ? "ran commands"
            : x.name === "web_search"
              ? "searched web"
            : x.name === "web_read"
                ? "read web"
                : x.name === "mcp_list" || x.name === "mcp_call"
                  ? "used MCP"
                : x.name === "read" || x.name === "read_pdf" || x.name === "attachment_list" || x.name === "attachment_read" || x.name === "attachment_view" || x.name === "list" || x.name === "search"
                  ? "read files"
                  : "edited files";
        }),
      ),
    ],
    [open, setOpen] = useState(active);
  useEffect(() => setOpen(active), [active]);
  return (
    <section class={`activity ${active ? "active" : ""} ${executing ? "executing" : ""}`}>
      <button class="activity-head" onClick={() => setOpen(!open)}>
        <FilePenLine />
        <span>
          <b>{executing ? <SwipeLayers text="Working" /> : sentence(kinds.join(", "))}</b>
        </span>
        {open ? <ChevronUp /> : <ChevronDown />}
      </button>
      <ToolMedia tools={tools} open={(item) => void openAttachment(item)} />
      {open && (
        <div class="activity-list">
          {tools.map((tool) => (
            <Tool key={tool.id} tool={tool} attachmentNames={attachmentNames} />
          ))}
        </div>
      )}
    </section>
  );
});
const Tool = memo(function Tool({
  tool,
  attachmentNames,
  recovered = false,
  onExpand,
}: {
  tool: ToolEvent;
  attachmentNames: ReadonlyMap<string, string>;
  recovered?: boolean;
  /** Asked for the whole record the first time the row is opened, where a caller has one. */
  onExpand?: (toolId: string) => void;
}) {
  const [open, setOpen] = useState(false),
    toggleOpen = () => {
      const next = !open;
      setOpen(next);
      if (next) onExpand?.(tool.id);
    },
    rawDetail = toolDetail(tool, attachmentNames),
    detail = recovered
      ? { title: "Source changed", detail: rawDetail.detail }
      : rawDetail,
    change = toolDiff(tool),
    presentation = productToolPresentation(tool),
    Icon =
      presentation?.kind === "github"
        ? GitBranch
        : presentation?.kind === "figma"
          ? Palette
        : presentation?.kind === "gmail"
          ? Mail
        : presentation?.kind === "render"
          ? Server
        : presentation?.kind === "cloudflare"
          ? Cloud
        : presentation?.kind === "sites"
          ? Globe
        : presentation?.kind === "godot"
          ? Gamepad2
        : presentation?.kind === "desktop"
          ? MonitorDot
        : presentation?.kind === "browser"
          ? Monitor
        : presentation?.kind === "skill"
          ? Puzzle
        : presentation?.kind === "schedule"
          ? Clock
        : presentation?.kind === "background"
          ? SquareTerminal
      : isShellTool(tool)
        ? SquareTerminal
        : tool.name === "read_pdf"
          ? FileText
        : tool.name === "attachment_view"
          ? FileImage
        : tool.name === "attachment_list" || tool.name === "attachment_read"
          ? Paperclip
        : tool.name === "web_search"
          ? Search
          : tool.name === "mcp_list" || tool.name === "mcp_call"
            ? Cable
          : tool.name === "attachment_save" || tool.name === "write" || tool.name === "edit" || tool.name === "edit_lines" || tool.name === "replace_all"
            ? FilePenLine
            : Files;
  return (
    <div class={`tool-row ${recovered ? "state-done" : `state-${tool.state}`}`} data-tool-id={tool.id}>
      <button class="tool-row-head" onClick={toggleOpen}>
        <Icon />
        <span>
          <b>{tool.state === "running" ? <SwipeLayers text={detail.title} /> : detail.title}</b>
          <small>{detail.detail}</small>
        </span>
        <em>
          {recovered
            ? "Refreshed"
            : tool.state === "running"
                ? "Running"
                : tool.state === "error"
                  ? "Failed"
                  : ""}
        </em>
        {open ? <ChevronUp /> : <ChevronDown />}
      </button>
      {open && (
        <div class="tool-row-body">
          <div class="tool-kind">
            {change ? "Changes" : isShellTool(tool) ? "Shell" : "Output"}
          </div>
          {change ? (
            <InlineDiff text={change} />
          ) : (
            <pre>
              {isShellTool(tool)
                ? `$ ${detail.detail}${tool.output ? `\n\n${tool.output}` : ""}`
                : productToolOutputForDisplay(tool) || "No output"}
            </pre>
          )}
          <div
            class={`tool-result ${recovered ? "state-done" : `state-${tool.state}`}`}
          >
            {recovered
              ? "✓ Current source loaded"
              : tool.state === "error"
                ? "Failed"
                : tool.state === "running"
                  ? "Running"
                  : "✓ Success"}
          </div>
        </div>
      )}
    </div>
  );
});
function InlineDiff({ text }: { text: string }) {
  return (
    <div class="inline-diff">
      {text.split("\n").map((line, i) => {
        const meta =
            line.startsWith("diff ") ||
            line.startsWith("index ") ||
            line.startsWith("---") ||
            line.startsWith("+++") ||
            line.startsWith("==="),
          kind = meta
            ? "meta"
            : line.startsWith("@@")
              ? "hunk"
              : line.startsWith("+")
                ? "add"
                : line.startsWith("-")
                  ? "del"
                  : "context";
        return (
          <div key={i} class={kind}>
            <span>{meta || line.startsWith("@@") ? " " : line[0] || " "}</span>
            <code>{meta || line.startsWith("@@") ? line : line.slice(1)}</code>
          </div>
        );
      })}
    </div>
  );
}
function toolDiff(tool: ToolEvent) {
  if (tool.diff) return tool.diff;
  if (tool.name !== "edit" || tool.state === "error") return "";
  try {
    const input = JSON.parse(tool.input),
      old = typeof input.old === "string" ? input.old : "",
      next = typeof input.next === "string" ? input.next : "";
    if (!old || old === next) return "";
    return `@@ proposed change @@\n-${old.replace(/\n/g, "\n-")}\n+${next.replace(/\n/g, "\n+")}`;
  } catch {
    return "";
  }
}
function toolDetail(tool: ToolEvent, attachmentNames?: ReadonlyMap<string, string>) {
  const product = productToolPresentation(tool);
  if (product) return { title: product.title, detail: product.detail };
  let input: any = {};
  try {
    input = JSON.parse(tool.input);
  } catch {}
  if (tool.name === "research_fanout") {
    const questions: string[] = Array.isArray(input.questions) ? input.questions.map((question: unknown) => String(question).trim()).filter(Boolean) : [];
    return {
      title:
        tool.state === "error"
          ? "Parallel research failed"
          : tool.state === "running"
            ? "Researching several lines"
            : "Researched several lines at once",
      detail: questions.length > 1 ? `${questions[0]} +${questions.length - 1} more` : questions[0] || "independent lines of inquiry",
    };
  }
  const value = String(
    tool.name === "search" || tool.name === "web_search"
      ? input.query
      : tool.name === "web_read"
        ? input.url
        : tool.name === "attachment_list"
          ? "uploaded files"
          : tool.name === "attachment_read" || tool.name === "attachment_view"
            ? attachmentToolName(tool, input.attachment_id || "attachment", attachmentNames)
        : tool.name === "mcp_list"
          ? input.server || "configured MCP servers"
          : tool.name === "mcp_call"
            ? `${input.server || "MCP"}/${input.name || "tool"}`
        : tool.name === "plugin_tool_search"
          ? ""
        : isShellTool(tool)
          ? shellCommand(tool)
          : input.path || ".",
  );
  return tool.name === "write" || tool.name === "attachment_save"
    ? {
        title:
      tool.state === "error"
            ? "Write failed"
            : tool.state === "running"
              ? "Writing"
              : "Wrote",
        detail: value,
      }
    : tool.name === "edit" || tool.name === "edit_lines" || tool.name === "replace_all"
      ? {
          title:
            tool.state === "error"
              ? "Edit failed"
              : tool.state === "running"
                ? "Editing"
                : "Edited",
          detail: value,
        }
      : tool.name === "read"
        ? { title: "Read", detail: value }
        : tool.name === "read_pdf"
          ? { title: "Read PDF", detail: value }
        : tool.name === "attachment_list"
          ? { title: "Listed attachments", detail: value }
        : tool.name === "attachment_read"
          ? { title: "Read attachment", detail: value }
        : tool.name === "attachment_view"
          ? { title: "Viewed attachment", detail: value }
        : tool.name === "search"
          ? { title: "Searched", detail: value }
          : tool.name === "web_search"
            ? { title: "Searched web", detail: value }
            : tool.name === "web_read"
              ? { title: "Read web", detail: value }
              : tool.name === "mcp_list"
                ? { title: "Discovered MCP", detail: value }
              : tool.name === "mcp_call"
                  ? { title: tool.state === "error" ? "MCP call failed" : "Called MCP", detail: value }
              : tool.name === "list"
                ? { title: "Listed", detail: value }
                : isShellTool(tool)
                  ? { title: "Ran", detail: value }
                  : { title: sentence(tool.name), detail: value };
}
function LegacySettingsPage({
  value,
  models,
  update,
  close,
  exportTask,
  importTask,
}: {
  value: Settings;
  models: string[];
  update: (fn: (x: Settings) => Settings) => void;
  close: () => void;
  exportTask: () => void;
  importTask: () => void;
}) {
  const [tab, setTab] = useState<"providers" | "model" | "agent">("providers"),
    active =
      value.providers.find((x) => x.id === value.providerId) ||
      value.providers[0],
    field = (key: keyof Settings, next: any) =>
      update((x) => ({ ...x, [key]: next })),
    select = (provider: Provider) =>
      update((x) => ({
        ...x,
        providerId: provider.id,
        endpoint: provider.endpoint,
        apiKey: provider.apiKey,
        contextWindow: provider.contextWindow,
      })),
    edit = (
      key: "name" | "endpoint" | "apiKey" | "contextWindow",
      next: string | number,
    ) =>
      update((x) => ({
        ...x,
        ...(key === "name" ? {} : { [key]: next }),
        providers: x.providers.map((p) =>
          p.id === active.id ? { ...p, [key]: next } : p,
        ),
      })),
    add = () => {
      const provider: Provider = {
        id: uid(),
        name: "New provider",
        kind: "custom",
        endpoint: "http://127.0.0.1:8000/v1",
        apiKey: "",
        contextWindow: 32768,
      };
      update((x) => ({
        ...x,
        providers: [...x.providers, provider],
        providerId: provider.id,
        endpoint: provider.endpoint,
        apiKey: "",
        contextWindow: provider.contextWindow,
      }));
    },
    remove = () =>
      update((x) => {
        const providers = x.providers.filter((p) => p.id !== active.id),
          provider = providers[0];
        return {
          ...x,
          providers,
          providerId: provider.id,
          endpoint: provider.endpoint,
          apiKey: provider.apiKey,
          contextWindow: provider.contextWindow,
        };
      });
  return (
    <div class="settings-page">
      <header class="settings-title">
        <button class="back" onClick={close}>
          <ArrowLeft />
        </button>
        <div>
          <h1>Settings</h1>
          <p>Configure providers, models, and the agent runtime.</p>
        </div>
      </header>
      <div class="settings-layout">
        <nav>
          <button
            class={tab === "providers" ? "active" : ""}
            onClick={() => setTab("providers")}
          >
            <Server />
            Providers
          </button>
          <button
            class={tab === "model" ? "active" : ""}
            onClick={() => setTab("model")}
          >
            <Cpu />
            Model & context
          </button>
          <button
            class={tab === "agent" ? "active" : ""}
            onClick={() => setTab("agent")}
          >
            <SlidersHorizontal />
            Agent
          </button>
        </nav>
        <div class="settings-content">
          {tab === "providers" && (
            <section>
              <div class="section-head">
                <div>
                  <h2>Providers</h2>
                  <p>Any OpenAI-compatible local or remote endpoint.</p>
                </div>
                <button class="add-provider" onClick={add}>
                  <Plus />
                  Add provider
                </button>
              </div>
              <div class="provider-layout">
                <div class="provider-list">
                  {value.providers.map((provider) => (
                    <button
                      class={provider.id === active.id ? "active" : ""}
                      onClick={() => select(provider)}
                    >
                      <span class={`provider-icon ${provider.kind}`}>
                        <Server />
                      </span>
                      <span>
                        <b>{provider.name}</b>
                        <small>{provider.kind}</small>
                      </span>
                      {provider.id === active.id && <Check />}
                    </button>
                  ))}
                </div>
                <div class="provider-editor">
                  <div class="connection">
                    <b>{models.length} models</b>
                    {value.providers.length > 1 && (
                      <button
                        class="remove-provider"
                        title="Remove provider"
                        onClick={remove}
                      >
                        <Trash2 />
                      </button>
                    )}
                  </div>
                  <label>
                    Name
                    <input
                      value={active.name}
                      onInput={(e) => edit("name", e.currentTarget.value)}
                    />
                  </label>
                  <label>
                    Base URL
                    <input
                      value={active.endpoint}
                      onInput={(e) => edit("endpoint", e.currentTarget.value)}
                    />
                  </label>
                  <label>
                    API key <span>optional</span>
                    <div class="key-input">
                      <KeyRound />
                      <input
                        type="password"
                        value={active.apiKey}
                        placeholder="Not required for most local servers"
                        onInput={(e) => edit("apiKey", e.currentTarget.value)}
                      />
                    </div>
                  </label>
                  <label>
                    Context window
                    <input
                      type="number"
                      min="4096"
                      step="4096"
                      value={active.contextWindow}
                      onInput={(e) =>
                        edit(
                          "contextWindow",
                          Math.max(4096, +e.currentTarget.value),
                        )
                      }
                    />
                    <small>
                      Use the limit configured by this provider/model
                      deployment.
                    </small>
                  </label>
                  <p class="help">
                    Shun calls <code>/models</code> and{" "}
                    <code>/chat/completions</code> on this base URL.
                  </p>
                </div>
              </div>
            </section>
          )}
          {tab === "model" && (
            <section>
              <div class="section-head">
                <div>
                  <h2>Model & context</h2>
                  <p>Defaults tuned for capable local models.</p>
                </div>
              </div>
              <div class="form-grid">
                <label class="wide">
                  Model
                  <input
                    list="model-list"
                    value={value.model}
                    onInput={(e) => field("model", e.currentTarget.value)}
                  />
                  <datalist id="model-list">
                    {models.map((x) => (
                      <option value={x} />
                    ))}
                  </datalist>
                  <small>
                    {models.length
                      ? "Select a detected model or type an exact model id."
                      : "Start the provider to discover models."}
                  </small>
                </label>
                <label>
                  Temperature
                  <input
                    type="number"
                    min="0"
                    max="2"
                    step=".1"
                    value={value.temperature}
                    onInput={(e) =>
                      field("temperature", +e.currentTarget.value)
                    }
                  />
                </label>
                <label>
                  Max output tokens
                  <input
                    type="number"
                    min="512"
                    step="512"
                    value={value.maxTokens}
                    onInput={(e) => field("maxTokens", +e.currentTarget.value)}
                  />
                </label>
                <div class="toggle-row">
                  <span>
                    <b>Automatic context management</b>
                    <small>
                      Summarize older turns and tool results before context
                      overflow.
                    </small>
                  </span>
                  <span class="always-on"><Check />Always on</span>
                </div>
              </div>
              <div class="context-note">
                <Server />
                <div>
                  <b>{active.contextWindow.toLocaleString()} token context</b>
                  <p>
                    Configured with the active provider. Change it in Providers
                    when the deployment limit changes.
                  </p>
                </div>
              </div>
            </section>
          )}
          {tab === "agent" && (
            <section>
              <div class="section-head">
                <div>
                  <h2>Agent runtime</h2>
                  <p>Direct local tool execution.</p>
                </div>
              </div>
              <div class="context-note">
                <SquareTerminal />
                <div>
                  <b>Tools run automatically</b>
                  <p>Shun does not add per-command permission popups. A workspace sets the working directory but is not a filesystem boundary; standalone tasks use a private internal working directory. Absolute paths use your account permissions. Project-local configuration and extensions use a separate startup trust decision. Use an OS sandbox, container, or VM when stronger isolation is required.</p>
                </div>
              </div>
              <div class="context-note">
                <i class="runtime-dot" />
                <div>
                  <b>No task wall-clock limit</b>
                  <p>
                    Shun can keep working while the project advances. Individual
                    provider calls use an adaptive watchdog so one stalled
                    response cannot hang the task indefinitely.
                  </p>
                </div>
              </div>
              <div class="context-note">
                <FolderOpen />
                <div>
                  <b>Project instructions</b>
                  <p>
                    Shun automatically loads AGENTS.md, CLAUDE.md, and
                    .shun/SYSTEM.md from the workspace root.
                  </p>
                </div>
              </div>
              <div class="session-actions">
                <div>
                  <b>Task portability</b>
                  <p>
                    Move messages and tool history. Uploaded file binaries stay on this device.
                  </p>
                </div>
                <button onClick={importTask}>
                  <Upload />
                  Import
                </button>
                <button onClick={exportTask}>
                  <Download />
                  Export current
                </button>
              </div>
            </section>
          )}
        </div>
      </div>
    </div>
  );
}
function SettingsPage({
  value,
  models,
  update,
  close,
  exportTask,
  importTask,
  notify,
}: {
  value: Settings;
  models: string[];
  update: (fn: (x: Settings) => Settings) => void;
  close: () => void;
  exportTask: () => void;
  importTask: () => void;
  notify: (input: ToastInput) => void;
}) {
  const mainstreamProviderIds = ["openai", "anthropic", "google", "deepseek", "xai", "zai", "moonshotai", "openrouter"];
  const [tab, setTab] = useState<"providers" | "model" | "appearance" | "agent" | "publisher">("providers"),
    [addingProvider, setAddingProvider] = useState(false),
    [catalog, setCatalog] = useState<ProviderCatalog | null>(null),
    [catalogLoading, setCatalogLoading] = useState(false),
    [catalogRefreshing, setCatalogRefreshing] = useState(false),
    [setupCatalogId, setSetupCatalogId] = useState(""),
    [setupVariantId, setSetupVariantId] = useState(""),
    [setupSubmitting, setSetupSubmitting] = useState(false),
    [showAdvancedCloud, setShowAdvancedCloud] = useState(false),
    [showLocalEndpoint, setShowLocalEndpoint] = useState(false),
    [localDiscoveryFailed, setLocalDiscoveryFailed] = useState(false),
    [setupCustomApi, setSetupCustomApi] = useState<ProviderApi>("openai-completions"),
    [setupEndpoint, setSetupEndpoint] = useState(""),
    [setupApiKey, setSetupApiKey] = useState(""),
    [setupModel, setSetupModel] = useState(""),
    [addingDeployment, setAddingDeployment] = useState(false),
    [deploymentQuery, setDeploymentQuery] = useState(""),
    // A deployment row is identified by its model ID, so an emptied field must
    // not be committed: the row would disappear mid-rename. While a field is
    // being typed in, its text lives here and the ID only updates once it is
    // non-empty again.
    [modelIdDraft, setModelIdDraft] = useState<{ row: string; value: string } | null>(null),
    [deploymentTests, setDeploymentTests] = useState<Record<string, DeploymentTestState>>({}),
    active = value.providers.find((item) => item.id === value.providerId) || value.providers[0],
    activeModels = active ? normalizeProviderModels(active, value.contextWindow) : [],
    selectedModel = activeModels.find((item) => item.id === value.model) || activeModels[0],
    contextWindow = Math.max(1, selectedModel?.contextWindow || value.contextWindow),
    maxOutputTokens = Math.min(contextWindow, Math.max(0, selectedModel?.maxOutputTokens || value.maxTokens)),
    conversationBudget = Math.max(0, contextWindow - maxOutputTokens),
    outputShare = Math.min(100, Math.max(0, (maxOutputTokens / contextWindow) * 100)),
    zh = resolveUiLanguage(value.language) === "zh",
    t = (en: string, cn: string) => zh ? cn : en,
    publisherState = usePublisherIdentity(notify, t),
    publisher = publisherState.identity,
    publisherBusy = publisherState.busy,
    publisherEmail = publisherState.email,
    publisherCode = publisherState.code,
    publisherChallenge = publisherState.challenge,
    setPublisherEmail = publisherState.setEmail,
    setPublisherCode = publisherState.setCode,
    requestPublisherCode = publisherState.requestCode,
    verifyPublisherCode = publisherState.verifyCode,
    unbindPublisher = publisherState.unbind,
    field = (key: keyof Settings, next: any) => update((current) => ({ ...current, [key]: next }));

  useEffect(() => {
    if (tab !== "providers" || catalog || catalogLoading) return;
    setCatalogLoading(true);
    window.shun.providerCatalog()
      .then(async (next) => {
        setCatalog(next);
        if (next.source === "fallback") setCatalog(await window.shun.providerCatalog());
      })
      .catch(() => setCatalog(null))
      .finally(() => setCatalogLoading(false));
  }, [tab]);

  /**
   * The bundled catalog is cached for a day, so a released model does not reach
   * this page on its own. Refreshing re-reads models.dev, then existing
   * deployments absorb the new metadata and the deployment picker lists what
   * became available.
   */
  const refreshCatalog = async () => {
    if (catalogRefreshing) return;
    setCatalogRefreshing(true);
    try {
      if (active?.authMode === 'subscription') {
        const provider = await window.shun.subscriptionModels();
        update(current => mergeSubscriptionCatalog(current, provider));
        notify({ tone: 'success', title: t('Model catalog refreshed', '模型目录已刷新'), message: t(`${provider.models?.length || 0} subscription models`, `${provider.models?.length || 0} 个订阅模型`) });
        return;
      }
      const next = await window.shun.providerCatalog(true);
      setCatalog(next);
      const source = next.providers.find((provider) =>
        provider.id === active?.catalogId ||
        provider.variants?.some((variant) => variant.id === active?.catalogId) ||
        provider.endpoint === active?.endpoint ||
        provider.variants?.some((variant) => variant.endpoint === active?.endpoint));
      const known = source?.models.length || 0,
        available = (source?.models || []).filter((model) => !activeModels.some((configured) => configured.id === model.id)).length;
      notify({
        tone: "success",
        title: t("Model catalog refreshed", "模型目录已刷新"),
        message: [
          t(`${known} model${known === 1 ? "" : "s"} for ${source?.name || "this provider"}`, `${source?.name || "该 Provider"} 共 ${known} 个模型`),
          available ? t(`${available} not added yet`, `${available} 个尚未添加`) : t("Nothing new", "没有新增"),
        ].join(" · "),
      });
    } catch (error) {
      notify({
        tone: "error",
        title: t("Could not refresh models", "无法刷新模型目录"),
        message: `${error instanceof Error ? error.message : String(error)} · ${t("Shun kept the catalog it already had.", "Shun 保留了已有目录。")}`,
      });
    } finally {
      setCatalogRefreshing(false);
    }
  };

  const setupCatalogProvider = catalog?.providers.find((provider) => provider.id === setupCatalogId),
    setupLocalProvider = setupCatalogId.startsWith("local:") ? localProviderPresets.find((provider) => provider.id === setupCatalogId.slice(6)) : undefined,
    setupCatalogVariant = setupCatalogProvider?.variants?.find((variant) => variant.id === setupVariantId),
    setupRequiresEndpoint = Boolean(setupCatalogVariant?.requiresEndpoint || setupCatalogProvider?.requiresEndpoint),
    // A connection is ready once it is addressed and holds what this flow really
    // needs: a catalog provider needs its key and model, the local flow may
    // discover the model itself, and a custom endpoint names its own model.
    setupReady = Boolean(setupEndpoint.trim()
      && !setupSubmitting
      && (setupCatalogProvider
        ? setupModel.trim() && setupApiKey.trim()
        : setupLocalProvider
          ? (setupModel.trim() || !localDiscoveryFailed)
          : setupModel.trim())),
    simpleCloudProviders = mainstreamProviderIds.map((id) => catalog?.providers.find((provider) => provider.id === id)).filter((provider): provider is ProviderCatalogEntry => Boolean(provider)).slice(0, 8),
    advancedCloudProviders = catalog?.providers.filter((provider) => !simpleCloudProviders.some((item) => item.id === provider.id)) || [],
    activeCatalogProvider = active && catalog?.providers.find((provider) =>
      provider.id === active.catalogId ||
      provider.variants?.some((variant) => variant.id === active.catalogId) ||
      provider.endpoint === active.endpoint ||
      provider.variants?.some((variant) => variant.endpoint === active.endpoint)),
    configuredModelIds = new Set(activeModels.map((model) => model.id)),
    availableCatalogModels = activeCatalogProvider?.models.filter((model) => !configuredModelIds.has(model.id)) || [],
    normalizedDeploymentQuery = deploymentQuery.trim().toLowerCase(),
    // A search has to answer for the provider's whole catalog: a model that is
    // already deployed must still turn up, marked as added, or the picker looks
    // like it is missing models the provider actually serves.
    deploymentCandidates = normalizedDeploymentQuery
      ? (activeCatalogProvider?.models || []).filter((model) => providerModelMatches(model, normalizedDeploymentQuery)).slice(0, 50)
      : compactProviderModelMenu(availableCatalogModels, "", true, 8).primary;

  useEffect(() => {
    if (!catalog) return;
    update((current) => {
      let changed = false;
      const providers = current.providers.map((provider) => {
        if (provider.kind !== "cloud" || !provider.models?.length) return provider;
        const source = catalog.providers.find((candidate) =>
          candidate.id === provider.catalogId ||
          candidate.variants?.some((variant) => variant.id === provider.catalogId) ||
          candidate.endpoint === provider.endpoint ||
          candidate.variants?.some((variant) => variant.endpoint === provider.endpoint));
        if (!source) return provider;
        const metadata = new Map(source.models.map((model) => [model.id, model])),
          featured = new Set(source.featuredModels.map((model) => model.id)),
          nextModels = provider.models.map((configured) => {
            const fresh = metadata.get(configured.id);
            if (!fresh) return configured;
            const next = { ...configured, ...fresh, featured: featured.has(configured.id) || undefined, enabled: configured.enabled };
            if (JSON.stringify(next) !== JSON.stringify(configured)) changed = true;
            return next;
          });
        return changed ? { ...provider, models: nextModels } : provider;
      });
      if (!changed) return current;
      const selectedProvider = providers.find((provider) => provider.id === current.providerId) || providers[0],
        selectedModel = selectedProvider?.models?.find((model) => model.id === current.model);
      return {
        ...current,
        providers,
        contextWindow: selectedModel?.contextWindow || current.contextWindow,
        maxTokens: selectedModel?.maxOutputTokens || current.maxTokens,
      };
    });
  }, [catalog]);

  const resetProviderSetup = () => {
    setAddingProvider(false);
    setSetupCatalogId("");
    setSetupVariantId("");
    setSetupSubmitting(false);
    setShowAdvancedCloud(false);
    setShowLocalEndpoint(false);
    setLocalDiscoveryFailed(false);
    setSetupCustomApi("openai-completions");
    setSetupEndpoint("");
    setSetupApiKey("");
    setSetupModel("");
  };

  useEffect(() => {
    const closeProviderDialog = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (addingProvider) resetProviderSetup();
      else if (addingDeployment) { setAddingDeployment(false); setDeploymentQuery(""); }
      else close();
    };
    addEventListener("keydown", closeProviderDialog);
    return () => removeEventListener("keydown", closeProviderDialog);
  }, [addingProvider, addingDeployment]);

  const chooseCatalogProvider = (provider: ProviderCatalogEntry) => {
    const regionSuffix = zh ? "-cn" : "-global",
      variant = provider.variants?.find((item) => item.id === (zh && provider.id === "zai" ? "zhipu-cn" : `${provider.id}${regionSuffix}`)) || provider.variants?.[0];
    setSetupCatalogId(provider.id);
    setSetupVariantId(variant?.id || "");
    setSetupEndpoint(variant?.endpoint || provider.endpoint);
    setSetupModel(provider.featuredModels[0]?.id || "");
  };

  const chooseCatalogVariant = (variant: NonNullable<ProviderCatalogEntry["variants"]>[number]) => {
    setSetupVariantId(variant.id);
    setSetupEndpoint(variant.endpoint);
  };
  const chooseLocalProvider = (provider: typeof localProviderPresets[number]) => {
    setSetupCatalogId(`local:${provider.id}`);
    setSetupVariantId("");
    setSetupEndpoint(provider.endpoint);
    setSetupModel("");
    setShowLocalEndpoint(false);
    setLocalDiscoveryFailed(false);
  };

  const selectProvider = (provider: Provider) => {
    const list = normalizeProviderModels(provider, provider.contextWindow),
      model = list.find((item) => item.id === value.model) || list[0];
    resetProviderSetup();
    update((current) => ({
      ...current,
      providerId: provider.id,
      endpoint: provider.endpoint,
      apiKey: provider.apiKey,
      model: model?.id || current.model,
      contextWindow: model?.contextWindow || provider.contextWindow,
      maxTokens: model?.maxOutputTokens || current.maxTokens,
    }));
  };
  const editProvider = (key: "name" | "endpoint" | "apiKey", next: string) => {
    if (!active) return;
    update((current) => ({
      ...current,
      ...(key === "name" ? {} : { [key]: next }),
      providers: current.providers.map((provider) => provider.id === active.id ? { ...provider, [key]: next } : provider),
    }));
  };
  const finishProviderSetup = async () => {
    const catalogProvider = setupCatalogProvider, localProvider = setupLocalProvider,
      connection = normalizeProviderConnection({ endpoint: setupEndpoint, api: catalogProvider?.api || setupCustomApi }),
      endpoint = connection.endpoint;
    if (!endpoint || (catalogProvider && !setupApiKey.trim())) return;
    setSetupSubmitting(true);
    let discoveredModels: ProviderModel[] = [], modelId = setupModel.trim();
    // Ask any non-catalog endpoint what it advertises before falling back to a guess: the
    // numbers in /models are the server's own, and a local reasoning model given an 8192
    // output ceiling burns the whole budget thinking and returns an empty answer.
    const advertised = !catalogProvider
      ? await window.shun.modelsDetailed(endpoint, setupApiKey.trim(), connection.api).catch(() => [])
      : [];
    const advertisedFor = (id: string) => advertised.find((model) => model.id === id || id.endsWith(`/${model.id}`));
    // A single-model local server advertises one capability for the whole endpoint, so that
    // value still applies when the typed ID is not one the server happens to list.
    const agreedCapability = (key: "contextWindow" | "maxOutputTokens") => {
      const values = [...new Set(advertised.map((model) => model[key]).filter((value): value is number => typeof value === "number" && value > 0))];
      return values.length === 1 ? values[0] : undefined;
    };
    if (localProvider && !modelId) {
      if (!advertised.length) {
        setSetupSubmitting(false);
        setLocalDiscoveryFailed(true);
        setShowLocalEndpoint(true);
        notify({ tone: "error", title: t("No models found", "未发现模型"), message: t("Check that the local server is running, or enter its address and model ID.", "请确认本地服务已启动，或填写服务地址与模型 ID。") });
        return;
      }
      discoveredModels = advertised.slice(0, 4).map((model) => {
        const metadata = catalog?.providers.flatMap((provider) => provider.models).find((entry) => entry.id === model.id || entry.id.endsWith(`/${model.id}`));
        return metadata
          ? { ...metadata, id: model.id, featured: undefined }
          : { id: model.id, contextWindow: model.contextWindow || 32768, maxOutputTokens: model.maxOutputTokens || 8192 };
      });
      modelId = discoveredModels[0].id;
    }
    if (!modelId) { setSetupSubmitting(false); return; }
    let name = localizedName(setupCatalogVariant, zh) || localizedName(catalogProvider, zh) || localProvider?.name || t("Model provider", "模型 Provider");
    if (!catalogProvider && !localProvider) try {
      const host = new URL(endpoint).hostname;
      name = /^(?:127\.0\.0\.1|localhost)$/.test(host) ? t("Local model", "本地模型") : host;
    } catch {}
    const metadata = catalogProvider?.models.find((model) => model.id === modelId),
      advertisedModel = metadata ? undefined : advertisedFor(modelId),
      fallbackWindow = advertisedModel?.contextWindow || agreedCapability("contextWindow") || 32768,
      fallbackOutput = advertisedModel?.maxOutputTokens || agreedCapability("maxOutputTokens") || 8192,
      selected: ProviderModel = metadata
        ? { ...metadata }
        : { id: modelId, contextWindow: fallbackWindow, maxOutputTokens: Math.min(fallbackOutput, fallbackWindow) },
      configuredModels = catalogProvider ? catalogProvider.featuredModels.map((model) => ({ ...model })) : discoveredModels.length ? discoveredModels : [selected],
      provider: Provider = {
        id: uid(), name, kind: catalogProvider ? "cloud" : localProvider?.id || "custom", catalogId: setupCatalogVariant?.id || catalogProvider?.id, api: connection.api,
        endpoint, apiKey: setupApiKey.trim(), contextWindow: selected.contextWindow, models: configuredModels,
      };
    update((current) => ({ ...current, providers: [...current.providers, provider], providerId: provider.id, endpoint, apiKey: provider.apiKey, model: modelId, contextWindow: selected.contextWindow, maxTokens: selected.maxOutputTokens }));
    notify({ tone: "success", title: t("Provider added", "Provider 已添加"), message: name });
    resetProviderSetup();
  };
  const removeProvider = () => {
    if (!active) return;
    update((current) => {
    const nextProviders = current.providers.filter((provider) => provider.id !== active.id),
      provider = nextProviders[0];
    if (!provider) return { ...current, providers: [], providerId: "", endpoint: "", apiKey: "", model: "" };
    const model = normalizeProviderModels(provider, provider.contextWindow)[0];
    return { ...current, providers: nextProviders, providerId: provider.id, endpoint: provider.endpoint, apiKey: provider.apiKey, model: model?.id || "", contextWindow: model?.contextWindow || provider.contextWindow, maxTokens: model?.maxOutputTokens || current.maxTokens };
    });
  };
  const editModel = (id: string, key: keyof ProviderModel, next: string | number | boolean) => update((current) => {
    if (!active) return current;
    let selectedId = current.model;
    const nextProviders = current.providers.map((provider) => {
      if (provider.id !== active.id) return provider;
      const list = normalizeProviderModels(provider, current.contextWindow).map((model) => {
        if (model.id !== id) return model;
        if (key === "id" && current.model === id) selectedId = String(next);
        const edited = { ...model, [key]: next } as ProviderModel;
        if (key === "contextWindow") edited.maxOutputTokens = Math.min(edited.maxOutputTokens, Number(next));
        if (key === "maxOutputTokens") edited.maxOutputTokens = Math.min(model.contextWindow, Number(next));
        return edited;
      });
      return { ...provider, models: list };
    }),
      selected = normalizeProviderModels(nextProviders.find((provider) => provider.id === active.id)!, current.contextWindow).find((model) => model.id === selectedId);
    return { ...current, providers: nextProviders, model: selectedId, contextWindow: selected?.contextWindow || current.contextWindow, maxTokens: selected?.maxOutputTokens || current.maxTokens };
  });
  const chooseModel = (id: string) => {
    const model = activeModels.find((item) => item.id === id);
    if (model) update((current) => ({ ...current, model: id, contextWindow: model.contextWindow, maxTokens: model.maxOutputTokens }));
  };
  const addModel = () => {
    if (active?.kind === "cloud") {
      setDeploymentQuery("");
      setAddingDeployment(true);
      return;
    }
    update((current) => {
    if (!active) return current;
    const list = normalizeProviderModels(active, current.contextWindow),
      model = { id: `model-${list.length + 1}`, contextWindow: active.contextWindow || current.contextWindow, maxOutputTokens: current.maxTokens || 8192 };
    return { ...current, model: model.id, contextWindow: model.contextWindow, maxTokens: model.maxOutputTokens, providers: current.providers.map((provider) => provider.id === active.id ? { ...provider, models: [...list, model] } : provider) };
    });
  };
  const addCatalogDeployment = (model: ProviderModel) => {
    if (!active) return;
    update((current) => ({
      ...current,
      model: model.id,
      contextWindow: model.contextWindow,
      maxTokens: model.maxOutputTokens,
      providers: current.providers.map((provider) => provider.id === active.id
        ? { ...provider, models: [...normalizeProviderModels(provider, current.contextWindow), { ...model }] }
        : provider),
    }));
    setAddingDeployment(false);
    setDeploymentQuery("");
  };
  const removeModel = (id: string) => update((current) => {
    if (!active) return current;
    const list = normalizeProviderModels(active, current.contextWindow).filter((model) => model.id !== id),
      selected = current.model === id ? list[0] : list.find((model) => model.id === current.model);
    return { ...current, model: selected?.id || current.model, contextWindow: selected?.contextWindow || current.contextWindow, maxTokens: selected?.maxOutputTokens || current.maxTokens, providers: current.providers.map((provider) => provider.id === active.id ? { ...provider, models: list } : provider) };
  });
  const testDeployment = async (model: ProviderModel) => {
    if (!active) return;
    const key = `${active.id}:${model.id}`,
      startedAt = Date.now();
    setDeploymentTests((current) => ({ ...current, [key]: { status: "testing", message: t("Testing model…", "正在测试模型…") } }));
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const timeout = new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(Error(t("Connection test timed out after 18 seconds", "连接测试已在 18 秒后超时"))), 18_000);
      });
      const result = await Promise.race([(active.authMode === 'subscription' ? window.shun.subscriptionTest(model.id) : window.shun.testModel(active.endpoint, active.apiKey, model.id, active.api)), timeout]);
      setDeploymentTests((current) => ({ ...current, [key]: { status: result.ok ? "success" : "error", message: result.message, latencyMs: result.latencyMs } }));
      notify({
        tone: result.ok ? "success" : "error",
        title: result.ok ? t("Deployment is available", "部署连接正常") : t("Connection failed", "连接失败"),
        message: result.ok ? `${model.id} · ${result.latencyMs} ms` : `${model.id} · ${result.message}`,
      });
    } catch (error) {
      const message = error instanceof Error ? error.message : t("Connection test failed", "连接测试失败"),
        latencyMs = Date.now() - startedAt;
      setDeploymentTests((current) => ({ ...current, [key]: { status: "error", message, latencyMs } }));
      notify({ tone: "error", title: t("Connection failed", "连接失败"), message: `${model.id} · ${message}` });
    } finally {
      if (timer) clearTimeout(timer);
    }
  };
  const useSubscription = (provider: Provider) => {
    const model = provider.models?.find(item => item.id === value.model) || provider.models?.[0];
    if (!model) return;
    update(current => ({ ...current, providerId: provider.id, endpoint: provider.endpoint, apiKey: '', model: model.id, contextWindow: model.contextWindow, maxTokens: model.maxOutputTokens, providers: [...current.providers.filter(item => item.id !== provider.id), provider] }));
    resetProviderSetup();
  };
  const providerSetup = (inline = false) => <form class={`provider-onboarding ${inline ? "provider-onboarding-inline" : ""}`} onSubmit={(event) => { event.preventDefault(); void finishProviderSetup(); }}>
    {!setupCatalogId ? <>
      <div class="provider-onboarding-mark"><Server /></div>
      <div class="provider-onboarding-copy"><h3>{inline ? t("Add provider", "添加 Provider") : t("Connect a model", "连接模型")}</h3></div>
      <SubscriptionLogin zh={zh} icon={<ProviderBrandMark id="openai" name="ChatGPT" />} onConnected={useSubscription} />
      <small class="provider-picker-heading">{t("Cloud providers", "云端 Provider")}</small>
      <div class="provider-picker">
        {simpleCloudProviders.map((provider) => <button type="button" onClick={() => chooseCatalogProvider(provider)}><ProviderBrandMark id={provider.id} name={provider.name} /><span><b>{localizedName(provider, zh)}</b><small>{provider.variants?.map((variant) => localizedLabel(variant, zh)).join(" · ") || "API key"}</small></span><ChevronDown /></button>)}
      </div>
      {advancedCloudProviders.length > 0 && <><button type="button" class={`advanced-cloud-toggle ${showAdvancedCloud ? "open" : ""}`} onClick={() => setShowAdvancedCloud((current) => !current)}>{t("More providers", "更多 Provider")}<ChevronDown /></button>{showAdvancedCloud && <div class="provider-picker advanced-cloud-providers">{advancedCloudProviders.map((provider) => <button type="button" onClick={() => chooseCatalogProvider(provider)}><ProviderBrandMark id={provider.id} name={provider.name} /><span><b>{localizedName(provider, zh)}</b><small>{provider.variants?.map((variant) => localizedLabel(variant, zh)).join(" · ") || (provider.requiresEndpoint ? t("Endpoint · credentials", "端点 · 凭证") : "API key")}</small></span><ChevronDown /></button>)}</div>}</>}
      <small class="provider-picker-heading local-heading">{t("Local & custom", "本地与自定义")}</small>
      <div class="provider-picker">{localProviderPresets.map((provider) => <button type="button" onClick={() => chooseLocalProvider(provider)}><ProviderBrandMark id={provider.id} name={provider.name} preserveColor={provider.id === "lmstudio"} /><span><b>{provider.name}</b><small>{t("Auto-discover models", "自动发现模型")}</small></span><ChevronDown /></button>)}<button type="button" onClick={() => { setSetupCatalogId("custom"); setSetupVariantId(""); setSetupEndpoint("http://127.0.0.1:8000/v1"); setSetupCustomApi("openai-completions"); }}><span class="provider-letter"><SlidersHorizontal /></span><span><b>{t("Custom endpoint", "自定义端点")}</b><small>Messages · Chat · Responses</small></span><ChevronDown /></button></div>
      {catalogLoading && <p class="catalog-state"><LoaderCircle class="loading-spinner" />{t("Updating model catalog…", "正在更新模型目录…")}</p>}
      {inline && <div class="provider-setup-actions"><button type="button" class="setup-cancel" onClick={resetProviderSetup}>{t("Cancel", "取消")}</button></div>}
    </> : <>
      <button type="button" class="setup-back" onClick={() => { setSetupCatalogId(""); setSetupVariantId(""); setSetupModel(""); setSetupApiKey(""); setLocalDiscoveryFailed(false); }}><ArrowLeft />{t("Providers", "选择 Provider")}</button>
      <div class="provider-onboarding-copy"><h3>{setupCatalogProvider?.name || setupLocalProvider?.name || t("Custom endpoint", "自定义端点")}</h3></div>
      <div class="provider-setup-fields">
        {setupCatalogProvider?.variants && <div class="provider-variant-picker">{setupCatalogProvider.variants.map((variant) => <button type="button" class={variant.id === setupVariantId ? "active" : ""} onClick={() => chooseCatalogVariant(variant)}>{localizedLabel(variant, zh)}</button>)}</div>}
        {((!setupCatalogProvider && !setupLocalProvider) || setupRequiresEndpoint || (setupLocalProvider && showLocalEndpoint)) && <label>Base URL<input autoFocus={!setupCatalogProvider} value={setupEndpoint} placeholder={(zh ? setupCatalogVariant?.endpointPlaceholderZh || setupCatalogProvider?.endpointPlaceholderZh : undefined) || setupCatalogVariant?.endpointPlaceholder || setupCatalogProvider?.endpointPlaceholder || "https://your-provider.example/v1"} onInput={(event) => setSetupEndpoint(event.currentTarget.value)} /></label>}
        {!setupCatalogProvider && !setupLocalProvider && <label>{t("API format", "API 格式")}<select value={setupCustomApi} onChange={(event) => setSetupCustomApi(event.currentTarget.value as ProviderApi)}><option value="openai-completions">Chat Completions (/chat/completions)</option><option value="openai-responses">Responses (/responses)</option><option value="anthropic-messages">Anthropic Messages (/v1/messages)</option></select></label>}
        {!setupLocalProvider && <label>{setupCatalogVariant?.credentialLabel || setupCatalogProvider?.credentialLabel || "API key"} <span>{setupCatalogProvider ? t("required", "必填") : t("optional", "可选")}</span><div class="key-input"><KeyRound /><input autoFocus={Boolean(setupCatalogProvider && !setupRequiresEndpoint)} type="password" value={setupApiKey} placeholder={setupCatalogVariant?.credentialPlaceholder || setupCatalogProvider?.credentialPlaceholder || t("Leave blank when not required", "不需要时留空")} onInput={(event) => setSetupApiKey(event.currentTarget.value)} /></div>{setupCatalogProvider && <a class="auth-help" href={setupCatalogVariant?.authHelpUrl || setupCatalogProvider.authHelpUrl} target="_blank" rel="noreferrer">{t(setupCatalogVariant?.authHelpLabel || setupCatalogProvider.authHelpLabel, setupRequiresEndpoint ? "查看认证说明" : "获取 API key")}<ExternalLink /></a>}</label>}
        {!setupCatalogProvider && !setupLocalProvider && <label>{t("Model ID", "模型 ID")}<input value={setupModel} placeholder="model-name" onInput={(event) => setSetupModel(event.currentTarget.value)} /></label>}
        {setupLocalProvider && localDiscoveryFailed && <label>{t("Model ID", "模型 ID")}<input value={setupModel} placeholder="model-name" onInput={(event) => setSetupModel(event.currentTarget.value)} /></label>}
        {setupLocalProvider && !showLocalEndpoint && <button type="button" class="show-local-endpoint" onClick={() => setShowLocalEndpoint(true)}>{t("Use a different address", "使用其他地址")}</button>}
      </div>
      <div class="provider-setup-actions"><button type="button" class="setup-cancel" onClick={resetProviderSetup}>{t("Cancel", "取消")}</button><button type="submit" class="setup-primary" disabled={!setupReady}>{setupSubmitting ? t("Connecting…", "正在连接…") : inline ? t("Add provider", "添加 Provider") : t("Save and continue", "保存并继续")}</button></div>
    </>}
  </form>;
  return (
    <div class="veil settings-modal-veil" onPointerDown={(event) => event.target === event.currentTarget && close()}>
      <section class="settings-modal" role="dialog" aria-modal="true" aria-labelledby="settings-title" onPointerDown={(event) => event.stopPropagation()}>
        <header class="settings-title">
          <div><h1 id="settings-title">{t("Settings", "设置")}</h1></div>
          <button class="icon settings-close" aria-label={t("Close settings", "关闭设置")} onClick={close}><X /></button>
        </header>
        <div class="settings-layout">
          <nav>
            <small>{t("Models", "模型")}</small>
            <button type="button" class={tab === "providers" ? "active" : ""} onPointerDown={() => setTab("providers")} onClick={() => setTab("providers")}><Server />{t("Providers", "Provider")}</button>
            <button type="button" disabled={!active} class={tab === "model" ? "active" : ""} onPointerDown={() => setTab("model")} onClick={() => setTab("model")}><Cpu />{t("Model defaults", "模型默认项")}</button>
            <small>{t("Preferences", "偏好设置")}</small>
            <button type="button" class={tab === "appearance" ? "active" : ""} onPointerDown={() => setTab("appearance")} onClick={() => setTab("appearance")}><Palette />{t("Appearance", "外观")}</button>
            <button type="button" class={tab === "agent" ? "active" : ""} onPointerDown={() => setTab("agent")} onClick={() => setTab("agent")}><SlidersHorizontal />Agent</button>
            <small>{t("Publishing", "发布")}</small>
            <button type="button" class={tab === "publisher" ? "active" : ""} onPointerDown={() => setTab("publisher")} onClick={() => setTab("publisher")}><Upload />{t("Publisher identity", "发布者身份")}</button>
          </nav>
          <div class="settings-content">
            {tab === "providers" && <section>
              <div class="section-head"><div><h2>{t("Providers & deployments", "Provider 与部署")}</h2><p>{t("Define connections and each model deployment's context and output limits.", "定义连接，以及每个模型部署的 Context 与 Max output 上限。")}</p></div>{!addingProvider && <div class="provider-head-actions"><button type="button" class="model-settings-link catalog-refresh" disabled={catalogRefreshing} title={t("Re-read the model catalog", "重新读取模型目录")} onClick={() => void refreshCatalog()}>{catalogRefreshing ? <LoaderCircle class="loading-spinner" /> : <RotateCcw />}{t("Refresh models", "刷新模型")}</button>{active && <button class="add-provider" onClick={() => setAddingProvider(true)}><Plus />{t("Add provider", "添加 Provider")}</button>}</div>}</div>
              {!active ? providerSetup() : <div class="provider-layout">
                <div class="provider-list">{value.providers.map((provider) => <button class={provider.id === active.id ? "active" : ""} onClick={() => selectProvider(provider)}><ConfiguredProviderMark provider={provider} /><span><b>{configuredProviderName(provider, catalog, zh)}</b><small>{normalizeProviderModels(provider, provider.contextWindow).length} {t("deployments", "个部署")}</small></span>{provider.id === active.id && <Check />}</button>)}</div>
                <div class="provider-editor">
                  <div class="provider-editor-heading"><span><b>{t("Provider connection", "Provider 连接")}</b><small>{active.endpoint}</small></span><span class="deployment-count">{activeModels.length} {t(activeModels.length === 1 ? "deployment" : "deployments", "个部署")}</span><button class="remove-provider" title={t("Remove provider", "移除 Provider")} onClick={removeProvider}><Trash2 /></button></div>
                  {active.authMode === 'subscription' ? <SubscriptionLogin zh={zh} icon={<ProviderBrandMark id="openai" name="ChatGPT" />} onConnected={useSubscription} /> : <div class="provider-fields">
                    <label>{t("Name", "名称")}<input value={active.name} onInput={(event) => editProvider("name", event.currentTarget.value)} /></label>
                    <label>Base URL<input value={active.endpoint} onInput={(event) => editProvider("endpoint", event.currentTarget.value)} /></label>
                    <label class="wide">API key <span>{t("optional", "可选")}</span><div class="key-input"><KeyRound /><input type="password" value={active.apiKey} placeholder={t("Not required for most local servers", "多数本地服务不需要")} onInput={(event) => editProvider("apiKey", event.currentTarget.value)} /></div></label>
                  </div>}
                  {active.authMode !== 'subscription' && <p class="help">{t("Shun calls", "Shun 会调用")} <code>/models</code> {t("and", "和")} <code>/chat/completions</code>。</p>}
                  <div class="provider-models-head"><span><b>{t("Deployments", "模型部署")}</b><small>{t("Each row defines one model ID and its hard context limits.", "每一行定义一个模型 ID 及其硬性上下文上限。")}</small></span><button class="add-provider" onClick={addModel}><Plus />{t("Add deployment", "添加部署")}</button></div>
                  <div class="provider-models">
                    <div class="provider-models-columns" aria-hidden="true"><span /><span>{t("Model ID", "模型 ID")}</span><span>Context</span><span>{t("Max output", "最大输出")}</span><span>{t("Test", "测试")}</span><span /></div>
                    {activeModels.map((model) => {
                      const test = deploymentTests[`${active.id}:${model.id}`], title = test ? `${test.message}${test.latencyMs === undefined ? "" : ` · ${test.latencyMs} ms`}` : t("Test deployment", "测试部署连通性"), row = `${active.id}:${model.id}`, draft = modelIdDraft?.row === row ? modelIdDraft.value : undefined;
                      return <div class={`provider-model-row ${model.id === value.model ? "active" : ""}`}>
                        <button class="model-select" title={t("Use this model", "使用此模型")} onClick={() => chooseModel(model.id)}><Check /></button>
                        <input
                          aria-label={t("Model ID", "模型 ID")}
                          value={draft ?? model.id}
                          onInput={(event) => {
                            const next = event.currentTarget.value;
                            setModelIdDraft({ row, value: next });
                            if (next.trim()) editModel(model.id, "id", next);
                          }}
                          onBlur={() => setModelIdDraft(null)}
                        />
                        <DeferredNumberInput label={t("Context window", "上下文窗口")} min={4096} step={4096} value={model.contextWindow} onCommit={(next) => editModel(model.id, "contextWindow", next)} />
                        <DeferredNumberInput label={t("Max output", "最大输出")} min={512} max={model.contextWindow} step={512} value={model.maxOutputTokens} onCommit={(next) => editModel(model.id, "maxOutputTokens", next)} />
                        <button type="button" class={`test-deployment ${test?.status || "idle"}`} aria-label={title} disabled={test?.status === "testing"} onClick={() => void testDeployment(model)}>{test?.status === "testing" ? <><LoaderCircle class="loading-spinner" /><span>{t("Testing", "测试中")}</span></> : test?.status === "success" ? <><Check /><span>OK</span></> : test?.status === "error" ? <><X /><span>{t("Retry", "重试")}</span></> : <><Play /><span>{t("Test", "测试")}</span></>}</button>
                        <button class="remove-model" aria-label={t("Remove model", "移除模型")} disabled={activeModels.length < 2} onClick={() => removeModel(model.id)}><Trash2 /></button>
                      </div>;
                    })}</div>
                </div>
              </div>}
            </section>}
            {tab === "model" && active && <section>
              <div class="section-head"><div><h2>{t("Model defaults", "模型默认项")}</h2><p>{t("Choose the deployment used by new requests and set its runtime behavior.", "选择新请求使用的部署，并设置请求时行为。")}</p></div></div>
              <div class="model-context-panel">
                <div class="model-settings-group deployment-settings">
                  <div class="model-settings-heading"><div><b>{t("Default deployment", "默认部署")}</b><p>{t("Providers define deployments; this page only chooses which one to use.", "Provider 负责定义部署；此处只选择使用哪个部署。")}</p></div><button type="button" class="model-settings-link" onClick={() => setTab("providers")}>{t("Manage providers", "管理 Provider")}</button></div>
                  <div class="deployment-selectors">
                    <label>Provider<span class="deployment-select-control"><select value={active.id} onChange={(event) => { const provider = value.providers.find((item) => item.id === event.currentTarget.value); if (provider) selectProvider(provider); }}>{value.providers.map((provider) => <option value={provider.id}>{configuredProviderName(provider, catalog, zh)}</option>)}</select><ChevronDown aria-hidden="true" /></span></label>
                    <label>{t("Model", "模型")}<span class="deployment-select-control"><select value={value.model} onChange={(event) => chooseModel(event.currentTarget.value)}>{activeModels.map((model) => <option value={model.id}>{model.name || model.id}</option>)}</select><ChevronDown aria-hidden="true" /></span></label>
                  </div>
                  <p class="deployment-endpoint">{active.endpoint}</p>
                </div>
                <div class="model-settings-group generation-settings">
                  <div class="model-settings-heading"><div><b>{t("Generation behavior", "生成行为")}</b><p>{t("Temperature changes answer variation without changing the deployment.", "Temperature 只改变回答的变化程度，不修改部署配置。")}</p></div><output>{value.temperature.toFixed(1)}</output></div>
                  <label class="temperature-control">
                    <span class="sr-only">Temperature</span>
                    <input type="range" min="0" max="2" step=".1" value={value.temperature} onInput={(event) => field("temperature", +event.currentTarget.value)} />
                    <span class="temperature-scale"><small>{t("More consistent", "更稳定")}</small><small>{t("More varied", "更多变化")}</small></span>
                  </label>
                  <div class="execution-strategy">
                    <span><b>{t("Reasoning effort", "思考强度")}</b><small>{t("Thinking depth for reasoning models. Applies to the next run.", "推理模型的思考深度，在下一次运行时生效。")}</small></span>
                    <div class="segmented three">
                      {(["low", "medium", "high"] as const).map((item) => <button type="button" class={(value.reasoningEffort || "medium") === item ? "active" : ""} onClick={() => field("reasoningEffort", item)}>{item === "low" ? t("Low", "低") : item === "medium" ? t("Medium", "中") : t("High", "高")}</button>)}
                    </div>
                  </div>
                  <div class="execution-strategy">
                    <span><b>{t("Working style", "工作方式")}</b><small>{t("Explicitly controls how quickly the agent moves from evidence to a small verified change.", "显式控制 Agent 从证据进入小步修改与验证的速度。")}</small></span>
                    <div class="segmented three">
                      {(["fast", "balanced", "deliberate"] as const).map((item) => <button type="button" class={(value.executionStrategy || "balanced") === item ? "active" : ""} onClick={() => field("executionStrategy", item)}>{item === "fast" ? t("Fast", "快速") : item === "balanced" ? t("Balanced", "平衡") : t("Deliberate", "审慎")}</button>)}
                    </div>
                  </div>
                </div>
                <div class="model-settings-group context-settings">
                  <div class="model-settings-heading"><div><b>{t("Deployment limits", "部署上限")}</b><p>{t("Read-only here. Context and output limits are edited under Providers.", "此处只读；Context 与 Max output 在 Provider 中编辑。")}</p></div><button type="button" class="model-settings-link" onClick={() => setTab("providers")}>{t("Edit limits", "编辑上限")}</button></div>
                  <div class="context-budget-summary"><strong>{contextWindow.toLocaleString()} <small>{t("total", "总窗口")}</small></strong><span>{t("Context budget for each request", "每次请求的上下文预算")}</span></div>
                  <div class="context-budget-bar" aria-label={t(`${conversationBudget.toLocaleString()} tokens for conversation, ${maxOutputTokens.toLocaleString()} reserved for output`, `对话可用 ${conversationBudget.toLocaleString()} token，输出预留 ${maxOutputTokens.toLocaleString()} token`)}><i style={`width:${outputShare}%`} /></div>
                  <div class="context-budget-legend">
                    <span><i class="conversation-swatch" /><small>{t("Conversation budget", "对话可用")}</small><b>{conversationBudget.toLocaleString()}</b></span>
                    <span><i class="output-swatch" /><small>{t("Max output", "最大输出")}</small><b>{maxOutputTokens.toLocaleString()}</b></span>
                  </div>
                  <div class="context-compaction-row"><span><b>{t("Automatic context management", "自动上下文管理")}</b><small>{t("Shun summarizes older turns before the conversation budget is exhausted.", "Shun 会在对话空间用尽前总结较早内容。")}</small></span><span class="always-on"><Check />{t("Always on", "始终启用")}</span></div>
                </div>
              </div>
            </section>}
            {tab === "appearance" && <section>
              <div class="section-head"><div><h2>{t("Appearance", "外观")}</h2><p>{t("Language, interface theme, and one shared accent color.", "语言、界面主题与统一强调色。")}</p></div></div>
              <div class="appearance-choice-list">
                <div class="appearance-choice-row"><div class="appearance-label"><ArrowUp /><span><b>{t("Send during a reply", "回复时发送消息")}</b><small>{t("Command/Ctrl + Enter always queues the message.", "⌘ / Ctrl + Enter 始终排队发送。")}</small></span></div><div class="segmented">{(["interrupt", "queue"] as const).map(mode => <button class={(value.sendWhileRunning || "interrupt") === mode ? "active" : ""} onClick={() => field("sendWhileRunning", mode)}>{mode === "interrupt" ? t("Send now", "立即发送") : t("Queue", "排队发送")}</button>)}</div></div>
                <div class="appearance-choice-row"><div class="appearance-label"><Languages /><span><b>{t("Language", "语言")}</b><small>{t("Task output still follows the user.", "任务输出仍跟随用户语言。")}</small></span></div><div class="segmented three">{(["system", "en", "zh-CN"] as const).map((item) => <button class={value.language === item ? "active" : ""} onClick={() => field("language", item)}>{item === "system" ? t("System", "跟随系统") : item === "en" ? "English" : "简体中文"}</button>)}</div></div>
                <div class="appearance-choice-row"><div class="appearance-label"><Palette /><span><b>{t("Theme", "主题")}</b><small>{t("Mermaid diagrams switch with the interface.", "Mermaid 图表会随界面切换。")}</small></span></div><div class="segmented three">{(["system", "dark", "light"] as const).map((item) => <button class={value.theme === item ? "active" : ""} onClick={() => field("theme", item)}>{item === "system" ? t("System", "跟随系统") : item === "dark" ? t("Dark", "深色") : t("Light", "浅色")}</button>)}</div></div>
                <div class="appearance-choice-row"><div class="appearance-label"><span class={`accent-preview ${value.accent || "blue"}`} /><span><b>{t("Accent", "强调色")}</b><small>{t("Shared by selection, progress, context, and diagrams.", "统一用于选中、进度、上下文与图表。")}</small></span></div><div class="accent-options">{accentOptions.map((item) => <button class={value.accent === item ? "active" : ""} style={`--accent-swatch:${accentColor(item)}`} aria-label={item} title={item} onClick={() => field("accent", item)}><i /></button>)}</div></div>
              </div>
            </section>}
            {tab === "publisher" && <section>
              <div class="section-head"><div><h2>{t("Publisher identity", "发布者身份")}</h2><p>{t("Who plugins are published as. Verified once with an email code, then remembered on this computer.", "插件以谁的名义发布。用一次邮箱验证码确认后，就会在这台电脑上记住。")}</p></div></div>
              {publisher
                ? <div class="publisher-card">
                    <div class="publisher-card-identity"><span><b>{publisher.email}</b><small>{t("publishes as", "发布为")} {publisher.handle} · {publisher.domain}</small></span>{publisherBusy ? <LoaderCircle class="loading-spinner" /> : <button type="button" class="danger" onClick={() => void unbindPublisher()}>{t("Unbind", "解绑")}</button>}</div>
                    <p>{t("Unbinding revokes this computer's key. Versions you already published stay installable, and verifying the same address again restores publishing.", "解绑会吊销本机密钥。已发布的版本仍然可以安装；重新验证同一邮箱即可恢复发布。")}</p>
                  </div>
                : <div class="publisher-card">
                    <div class="publisher-card-identity"><span><b>{t("Not bound", "未绑定")}</b><small>{t("Nothing to sign into: the address is only used to prove who you are.", "不需要账号：邮箱只用来证明你是谁。")}</small></span></div>
                    <p>{t("Ask the agent to publish a plugin and it will ask for your email and one code. Or bind here: enter the address, then the code it sends.", "让 Agent 帮你发布插件，它会问一次邮箱和验证码。也可以在这里绑定：填邮箱，再填收到的验证码。")}</p>
                    <form onSubmit={(event) => { event.preventDefault(); void requestPublisherCode(); }}>
                      <label><span>{t("Email", "邮箱")}</span><input value={publisherEmail} autocomplete="off" placeholder="you@example.com" onInput={(event) => setPublisherEmail(event.currentTarget.value)} /></label>
                      {publisherChallenge
                        ? <label><span>{t("Code", "验证码")}</span><input value={publisherCode} inputMode="numeric" autocomplete="one-time-code" placeholder="000000" onInput={(event) => setPublisherCode(event.currentTarget.value.replace(/\D/g, "").slice(0, 6))} /><small>{t(`Sent to ${publisherEmail.trim()} — it expires in 10 minutes.`, `已发送至 ${publisherEmail.trim()}，10 分钟内有效。`)}{publisherChallenge.delivered ? "" : ` ${t("Development code:", "开发环境验证码：")} ${publisherChallenge.code || ""}`}</small></label>
                        : null}
                      <div class="publisher-card-actions">
                        {publisherChallenge
                          ? <button type="button" class="primary" disabled={publisherBusy || publisherCode.length !== 6} onClick={() => void verifyPublisherCode()}>{publisherBusy ? <LoaderCircle class="loading-spinner" /> : <Check />}{t("Bind this computer", "绑定本机")}</button>
                          : <button type="button" class="primary" disabled={publisherBusy || !publisherEmail.includes("@")} onClick={() => void requestPublisherCode()}>{publisherBusy ? <LoaderCircle class="loading-spinner" /> : <Mail />}{t("Send code", "发送验证码")}</button>}
                      </div>
                    </form>
                  </div>}
            </section>}
            {tab === "agent" && <section>
              <div class="section-head"><div><h2>{t("Agent runtime", "Agent 运行设置")}</h2><p>{t("Direct local tool execution.", "本地工具直接执行。")}</p></div></div>
              <div class="context-note"><SquareTerminal /><div><b>{t("Tools run automatically", "工具自动运行")}</b><p>{t("Shun does not add per-command permission popups. A workspace sets the working directory but is not a filesystem boundary; standalone tasks use a private internal working directory. Absolute paths use your account permissions. Project-local configuration and extensions use a separate startup trust decision. Use an OS sandbox, container, or VM when stronger isolation is required.", "Shun 不额外添加逐条命令批准弹窗。Workspace 只设置工作目录，并非文件系统边界；独立对话使用任务私有的内部工作目录。绝对路径按当前账户权限访问；项目本地配置和扩展使用独立的启动级信任决定。需要更强隔离时，请使用操作系统沙箱、容器或虚拟机。")}</p></div></div>
              <div class="session-actions"><div><b>{t("Task portability", "任务导入导出")}</b><p>{t("Move messages and tool history. Uploaded file binaries stay on this device.", "迁移消息与工具历史；上传文件的二进制内容保留在本机。")}</p></div><button onClick={importTask}><Upload />{t("Import", "导入")}</button><button onClick={exportTask}><Download />{t("Export current", "导出当前任务")}</button></div>
            </section>}
          </div>
        </div>
        {addingProvider && active && <div class="provider-dialog-veil" onPointerDown={(event) => event.target === event.currentTarget && resetProviderSetup()}>
          <div class="provider-dialog" role="dialog" aria-modal="true" aria-label={t("Add provider", "添加 Provider")} onPointerDown={(event) => event.stopPropagation()}>
            <button type="button" class="provider-dialog-close" aria-label={t("Close", "关闭")} onClick={resetProviderSetup}><X /></button>
            {providerSetup(true)}
          </div>
        </div>}
        {addingDeployment && active && <div class="provider-dialog-veil" onPointerDown={(event) => { if (event.target === event.currentTarget) { setAddingDeployment(false); setDeploymentQuery(""); } }}>
          <div class="provider-dialog deployment-library-dialog" role="dialog" aria-modal="true" aria-label={t("Add deployment", "添加部署")} onPointerDown={(event) => event.stopPropagation()}>
            <button type="button" class="provider-dialog-close" aria-label={t("Close", "关闭")} onClick={() => { setAddingDeployment(false); setDeploymentQuery(""); }}><X /></button>
            <div class="deployment-library">
              <h3>{t("Add deployment", "添加部署")}</h3>
              <label class="deployment-library-search"><Search /><input autoFocus value={deploymentQuery} placeholder={t(`Search ${activeCatalogProvider?.models.length || ""} models`, `搜索 ${activeCatalogProvider?.models.length || ""} 个模型`)} onInput={(event) => setDeploymentQuery(event.currentTarget.value)} /></label>
              {catalogLoading ? <p class="catalog-state"><LoaderCircle class="loading-spinner" />{t("Loading…", "加载中…")}</p> : <div class="deployment-library-list">
                {deploymentCandidates.map((model) => {
                  // The search reaches models that are already deployed, so they
                  // answer a query as added rather than as a second deployment.
                  const added = configuredModelIds.has(model.id);
                  return <button type="button" disabled={added} onClick={() => addCatalogDeployment(model)}><span><b>{model.name || model.id}</b>{model.name && model.name !== model.id && <small>{model.id}</small>}</span><span><small>{model.contextWindow.toLocaleString()} Context</small>{added ? <><Check /><small>{t("Added", "已添加")}</small></> : <Plus />}</span></button>;
                })}
                {!deploymentCandidates.length && <p class="deployment-library-empty">{normalizedDeploymentQuery ? t("No matching models", "没有匹配的模型") : t("Search by model name", "按模型名称搜索")}</p>}
              </div>}
            </div>
          </div>
        </div>}
      </section>
    </div>
  );
}

/**
 * The publisher flow, in one place: request a code for an address, verify it,
 * remember the identity, and unbind. The plugin hub and Settings both use it, so
 * there is one definition of what binding means.
 */
function usePublisherIdentity(notify: (input: ToastInput) => void, t: (en: string, cn: string) => string) {
  const reset = () => { setChallenge(undefined); setCode("") };
  const [identity, setIdentity] = useState<PublisherIdentity | undefined>(undefined),
    [email, setEmail] = useState(""),
    [code, setCode] = useState(""),
    [challenge, setChallenge] = useState<PublisherChallenge | undefined>(undefined),
    [busy, setBusy] = useState(false);

  useEffect(() => { void window.shun.publisherIdentity().then(setIdentity).catch(() => {}); }, []);

  const requestCode = async () => {
    setBusy(true);
    try {
      const next = await window.shun.requestPublisherCode(email.trim());
      setChallenge(next);
      notify({
        tone: "info",
        title: `${t("Code sent to", "验证码已发送至")} ${email.trim()}`,
        message: next.delivered
          ? t("Enter it to bind this computer as the publisher.", "输入验证码即可把本机绑定为发布者。")
          : `${t("Development code", "开发环境验证码")}: ${next.code || ""}`,
      });
      return true;
    } catch (error) {
      notify({ tone: "error", title: t("Could not send a code", "无法发送验证码"), message: error instanceof Error ? error.message : String(error) });
      return false;
    } finally { setBusy(false); }
  };

  const verifyCode = async () => {
    if (!challenge) return;
    setBusy(true);
    try {
      const bound = await window.shun.verifyPublisherCode({ challengeId: challenge.challengeId, code: code.trim(), handle: challenge.handle, email: email.trim() });
      setIdentity(bound);
      setChallenge(undefined);
      setCode("");
      notify({ tone: "success", title: t(`Publishing as ${bound.handle}`, `已绑定发布者 ${bound.handle}`), message: `${bound.email} · ${bound.domain}` });
      return true;
    } catch (error) {
      notify({ tone: "error", title: t("Could not bind this publisher", "无法绑定发布者"), message: error instanceof Error ? error.message : String(error) });
      return false;
    } finally { setBusy(false); }
  };

  const unbind = async () => {
    setBusy(true);
    try {
      await window.shun.unbindPublisher();
      setIdentity(undefined);
      setChallenge(undefined);
      notify({ tone: "success", title: t("Publisher unbound", "已解绑发布者"), message: t("Versions you already published stay installable. Verifying the same address again restores publishing.", "已发布的版本仍可安装；重新验证同一邮箱即可继续发布。") });
      return true;
    } catch (error) {
      notify({ tone: "error", title: t("Could not unbind", "解绑失败"), message: error instanceof Error ? error.message : String(error) });
      return false;
    } finally { setBusy(false); }
  };

  return { identity, email, setEmail, code, setCode, challenge, busy, requestCode, verifyCode, unbind, reset };
}

type ConsentTarget = {
  id: string;
  name: string;
  version?: string;
  /** Bundled packages ship inside Shun; marketplace packages were downloaded and verified. */
  origin: "bundled" | "marketplace";
  permissions: { id: string; reason: string }[];
};

/** One page of the marketplace. The catalog has no upper bound, so it is paged. */
const STORE_PAGE_SIZE = 20;

/** The plugin section has two surfaces: every plugin the app knows, and Skills. */
type PluginSurface = "plugins" | "skills";

function PluginHub({
  value,
  views,
  update,
  notify,
  language,
  initialSurface,
  focus,
  sidebarOpen,
  revealSidebar,
  onSkillsChanged,
  openView,
}: {
  value: Settings;
  views: PluginViewDescriptor[];
  update: (fn: (x: Settings) => Settings) => void;
  notify: (input: ToastInput) => void;
  language: UiLanguage;
  /** Which tab the section opens on; the tabs themselves live in the page. */
  initialSurface: PluginSurface;
  /** A `shun://plugin/<id>` link asked for this plugin; it selects, never installs. */
  focus?: { id: string; version?: string; nonce: number };
  sidebarOpen: boolean;
  revealSidebar: () => void;
  onSkillsChanged: () => void;
  openView: (view: PluginViewDescriptor) => void;
}) {
  const [plugins, setPlugins] = useState<PluginState[]>([]),
    [skills, setSkills] = useState<SkillState[]>([]),
    [connection, setConnection] = useState<Record<string, PluginConnectionState>>({}),
    [connecting, setConnecting] = useState(""),
    [figmaToken, setFigmaToken] = useState(""),
    [gmailOAuthClient, setGmailOAuthClient] = useState(""),
    [gmailOwnClient, setGmailOwnClient] = useState(false),
    [renderApiKey, setRenderApiKey] = useState(""),
    [cloudflareApiToken, setCloudflareApiToken] = useState(""),
    [editingAuthorization, setEditingAuthorization] = useState(""),
    [surface, setSurface] = useState<PluginSurface>(initialSurface),
    [selectedId, setSelectedId] = useState(""),
    [pluginActionsOpen, setPluginActionsOpen] = useState(false),
    [packageRemoval, setPackageRemoval] = useState<PluginState | null>(null),
    [skillDialog, setSkillDialog] = useState<"" | "create" | "install" | "detail">(""),
    [skillDocument, setSkillDocument] = useState<SkillDocument | null>(null),
    [skillName, setSkillName] = useState(""),
    [skillDescription, setSkillDescription] = useState(""),
    [skillInstructions, setSkillInstructions] = useState(""),
    [skillContent, setSkillContent] = useState(""),
    [skillPackageSource, setSkillPackageSource] = useState(""),
    [skillBusy, setSkillBusy] = useState(false),
    [skillDiscardOpen, setSkillDiscardOpen] = useState(false),
    [storeQuery, setStoreQuery] = useState(""),
    [storeResults, setStoreResults] = useState<MarketplaceSummary[]>([]),
    [storeTotal, setStoreTotal] = useState(0),
    [storeLoadingMore, setStoreLoadingMore] = useState(false),
    [storeStatus, setStoreStatus] = useState<"idle" | "loading" | "ready" | "error">("idle"),
    [storeMessage, setStoreMessage] = useState(""),
    [storeBusy, setStoreBusy] = useState(""),
    [storeProgress, setStoreProgress] = useState<Record<string, { phase: string; percent: number }>>({}),
    [withdrawals, setWithdrawals] = useState<MarketplaceBlock[]>([]),
    [previousVersion, setPreviousVersion] = useState<PluginProvenance["previous"] | undefined>(undefined),
    [consent, setConsent] = useState<ConsentTarget | null>(null),
    t = (en: string, cn: string) => language === "zh" ? cn : en;

  useEffect(() => {
    setSurface(initialSurface);
    setPluginActionsOpen(false);
    setSelectedId("");
    setEditingAuthorization("");
  }, [initialSurface]);

  useEffect(() => setEditingAuthorization(""), [selectedId]);

  useEffect(() => window.shun.onPluginStoreProgress((progress) => {
    setStoreProgress((current) => ({ ...current, [progress.pluginId]: { phase: progress.phase, percent: progress.total ? Math.min(100, Math.round((progress.received / progress.total) * 100)) : 0 } }));
    if (progress.phase === "done") setTimeout(() => setStoreProgress((current) => { const next = { ...current }; delete next[progress.pluginId]; return next; }), 1200);
  }), []);

  useEffect(() => {
    setPreviousVersion(undefined);
    if (!selectedId) return;
    let live = true;
    void window.shun.pluginPreviousVersion(selectedId).then((previous) => { if (live) setPreviousVersion(previous) }).catch(() => {});
    return () => { live = false; };
  }, [selectedId, plugins]);

  const refreshStore = async (query: string) => {
    setStoreStatus("loading");
    try {
      const response = await window.shun.searchPluginMarketplace(query, { limit: STORE_PAGE_SIZE });
      setStoreResults(response.results);
      setStoreTotal(response.total);
      setStoreStatus("ready");
      setStoreMessage("");
    } catch (error) {
      setStoreResults([]);
      setStoreTotal(0);
      setStoreStatus("error");
      setStoreMessage(error instanceof Error ? error.message : String(error));
    }
  };

  // A catalog has no last page to render, so the next page is asked for explicitly
  // and the section says how much of it is on screen.
  const loadMoreStore = async () => {
    setStoreLoadingMore(true);
    try {
      const response = await window.shun.searchPluginMarketplace(storeQuery, { limit: STORE_PAGE_SIZE, offset: storeResults.length });
      setStoreResults((current) => [...current, ...response.results.filter((entry) => !current.some((item) => item.id === entry.id))]);
      setStoreTotal(response.total);
    } catch (error) {
      setStoreMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setStoreLoadingMore(false);
    }
  };

  useEffect(() => { void refreshStore(""); }, []);

  useEffect(() => {
    // Clearing the field has to bring the full catalog back, so an empty query is
    // refreshed too instead of leaving the previous search's results on screen.
    const timer = setTimeout(() => void refreshStore(storeQuery), storeQuery.trim() ? 250 : 0);
    return () => clearTimeout(timer);
  }, [storeQuery]);

  useEffect(() => {
    if (!focus) return;
    setPluginActionsOpen(false);
    setSelectedId(focus.id);
    // A link selects a plugin. A plugin this application does not have yet opens
    // the same consent sheet a store install opens; nothing installs itself.
    void window.shun.pluginMarketplaceDetail(focus.id).then((entry) => {
      if ((value.plugins || []).some((item) => item.id === entry.id)) return;
      setConsent({ id: entry.id, name: entry.name, version: focus.version || entry.latest, origin: "marketplace", permissions: entry.permissions });
    }).catch(() => {});
  }, [focus?.nonce]);

  useEffect(() => {
    let live = true;
    Promise.all([window.shun.plugins(value), window.shun.skills(value)]).then(([nextPlugins, nextSkills]) => {
      if (live) {
        setPlugins(nextPlugins);
        setSkills(nextSkills);
        for (const plugin of nextPlugins.filter((item) => item.installed)) {
          void window.shun.pluginConnection(plugin.id).then((state) => live && setConnection((current) => ({ ...current, [plugin.id]: state })));
        }
      }
    });
    return () => { live = false; };
  }, [value.plugins, value.skills, value.mcpServers]);

  useEffect(() => {
    if (selectedId !== "browser-use" || !findInstallation("browser-use")) return;
    let live = true;
    const poll = () => void window.shun.pluginConnection("browser-use").then((state) => {
      if (live) setConnection((current) => ({ ...current, "browser-use": state }));
    });
    poll();
    const timer = setInterval(poll, 1500);
    return () => { live = false; clearInterval(timer); };
  }, [selectedId, value.plugins]);

  const findInstallation = (pluginId: string) => (value.plugins || []).find((item) => item.id === pluginId),
    editInstallation = (pluginId: string, editor: (item: NonNullable<Settings["plugins"]>[number]) => NonNullable<Settings["plugins"]>[number]) => update((current) => ({
      ...current,
      plugins: (current.plugins || []).map((item) => item.id === pluginId ? editor(item) : item),
    })),
    editSkill = (skill: SkillState, enabled: boolean) => skill.pluginId
      ? editInstallation(skill.pluginId, (current) => ({
        ...current,
        skills: { ...(current.skills || {}), [skill.id]: enabled },
      }))
      : update((current) => ({
        ...current,
        skills: (current.skills || []).some((item) => item.id === skill.id)
          ? (current.skills || []).map((item) => item.id === skill.id ? { ...item, enabled } : item)
          : [...(current.skills || []), { id: skill.id, enabled }],
      })),
    install = (plugin: PluginState, grants: string[] = []) => {
      // The required tier ships inside the application and keeps its implicit
      // grant. Everything the user chooses to install carries exactly the grants
      // that were approved, so an update can never widen access unseen.
      const permissions = plugin.distribution === "required" ? undefined : grants;
      update((current) => {
        const existing = (current.plugins || []).find((item) => item.id === plugin.id);
        if (existing) return {
          ...current,
          plugins: (current.plugins || []).map((item) => item.id === plugin.id ? { ...item, enabled: true, ...(permissions ? { permissions } : {}) } : item),
        };
        return {
          ...current,
          plugins: [...(current.plugins || []), { id: plugin.id, enabled: true, ...(permissions ? { permissions } : {}) }],
        };
      });
      setPluginActionsOpen(false);
      setSelectedId(plugin.id);
    },
    requestInstall = (plugin: PluginState) => {
      setPluginActionsOpen(false);
      if (!plugin.permissions?.length) {
        install(plugin);
        notify({ tone: "success", title: t(`${plugin.name} added`, `${plugin.name} 已添加`) });
        return;
      }
      setConsent({ id: plugin.id, name: plugin.name, origin: plugin.source === "installed" ? "marketplace" : "bundled", permissions: plugin.permissions });
    },
    restorePrevious = async () => {
      if (!selected) return;
      setStoreBusy(selected.id);
      try {
        const restored = await window.shun.restorePluginFromMarketplace(selected.id);
        notify({ tone: "success", title: t(`${restored.manifest.name} restored to v${restored.manifest.version}`, `${restored.manifest.name} 已回退到 v${restored.manifest.version}`) });
        update((current) => ({ ...current, plugins: (current.plugins || []).map((item) => item.id === selected.id ? { ...item, enabled: true } : item) }));
      } catch (error) {
        notify({ tone: "error", title: t("Could not restore the previous version", "无法回退到上一个版本"), message: error instanceof Error ? error.message : String(error) });
      } finally { setStoreBusy(""); }
    },
    confirmConsent = async () => {
      const target = consent;
      if (!target) return;
      const grants = target.permissions.map((permission) => permission.id);
      setStoreBusy(target.id);
      try {
        if (target.origin === "marketplace") {
          const installed = await window.shun.installPluginFromMarketplace(target.id, target.version);
          notify({
            tone: "success",
            title: t(`${installed.manifest.name} installed from the marketplace`, `${installed.manifest.name} 已从商店安装`),
            message: `${installed.publisher} · v${installed.version}${installed.provenance ? ` · ${installed.provenance.sha256.slice(0, 12)}…` : ""}`,
          });
        }
        update((current) => {
          const existing = (current.plugins || []).find((item) => item.id === target.id);
          return {
            ...current,
            plugins: existing
              ? (current.plugins || []).map((item) => item.id === target.id ? { ...item, enabled: true, permissions: grants } : item)
              : [...(current.plugins || []), { id: target.id, enabled: true, permissions: grants }],
          };
        });
        setConsent(null);
        setSelectedId(target.id);
        void refreshStore(storeQuery);
      } catch (error) {
        notify({ tone: "error", title: t("Could not install plugin", "无法安装插件"), message: error instanceof Error ? error.message : String(error) });
      } finally { setStoreBusy(""); }
    },
    remove = (plugin: PluginState) => {
      if (plugin.source === "builtin") return;
      update((current) => ({
        ...current,
        plugins: (current.plugins || []).filter((item) => item.id !== plugin.id),
      }));
      if (plugin.id === "figma" || plugin.id === "gmail" || plugin.id === "browser-use" || plugin.id === "render" || plugin.id === "cloudflare") void window.shun.disconnectPlugin(plugin.id);
      setConnection((current) => { const next = { ...current }; delete next[plugin.id]; return next; });
      setPluginActionsOpen(false);
      setSelectedId("");
      setEditingAuthorization("");
    },
    connect = async (plugin: PluginState) => {
      if (plugin.id === "figma" && !figmaToken.trim()) {
        notify({ tone: "error", title: t("Figma token required", "请输入 Figma Token") });
        return;
      }
      if (plugin.id === "gmail" && !gmailOAuthClient.trim() && !plugin.connector.authorizeLabel) {
        notify({ tone: "error", title: t("Google OAuth client required", "请输入 Google OAuth Client") });
        return;
      }
      if (plugin.id === "render" && !renderApiKey.trim()) {
        notify({ tone: "error", title: t("Render API key required", "请输入 Render API Key") });
        return;
      }
      if (plugin.id === "cloudflare" && !cloudflareApiToken.trim()) {
        notify({ tone: "error", title: t("Cloudflare API token required", "请输入 Cloudflare API Token") });
        return;
      }
      setConnecting(plugin.id);
      try {
        const credential = plugin.id === "figma" ? figmaToken.trim() : plugin.id === "gmail" ? gmailOAuthClient.trim() || undefined : plugin.id === "render" ? renderApiKey.trim() : plugin.id === "cloudflare" ? cloudflareApiToken.trim() : undefined;
        const result = await window.shun.connectPlugin(plugin.id, credential), message = result.message;
        setConnection((current) => ({ ...current, [plugin.id]: result }));
        if (result.connected && plugin.id === "figma") setFigmaToken("");
        if (result.connected && plugin.id === "gmail") { setGmailOAuthClient(""); setGmailOwnClient(false); }
        if (result.connected && plugin.id === "render") setRenderApiKey("");
        if (result.connected && plugin.id === "cloudflare") setCloudflareApiToken("");
        if (result.connected) setEditingAuthorization("");
        notify({
          tone: result.connected ? "success" : plugin.id === "browser-use" ? "info" : "error",
          title: result.connected ? t(`${plugin.name} connected`, `${plugin.name} 已连接`) : plugin.id === "browser-use" ? t("Chrome setup opened", "Chrome 设置已打开") : t(`${plugin.name} connection failed`, `${plugin.name} 连接失败`),
          message,
        });
      } catch (error) {
        const message = error instanceof Error ? error.message : t("Connection failed", "连接失败");
        setConnection((current) => ({ ...current, [plugin.id]: { connected: false, status: "error", message } }));
        notify({ tone: "error", title: t(`${plugin.name} connection failed`, `${plugin.name} 连接失败`), message });
      } finally { setConnecting(""); }
    },
    importPluginPackage = async () => {
      try {
        const manifest = await window.shun.importPluginPackage(value);
        if (!manifest) return;
        update(current => ({
          ...current,
          plugins: (current.plugins || []).some(item => item.id === manifest.id)
            ? (current.plugins || []).map(item => item.id === manifest.id ? { ...item, enabled: false } : item)
            : [...(current.plugins || []), { id: manifest.id, enabled: false, permissions: [] }],
        }));
        setSelectedId(manifest.id);
        notify({ tone: "success", title: t(`${manifest.name} installed`, `${manifest.name} 已安装`), message: t("Review its permissions, then enable it.", "请检查权限后再启用。") });
      } catch (error) {
        notify({ tone: "error", title: t("Could not install plugin package", "无法安装插件 Package"), message: error instanceof Error ? error.message : String(error) });
      }
    },
    reloadPluginPackage = async (plugin: PluginState) => {
      setConnecting(plugin.id);
      try {
        await window.shun.reloadPluginPackage(plugin.id);
        setPlugins(await window.shun.plugins(value));
      } catch (error) {
        notify({ tone: "error", title: t("Could not reload plugin", "无法重新加载插件"), message: error instanceof Error ? error.message : String(error) });
      } finally { setConnecting(""); }
    },
    removePluginPackage = async () => {
      if (!packageRemoval) return;
      const plugin = packageRemoval;
      setConnecting(plugin.id);
      try {
        await window.shun.removePluginPackage(plugin.id);
        update((current) => ({ ...current, plugins: (current.plugins || []).filter((item) => item.id !== plugin.id) }));
        setPlugins((current) => current.filter((item) => item.id !== plugin.id));
        setConnection((current) => { const next = { ...current }; delete next[plugin.id]; return next; });
        setPackageRemoval(null);
        setPluginActionsOpen(false);
        setSelectedId("");
        notify({ tone: "success", title: t(`${plugin.name} removed from Shun`, `${plugin.name} 已从 Shun 移除`), message: t("The original development workspace was not deleted.", "原始开发 Workspace 未被删除。") });
      } catch (error) {
        notify({ tone: "error", title: t("Could not remove plugin package", "无法移除插件 Package"), message: error instanceof Error ? error.message : String(error) });
      } finally { setConnecting(""); }
    },
    refreshSkills = async () => {
      setSkills(await window.shun.skills(value));
      onSkillsChanged();
    },
    skillDialogDirty = skillDialog === "create"
      ? Boolean(skillName.trim() || skillDescription.trim() || skillInstructions.trim())
      : skillDialog === "detail"
        ? Boolean(skillDocument?.skill.editable && skillContent !== skillDocument.content)
        : false,
    closeSkillDialog = () => {
      setSkillDialog("");
      setSkillDocument(null);
      setSkillName("");
      setSkillDescription("");
      setSkillInstructions("");
      setSkillContent("");
      setSkillPackageSource("");
      setSkillDiscardOpen(false);
    },
    requestCloseSkillDialog = () => {
      if (skillBusy) return;
      if (skillDialogDirty) setSkillDiscardOpen(true);
      else closeSkillDialog();
    },
    createSkill = async () => {
      setSkillBusy(true);
      try {
        const created = await window.shun.createSkill({ name: skillName.trim(), description: skillDescription.trim(), instructions: skillInstructions.trim() });
        await refreshSkills();
        closeSkillDialog();
        notify({ tone: "success", title: t(`${created.skill.name} created`, `${created.skill.name} 已创建`) });
      } catch (error) {
        notify({ tone: "error", title: t("Could not create Skill", "无法创建 Skill"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    importSkills = async () => {
      setSkillBusy(true);
      try {
        const imported = await window.shun.importSkills(value);
        if (imported.length) {
          await refreshSkills();
          notify({ tone: "success", title: t(`${imported.length} Skill${imported.length === 1 ? "" : "s"} imported`, `已导入 ${imported.length} 个 Skill`) });
        }
      } catch (error) {
        notify({ tone: "error", title: t("Could not import Skill", "无法导入 Skill"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    installSkillPackage = async () => {
      setSkillBusy(true);
      try {
        const installed = await window.shun.installSkillPackage(skillPackageSource.trim(), value);
        await refreshSkills();
        closeSkillDialog();
        notify({ tone: "success", title: t(`${installed.length} Skill${installed.length === 1 ? "" : "s"} installed`, `已安装 ${installed.length} 个 Skill`) });
      } catch (error) {
        notify({ tone: "error", title: t("Could not install Skill package", "无法安装 Skill Package"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    openSkill = async (skill: SkillState) => {
      if (skill.origin === "plugin") return;
      setSkillBusy(true);
      try {
        const document = await window.shun.readSkill(skill.id, value);
        setSkillDocument(document);
        setSkillContent(document.content);
        setSkillDialog("detail");
      } catch (error) {
        notify({ tone: "error", title: t("Could not open Skill", "无法打开 Skill"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    saveSkill = async () => {
      if (!skillDocument) return;
      setSkillBusy(true);
      try {
        const saved = await window.shun.updateSkill(skillDocument.skill.id, skillContent, value);
        setSkillDocument(saved);
        setSkillContent(saved.content);
        await refreshSkills();
        notify({ tone: "success", title: t("Skill saved", "Skill 已保存") });
      } catch (error) {
        notify({ tone: "error", title: t("Could not save Skill", "无法保存 Skill"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    removeLocalSkill = async () => {
      if (!skillDocument) return;
      setSkillBusy(true);
      try {
        await window.shun.removeSkill(skillDocument.skill.id, value);
        update((current) => ({ ...current, skills: (current.skills || []).filter((item) => item.id !== skillDocument.skill.id) }));
        await refreshSkills();
        closeSkillDialog();
        notify({ tone: "success", title: t("Skill removed", "Skill 已移除") });
      } catch (error) {
        notify({ tone: "error", title: t("Could not remove Skill", "无法移除 Skill"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    updateSkillPackage = async () => {
      const source = skillDocument?.skill.packageSource;
      if (!source) return;
      setSkillBusy(true);
      try {
        await window.shun.updateSkillPackage(source, value);
        await refreshSkills();
        const refreshed = await window.shun.readSkill(skillDocument!.skill.id, value);
        setSkillDocument(refreshed);
        setSkillContent(refreshed.content);
        notify({ tone: "success", title: t("Skill package updated", "Skill Package 已更新") });
      } catch (error) {
        notify({ tone: "error", title: t("Could not update Skill package", "无法更新 Skill Package"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    removeSkillPackage = async () => {
      const source = skillDocument?.skill.packageSource;
      if (!source) return;
      setSkillBusy(true);
      try {
        await window.shun.removeSkillPackage(source, value);
        const packageSkillIds = new Set(skills.filter((item) => item.packageSource === source).map((item) => item.id));
        update((current) => ({ ...current, skills: (current.skills || []).filter((item) => !packageSkillIds.has(item.id)) }));
        await refreshSkills();
        closeSkillDialog();
        notify({ tone: "success", title: t("Skill package removed", "Skill Package 已移除") });
      } catch (error) {
        notify({ tone: "error", title: t("Could not remove Skill package", "无法移除 Skill Package"), message: error instanceof Error ? error.message : String(error) });
      } finally { setSkillBusy(false); }
    },
    installed = plugins.filter((plugin) => plugin.installed),
    storeQueryValue = storeQuery.trim().toLowerCase(),
    knownPluginIds = new Set(plugins.map((plugin) => plugin.id)),
    communityResults = storeResults.filter((entry) => !knownPluginIds.has(entry.id)),
    storeUpdates = storeResults.filter((entry) => {
      const provenance = plugins.find((plugin) => plugin.id === entry.id)?.provenance;
      return Boolean(provenance && provenance.source === "marketplace" && provenance.version !== entry.latest);
    }),
    tierLabel = (plugin: PluginState) => pluginOriginLabel(pluginOrigin(plugin), language === "zh"),
    // One page, two states of the same thing: what you have, then what you can add.
    // Origin is a label on the row, not a section — Shun's own plugins lead the
    // available list so the store never buries them and they never bury it.
    searchedPlugins = storeQueryValue
      ? plugins.filter((plugin) => `${plugin.id} ${plugin.name} ${plugin.description}`.toLowerCase().includes(storeQueryValue))
      : plugins,
    installedPlugins = searchedPlugins.filter((plugin) => plugin.installed),
    availablePlugins = searchedPlugins.filter((plugin) => !plugin.installed),
    // One grid for both, so the rows flow two per line instead of each source
    // starting its own column.
    available = [
      ...availablePlugins.map((plugin) => ({ kind: "plugin" as const, plugin })),
      ...communityResults.map((entry) => ({ kind: "community" as const, entry })),
    ],
    installedSkills = skills.filter((skill) => skill.installed),
    selected = plugins.find((plugin) => plugin.id === selectedId);

  useEffect(() => {
    if (!skillDialog) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || skillBusy) return;
      event.preventDefault();
      if (skillDiscardOpen) setSkillDiscardOpen(false);
      else requestCloseSkillDialog();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [skillDialog, skillDiscardOpen, skillBusy, skillDialogDirty]);

  return <>
    <header class="plugin-hub-toolbar">
      {!sidebarOpen && <button class="sidebar-reveal" aria-label={t("Show sidebar", "显示侧栏")} title={t("Show sidebar", "显示侧栏")} onClick={revealSidebar}><PanelLeftOpen /></button>}
      <nav class="plugin-hub-tabs" aria-label={t("Plugin and skill sections", "插件与 Skill 分类")}>
        <button class={surface === "plugins" ? "active" : ""} onClick={() => { setSurface("plugins"); setPluginActionsOpen(false); setSelectedId(""); }}>{t("Plugins", "插件")}</button>
        <button class={surface === "skills" ? "active" : ""} onClick={() => { setSurface("skills"); setPluginActionsOpen(false); setSelectedId(""); }}>{t("Skills", "Skill")}</button>
      </nav>
      <div class="plugin-hub-actions">
        {surface === "skills"
          ? <><button disabled={skillBusy} onClick={() => void importSkills()}><Upload />{t("Import", "导入")}</button><button disabled={skillBusy} onClick={() => setSkillDialog("install")}><Download />{t("Install package", "安装 Package")}</button><button class="plugin-hub-create" disabled={skillBusy} onClick={() => setSkillDialog("create")}><Plus />{t("Create", "创建")}</button></>
          : <button disabled={skillBusy} onClick={() => void importPluginPackage()}><Download />{t("Install package", "安装 Package")}</button>}
      </div>
    </header>
    <div class="plugin-hub-scroll">
      <div class="plugin-hub-content">
        <div class="plugin-hub-intro">
          <h1>{surface === "plugins" ? t("Plugins", "插件") : t("Skills", "技能")}</h1>
          <p>{surface === "plugins"
            ? t("Everything you can add to Shun, and everything already here.", "可以装到 Shun 的插件，以及已经在这里的。")
            : t("Agent Skills use the open SKILL.md format and load progressively only when relevant.", "Agent Skill 使用开放的 SKILL.md 格式，并仅在相关时渐进加载。")}</p>
        </div>
        {surface === "skills" ? <>
          {!!installedSkills.length ? <section class="plugin-hub-section installed-section"><h2>{t("Installed", "已安装")}</h2><div class="skill-grid">{installedSkills.map((skill) => {
            const plugin = skill.pluginId ? plugins.find((item) => item.id === skill.pluginId) : undefined;
            const pluginUnavailable = Boolean(plugin && !plugin.enabled);
            const toggleLabel = skill.enabled ? t(`Disable ${skill.name}`, `关闭 ${skill.name}`) : t(`Enable ${skill.name}`, `启用 ${skill.name}`);
            const sourceLabel = plugin ? t(`From ${plugin.name} plugin`, `来自 ${plugin.name} 插件`) : skill.origin === "local" ? t("Local Skill", "本地 Skill") : skill.origin === "package" ? t("Skill package", "Skill Package") : skill.origin === "project" ? t("Project Skill", "项目 Skill") : t("External Skill", "外部 Skill");
            return <div class={`skill-row ${pluginUnavailable ? "plugin-disabled" : ""} ${plugin ? "" : "managed-skill"}`} key={skill.id}>{plugin ? <PluginLogo plugin={plugin} /> : <span class="plugin-logo skill-logo" aria-hidden="true"><Puzzle /></span>}<button class="skill-main" disabled={Boolean(plugin)} onClick={() => void openSkill(skill)}><b>{skill.name}</b><small>{skill.description}</small><em>{sourceLabel}</em></button><label class="plugin-switch" title={pluginUnavailable ? t(`${plugin!.name} plugin is off`, `${plugin!.name} 插件已关闭`) : toggleLabel}><input aria-label={toggleLabel} type="checkbox" checked={skill.enabled} disabled={pluginUnavailable} onChange={(event) => editSkill(skill, event.currentTarget.checked)} /><i /></label></div>;
          })}</div></section> : <div class="skills-empty"><Puzzle /><b>{t("No skills yet", "还没有 Skill")}</b><p>{t("Installed Skills will appear here.", "已安装的 Skill 会显示在这里。")}</p></div>}
        </> : <>
          <label class="plugin-hub-search"><Search /><input value={storeQuery} aria-label={t("Search plugins", "搜索插件")} placeholder={t("Search plugins", "搜索插件")} onInput={(event) => setStoreQuery(event.currentTarget.value)} />{storeQuery && <button aria-label={t("Clear search", "清除搜索")} onClick={() => setStoreQuery("")}><X /></button>}</label>
          {!!withdrawals.length && <div class="plugin-withdrawn-row"><span><b>{t("Withdrawn from the marketplace", "已从商店下架")}</b>{withdrawals.map((entry) => <small key={`${entry.id}@${entry.version}`}>{entry.id}{entry.version === "*" ? "" : ` v${entry.version}`} — {entry.reason}</small>)}</span><button onClick={() => { const target = withdrawals[0]; void window.shun.removePluginPackage(target.id).then(() => { setWithdrawals((current) => current.filter((entry) => entry.id !== target.id)); setPlugins((current) => current.filter((plugin) => plugin.id !== target.id)); }); }}>{t("Remove it", "移除")}</button></div>}
          {!!storeUpdates.length && <div class="plugin-store-updates">{storeUpdates.map((entry) => <button key={entry.id} disabled={Boolean(storeBusy)} onClick={() => setConsent({ id: entry.id, name: entry.name, version: entry.latest, origin: "marketplace", permissions: entry.permissions })}><RotateCcw />{t(`Update ${entry.name} to v${entry.latest}`, `将 ${entry.name} 更新到 v${entry.latest}`)}</button>)}</div>}
          <section class="plugin-hub-section installed-section">
            <h2>{t("Installed", "已安装")}</h2>
            {installedPlugins.length
              ? <div class="plugin-catalog-grid">{installedPlugins.map((plugin) => <div class="plugin-catalog-row"><PluginLogo plugin={plugin} /><span><b>{plugin.name}<em class="plugin-tier">{tierLabel(plugin)}</em></b><small>{plugin.description}</small></span><button class="plugin-more" aria-label={t(`Manage ${plugin.name}`, `管理 ${plugin.name}`)} onClick={() => { setPluginActionsOpen(false); setSelectedId(plugin.id); }}><MoreHorizontal /></button></div>)}</div>
              : <p class="plugin-store-note">{t("Nothing beyond what Shun ships with is installed yet.", "除 Shun 自带的之外，还没有安装其他插件。")}</p>}
          </section>
          {storeStatus === "error" && <p class="plugin-store-note">{t("The marketplace is unreachable right now, so community plugins are missing.", "插件商店暂时无法访问，社区插件暂不可见。")} <button title={storeMessage} onClick={() => void refreshStore(storeQuery)}>{t("Retry", "重试")}</button></p>}
          <section class="plugin-hub-section catalog-section">
            <h2>{t("Available", "可安装")}{storeTotal > 0 && <em class="plugin-hub-count">{storeTotal.toLocaleString()}</em>}</h2>
            {!!available.length && <div class="plugin-catalog-grid">{available.map((row) => row.kind === "plugin"
              ? <div class="plugin-catalog-row" key={row.plugin.id}><PluginLogo plugin={row.plugin} /><span><b>{row.plugin.name}<em class="plugin-tier">{tierLabel(row.plugin)}</em></b><small>{row.plugin.description}</small></span><button class="plugin-install" onClick={() => requestInstall(row.plugin)}>{t("Install", "安装")}</button></div>
              : (() => { const entry = row.entry, installing = storeProgress[entry.id]; return <div class="plugin-catalog-row" key={entry.id}><span class="plugin-logo plugin" aria-hidden="true">{entry.iconUrl ? <img class="plugin-custom-icon" src={entry.iconUrl} alt="" /> : <Puzzle />}</span><span><b>{entry.name}<em class="plugin-tier community">{pluginOriginLabel(entry.example ? "official" : "community", language === "zh")}</em></b><small>{installing ? `${installing.phase === "download" ? t("Downloading", "下载中") : installing.phase === "verify" ? t("Verifying", "校验中") : installing.phase === "install" ? t("Installing", "安装中") : t("Finishing", "完成中")} ${installing.percent}%` : `${entry.description} · ${entry.publisher} · v${entry.latest}${entry.license ? ` · ${entry.license}` : ""}${entry.permissions.length ? ` · ${t(`${entry.permissions.length} permissions`, `${entry.permissions.length} 项权限`)}` : ""}`}</small></span><button class="plugin-install" disabled={Boolean(storeBusy) || Boolean(installing)} onClick={() => setConsent({ id: entry.id, name: entry.name, version: entry.latest, origin: "marketplace", permissions: entry.permissions })}>{installing ? <LoaderCircle class="loading-spinner" /> : t("Install", "安装")}</button></div>; })())}</div>}
            {storeStatus === "loading" && <p class="plugin-store-note">{t("Looking for plugins…", "正在查找插件…")}</p>}
            {!availablePlugins.length && !communityResults.length && storeStatus === "ready" && <p class="plugin-store-note">{storeQuery.trim() ? t("No plugins match this search.", "没有匹配的插件。") : t("Everything Shun ships with is already installed.", "随 Shun 提供的插件都已安装。")}</p>}
            {storeResults.length < storeTotal && <div class="plugin-store-more"><button disabled={storeLoadingMore} onClick={() => void loadMoreStore()}>{storeLoadingMore ? <LoaderCircle class="loading-spinner" /> : <ChevronDown />}{t("Show more", "显示更多")}</button><small>{t(`${storeResults.length} of ${storeTotal}`, `已显示 ${storeResults.length} / ${storeTotal}`)}</small></div>}
          </section>
        </>}
      </div>
    </div>
    {consent && <div class="plugin-dialog-backdrop" onPointerDown={(event) => { if (event.target === event.currentTarget && !storeBusy) setConsent(null); }}>
      <section class="plugin-dialog" role="dialog" aria-modal="true" aria-label={t(`Install ${consent.name}`, `安装 ${consent.name}`)}>
        <header><span class="plugin-logo plugin" aria-hidden="true"><Puzzle /></span><span><h2>{consent.name}</h2><small>{consent.origin === "marketplace" ? t("From the plugin marketplace", "来自插件商店") : t("Ships with Shun", "随 Shun 提供")}{consent.version ? ` · v${consent.version}` : ""}</small></span><span /><button class="plugin-dialog-close" aria-label={t("Close", "关闭")} onClick={() => setConsent(null)}><X /></button></header>
        <div class="plugin-dialog-body">{consent.permissions.length ? <div class="plugin-permission-list"><b>{t("This plugin asks for", "该插件请求以下权限")}</b>{consent.permissions.map((permission) => <span><code>{permission.id}</code><small>{permission.reason}</small></span>)}</div> : <p>{t("This plugin asks for no access to your workspace.", "该插件不请求访问你的工作区。")}</p>}</div>
        <footer><span /><div class="plugin-dialog-buttons"><button disabled={Boolean(storeBusy)} onClick={() => setConsent(null)}>{t("Cancel", "取消")}</button><button class="plugin-primary" disabled={Boolean(storeBusy)} onClick={() => void confirmConsent()}>{storeBusy ? <LoaderCircle class="loading-spinner" /> : <Download />}{consent.origin === "marketplace" ? t("Install", "安装") : t("Install and enable", "安装并启用")}</button></div></footer>
      </section>
    </div>}
    {skillDialog === "create" && <div class="plugin-dialog-backdrop skill-editor-backdrop"><section class="plugin-dialog skill-editor-dialog" role="dialog" aria-modal="true" aria-label={t("Create Skill", "创建 Skill")}><header><span class="plugin-logo skill-logo"><Puzzle /></span><span><h2>{t("Create Skill", "创建 Skill")}</h2><small>{t("Agent Skills standard · local", "Agent Skills 标准 · 本地")}</small></span><span /><button class="plugin-dialog-close" aria-label={t("Close", "关闭")} onClick={requestCloseSkillDialog}><X /></button></header><div class="plugin-dialog-body skill-form"><label><span>{t("Name", "名称")}</span><input autoFocus value={skillName} placeholder="design-review" onInput={(event) => setSkillName(event.currentTarget.value.toLowerCase())} /><small>{t("Lowercase letters, numbers, and single hyphens.", "使用小写字母、数字和单个连字符。")}</small></label><label><span>{t("Description", "描述")}</span><textarea value={skillDescription} placeholder={t("What it does and when the agent should use it.", "说明它做什么，以及 Agent 应在何时使用。")} onInput={(event) => setSkillDescription(event.currentTarget.value)} /></label><label><span>{t("Instructions", "指令")}</span><textarea class="skill-instructions" value={skillInstructions} placeholder={t("Write the workflow in Markdown…", "用 Markdown 编写工作流程…")} onInput={(event) => setSkillInstructions(event.currentTarget.value)} /></label></div><footer><span /><button class="plugin-primary" disabled={skillBusy || !skillName.trim() || !skillDescription.trim() || !skillInstructions.trim()} onClick={() => void createSkill()}>{skillBusy ? <LoaderCircle class="loading-spinner" /> : <Plus />}{t("Create Skill", "创建 Skill")}</button></footer></section></div>}
    {skillDialog === "install" && <div class="plugin-dialog-backdrop" onPointerDown={(event) => event.target === event.currentTarget && closeSkillDialog()}><section class="plugin-dialog skill-package-dialog" role="dialog" aria-modal="true" aria-label={t("Install Skill package", "安装 Skill Package")} onPointerDown={(event) => event.stopPropagation()}><header><span class="plugin-logo skill-logo"><Download /></span><span><h2>{t("Install Skill package", "安装 Skill Package")}</h2><small>npm · git · local path</small></span><span /><button class="plugin-dialog-close" aria-label={t("Close", "关闭")} onClick={closeSkillDialog}><X /></button></header><div class="plugin-dialog-body skill-form"><label><span>{t("Package source", "Package 来源")}</span><input autoFocus value={skillPackageSource} placeholder="https://github.com/user/agent-skills" onInput={(event) => setSkillPackageSource(event.currentTarget.value)} /></label><div class="skill-security-note"><KeyRound /><span><b>{t("Review third-party Skills before installing.", "安装前请审查第三方 Skill。")}</b><small>{t("Shun exposes only the source’s Skills. Package installation or isolated script dependency preparation may execute third-party package-manager code; Skill scripts themselves are not run during installation.", "Shun 只加载来源中的 Skill。安装 Package 或准备隔离的脚本依赖时可能执行第三方包管理器代码；安装期间不会运行 Skill 脚本本身。")}</small></span></div></div><footer><a href="https://agentskills.io" target="_blank" rel="noreferrer">{t("Agent Skills format", "Agent Skills 格式")}<ExternalLink /></a><button class="plugin-primary" disabled={skillBusy || !skillPackageSource.trim()} onClick={() => void installSkillPackage()}>{skillBusy ? <LoaderCircle class="loading-spinner" /> : <Download />}{t("Install", "安装")}</button></footer></section></div>}
    {skillDialog === "detail" && skillDocument && <div class="plugin-dialog-backdrop skill-editor-backdrop"><section class="plugin-dialog skill-editor-dialog skill-detail-dialog" role="dialog" aria-modal="true" aria-label={skillDocument.skill.name}><header><span class="plugin-logo skill-logo"><Puzzle /></span><span><h2>{skillDocument.skill.name}</h2><small>{skillDocument.skill.origin === "local" ? t("Local Skill", "本地 Skill") : skillDocument.skill.origin === "package" ? skillDocument.skill.packageSource : skillDocument.skill.origin === "project" ? t("Project Skill", "项目 Skill") : t("External Skill", "外部 Skill")}</small></span><span /><button class="plugin-dialog-close" aria-label={t("Close", "关闭")} onClick={requestCloseSkillDialog}><X /></button></header><div class="plugin-dialog-body skill-document"><textarea readOnly={!skillDocument.skill.editable} value={skillContent} onInput={(event) => setSkillContent(event.currentTarget.value)} /><small>{skillDocument.skill.editable ? t("Edit the Agent Skills-compatible SKILL.md directly. The name cannot change in place.", "直接编辑兼容 Agent Skills 的 SKILL.md；名称不能原地修改。") : skillDocument.skill.origin === "package" ? t("Package Skills are read-only. Update or remove the source package instead.", "Package Skill 为只读；请更新或移除来源 Package。") : t("This Skill is managed outside Shun.", "此 Skill 由 Shun 外部管理。")}</small></div><footer><div class="skill-detail-secondary">{skillDocument.skill.filePath && <button onClick={() => void window.shun.openWorkspace(skillDocument.skill.filePath!)}><FolderOpen />{t("Open file", "打开文件")}</button>}{skillDocument.skill.origin === "local" && <button class="skill-remove" disabled={skillBusy} onClick={() => void removeLocalSkill()}><Trash2 />{t("Remove", "移除")}</button>}{skillDocument.skill.origin === "package" && <><button disabled={skillBusy} onClick={() => void updateSkillPackage()}><RotateCcw />{t("Update", "更新")}</button><button class="skill-remove" disabled={skillBusy} onClick={() => void removeSkillPackage()}><Trash2 />{t("Remove package", "移除 Package")}</button></>}</div>{skillDocument.skill.editable && <button class="plugin-primary" disabled={skillBusy || skillContent === skillDocument.content} onClick={() => void saveSkill()}>{skillBusy ? <LoaderCircle class="loading-spinner" /> : <Check />}{t("Save", "保存")}</button>}</footer></section></div>}
    {skillDiscardOpen && <div class="skill-discard-backdrop"><section class="skill-discard-dialog" role="alertdialog" aria-modal="true" aria-labelledby="skill-discard-title" aria-describedby="skill-discard-description"><h3 id="skill-discard-title">{t("Discard unsaved changes?", "放弃未保存的更改？")}</h3><p id="skill-discard-description">{t("Your edits will be lost. This action cannot be undone.", "你的编辑内容将会丢失，且无法恢复。")}</p><footer><button onClick={() => setSkillDiscardOpen(false)}>{t("Keep editing", "继续编辑")}</button><button class="danger" onClick={closeSkillDialog}>{t("Discard", "放弃更改")}</button></footer></section></div>}
    {selected && (() => {
      const installation = findInstallation(selected.id), enabled = Boolean(installation) && installation?.enabled !== false,
        selectedViews = views.filter((view) => view.pluginId === selected.id && view.purpose === "configuration" && view.launch.includes("user")),
        connectionState = connection[selected.id], credentialPlugin = selected.connector.auth === "pat" || selected.connector.auth === "oauth" || selected.connector.auth === "api-key", hostAuthorization = selected.connector.authorizeLabel, localPlugin = selected.connector.auth === "local",
        removable = selected.source !== "builtin",
        hasPluginActions = Boolean(installation) || removable,
        authorizationExpanded = !connectionState?.connected || editingAuthorization === selected.id,
        // Fast Browser Control is optional acceleration for this plugin. A decision
        // service is not a chat provider, so the row reports which service answers,
        // and asks for a credential only when no configured provider already has one.
        fastBrowserChoice = value.computerUseAcceleration?.provider || "auto",
        fastBrowserRoute = decisionRouteForId(fastBrowserChoice),
        fastBrowserHostFor = (routeId: string) => (value.providers || []).find((item) => item.enabled !== false && decisionRouteForEndpoint(item.endpoint)?.id === routeId && String(item.apiKey || "").trim()),
        fastBrowserHost = fastBrowserRoute
          ? fastBrowserHostFor(fastBrowserRoute.id)
          : decisionRouteOrder.map((routeId) => fastBrowserHostFor(routeId)).find((item) => Boolean(item)),
        fastBrowserKey = value.computerUseAcceleration?.apiKey || "",
        fastBrowserOwnEndpoint = value.computerUseAcceleration?.endpoint || "",
        fastBrowserModel = value.computerUseAcceleration?.model || fastBrowserRoute?.model || decisionRoutes.openrouter.model,
        fastBrowserEnabled = value.computerUseAcceleration?.enabled !== false,
        fastBrowserService = fastBrowserRoute ?? (fastBrowserHost ? decisionRouteForEndpoint(fastBrowserHost.endpoint) : undefined),
        fastBrowserReady = Boolean(fastBrowserHost) || Boolean(fastBrowserKey.trim() && (fastBrowserService || fastBrowserOwnEndpoint)),
        connectionDescription = selected.id === "github"
          ? t("Uses the verified GitHub CLI login on this device. Shun never reads or stores its token.", "使用这台设备上已验证的 GitHub CLI 登录；Shun 不读取或保存 Token。")
          : selected.id === "gmail"
            ? hostAuthorization
              ? t("Uses Google desktop OAuth with the Gmail modify scope and Shun's own Google client. OAuth tokens stay encrypted by the operating system; permanent deletion is not exposed.", "使用 Google 桌面 OAuth 和 Gmail modify Scope，并用 Shun 自己的 Google Client 授权；OAuth Token 由操作系统加密保存，且不提供永久删除能力。")
              : t("Uses Google desktop OAuth with the Gmail modify scope. OAuth tokens and client credentials are encrypted by the operating system; permanent deletion is not exposed.", "使用 Google 桌面 OAuth 和 Gmail modify Scope；OAuth Token 与 Client 凭据由操作系统加密保存，且不提供永久删除能力。")
            : selected.id === "browser-use"
              ? t("Uses the Shun Chrome extension to control explicitly claimed tabs with your existing login state, cookies, and extensions.", "通过 Shun Chrome 扩展控制明确认领的标签页，并复用现有登录状态、Cookie 与扩展环境。")
              : selected.id === "ios-simulator"
                ? t("Uses the local Xcode Simulator runtime. Touch input asks macOS for Accessibility permission; no account or credential is required.", "使用本机 Xcode Simulator Runtime；触控操作需要 macOS 辅助功能权限，无需账户或凭据。")
                : selected.id === "computer-use"
                  ? t("Looks at this computer's own screen and acts on it with real clicks and keystrokes. On macOS, macOS asks Shun for Accessibility and Screen Recording permission the first time; no account or credential is required.", "查看这台电脑自身的屏幕，并用真实的点击与按键操作它；在 macOS 上首次使用会请求辅助功能与屏幕录制权限，无需账户或凭据。")
                : selected.id === "godot"
                  ? t("Uses the local Godot 4 editor CLI to inspect projects, check GDScript, and refresh imports. No account or credential is required.", "使用本机 Godot 4 编辑器 CLI 检查项目与 GDScript，并刷新导入资源；无需账户或凭据。")
                  : selected.id === "render"
                    ? t("Uses a Render API key encrypted by the operating system. The plugin does not expose environment variables or secret files.", "使用由操作系统加密保存的 Render API Key；插件不会暴露环境变量或 Secret Files。")
                    : selected.id === "cloudflare"
                      ? t("Uses a scoped Cloudflare API token encrypted by the operating system. Environment variables, bindings, and secret values are removed at the tool boundary.", "使用由操作系统加密保存的 Cloudflare 范围化 Token；环境变量、Bindings 和 Secret 值会在工具边界内剔除。")
                      : selected.id === "figma"
                        ? t("Uses a read-only Figma Personal Access Token. The token is encrypted by the operating system.", "使用只读 Figma Personal Access Token；Token 由操作系统加密保存。")
                        : selected.id === "git-workbench"
                          ? t("Uses the Git executable through bounded read and structured write APIs scoped to the selected task workspace.", "通过限定在当前任务 Workspace 的受限读取 API 与结构化写入 API 使用 Git。")
                          : t("Runs as an isolated local package. Its declared permissions bound the host capabilities it can use.", "作为隔离的本地 Package 运行；它能使用的 Host 能力受已声明权限约束。");
      return <div class="plugin-dialog-backdrop" onPointerDown={(event) => { if (event.target === event.currentTarget) { setPluginActionsOpen(false); setSelectedId(""); } }}>
        <section class="plugin-dialog" role="dialog" aria-modal="true" aria-label={selected.name} onPointerDown={(event) => event.stopPropagation()}>
          <header><PluginLogo plugin={selected} /><span><h2>{selected.name}<em class="plugin-tier">{tierLabel(selected)}</em></h2><small>{selected.publisher} · v{selected.version}{selected.experimental ? ` · ${t("Experimental", "实验性")}` : ""}</small></span><button class="plugin-dialog-close" aria-label={t("Close", "关闭")} onClick={() => { setPluginActionsOpen(false); setSelectedId(""); }}><X /></button></header>
          {!installation ? <div class="plugin-dialog-body"><p>{selected.description}</p>{selected.source === "installed" && <small>{t("This development package is registered with Shun but currently disabled.", "这个开发 Package 已注册到 Shun，但当前未启用。")}</small>}<button class="plugin-primary" onClick={() => install(selected)}>{selected.source === "installed" ? t("Enable", "启用") : t("Install", "安装")}</button></div> : <>
            <div class="plugin-dialog-body">
              {<div class="plugin-connection-row plugin-enabled-row"><span><b>{t("Enabled", "已启用")}</b></span><label class="plugin-switch"><input type="checkbox" aria-label={t(`Enable ${selected.name}`, `启用 ${selected.name}`)} checked={enabled} onChange={(event) => editInstallation(selected.id, (current) => ({ ...current, enabled: event.currentTarget.checked, ...(event.currentTarget.checked && selected.permissions?.length ? { permissions: selected.permissions.map(permission => permission.id) } : {}) }))} /><i /><span>{enabled ? t("On", "已开启") : t("Off", "已关闭")}</span></label></div>}
              {!localPlugin && connectionState?.connected && !authorizationExpanded && <button class="plugin-primary" onClick={() => setEditingAuthorization(selected.id)}>{t("Connection settings", "连接设置")}</button>}
              {authorizationExpanded && selected.id === "browser-use" && connectionState?.connected && <div class="plugin-connection-row plugin-enabled-row"><span><b>{t("Fall back to my Chrome for search", "用我的 Chrome 兜底检索")}</b><small>{t("Public sources cannot reach a company register, a signed-in repository, or an engine that refuses this machine; a few queries then run in your connected Chrome, strongest engine first, and their results are labelled as coming from your session. Off by default. Turn it on only to allow search fallback through your connected browser.", "公开来源到不了企业登记、需登录的资料库、或拒绝本机的搜索引擎；此时会用你已连接的 Chrome 发出少量查询（从最强引擎开始），结果标注来自你的会话。默认关闭；仅在你开启后，允许通过已连接的浏览器兜底检索。")}</small></span><label class="plugin-switch"><input aria-label={t("Fall back to my Chrome for search", "用我的 Chrome 兜底检索")} type="checkbox" checked={value.browserSearchFallback === true} onChange={(event) => update((current) => ({ ...current, browserSearchFallback: event.currentTarget.checked }))} /><i /><span>{value.browserSearchFallback === true ? t("On", "已开启") : t("Off", "已关闭")}</span></label></div>}
              {authorizationExpanded && selected.id === "browser-use" && connectionState?.connected && <div class="plugin-connection-row plugin-enabled-row"><span><b>{t("Fast Browser Control", "快速浏览器控制")}</b><small>{t("A narrow decision model picks one obvious action at a time from a fresh snapshot and hands control back as soon as the next step stops being obvious. It never writes text or invents a URL, it is bounded by a step limit, and it escalates anything that may change external state.", "由一个窄决策模型根据最新快照每次只挑选一个显而易见的操作，一旦下一步不再显而易见就立即交还控制权。它不会自行生成文字或编造网址，受步数上限约束，任何可能改变外部状态的操作都会交回主模型。")}</small><small>{fastBrowserReady ? t(`Ready · ${fastBrowserService?.label || "custom service"} · ${fastBrowserModel}`, `已就绪 · ${fastBrowserService?.label || "自定义服务"} · ${fastBrowserModel}`) : t("Not configured. Browser Use keeps working with the model you selected; fast control is only an optional accelerator, never a requirement.", "未配置。浏览器使用会继续使用你选择的模型；快速控制只是可选的加速层，从来不是必需品。")}</small></span><label class="plugin-switch"><input aria-label={t("Fast Browser Control", "快速浏览器控制")} type="checkbox" checked={fastBrowserEnabled} onChange={(event) => update((current) => ({ ...current, computerUseAcceleration: { ...current.computerUseAcceleration, enabled: event.currentTarget.checked } }))} /><i /><span>{fastBrowserEnabled ? t("On", "已开启") : t("Off", "已关闭")}</span></label></div>}
              {authorizationExpanded && selected.id === "browser-use" && connectionState?.connected && fastBrowserEnabled && <div class="plugin-connection-row plugin-enabled-row"><span><b>{t("Decision service", "决策服务")}</b><small>{t("Which service answers the fast decisions. Auto uses a credential you already configured, preferring OpenRouter, then TypeSafe, then Vercel AI Gateway.", "由哪个服务回答快速决策。自动会优先使用你已配置的凭证，顺序为 OpenRouter、TypeSafe、Vercel AI Gateway。")}</small></span><span class="plugin-select-control"><select aria-label={t("Decision service", "决策服务")} value={fastBrowserChoice} onChange={(event) => update((current) => ({ ...current, computerUseAcceleration: { ...current.computerUseAcceleration, provider: event.currentTarget.value === "auto" ? undefined : event.currentTarget.value } }))}><option value="auto">{t("Auto", "自动")}</option>{Object.values(decisionRoutes).map((route) => <option value={route.id}>{route.label}</option>)}{(value.providers || []).filter((item) => decisionRouteForEndpoint(item.endpoint)).map((item) => <option value={item.id}>{`${item.name}${t(" · this machine", " · 本机配置")}`}</option>)}</select><ChevronDown aria-hidden="true" /></span></div>}
              {authorizationExpanded && selected.id === "browser-use" && connectionState?.connected && fastBrowserEnabled && !fastBrowserHost && fastBrowserService && <label class="plugin-token-field"><span>{fastBrowserService.credentialLabel}</span><input type="password" autocomplete="off" value={fastBrowserKey} placeholder={fastBrowserService.credentialPlaceholder} onInput={(event) => update((current) => ({ ...current, computerUseAcceleration: { ...current.computerUseAcceleration, apiKey: event.currentTarget.value } }))} /><small>{t(`Paste a key from ${fastBrowserService.credentialUrl} to use ${fastBrowserService.label} for fast control. It is stored with your other settings and is never sent anywhere else.`, `在 ${fastBrowserService.credentialUrl} 创建 Key 后粘贴到这里，即可用 ${fastBrowserService.label} 提供快速控制。它与其他设置一起保存，不会发往其他地方。`)}</small></label>}
              {authorizationExpanded && selected.id === "figma" && <label class="plugin-token-field"><span>Personal Access Token</span><input type="password" value={figmaToken} autocomplete="off" placeholder="figd_…" onInput={(event) => { setFigmaToken(event.currentTarget.value); if (connection.figma?.status === "error") setConnection((current) => ({ ...current, figma: { connected: false, status: "disconnected" } })); }} /><small>{connectionState?.connected ? t("Enter a new token only to replace the current connection.", "仅在需要更换当前连接时输入新 Token。") : t("Paste a Figma token, then select Connect. It needs current_user:read and file_content:read; full variables also require file_variables:read and an eligible Enterprise plan.", "粘贴 Figma Token 后点击“连接”。Token 需要 current_user:read 和 file_content:read；完整变量还需要 file_variables:read 和符合条件的 Enterprise 方案。")}</small></label>}
              {authorizationExpanded && selected.id === "gmail" && (hostAuthorization && !gmailOwnClient ? <div class="plugin-token-field"><span>{t("Google account", "Google 账号")}</span><small>{t("Shun authorizes with its own Google client, so there is no client JSON to paste. Select Authorize, then approve the request in your browser.", "Shun 使用自己的 Google Client 授权，无需粘贴 Client JSON；点击“授权”，然后在浏览器中确认即可。")}</small><button type="button" onClick={() => setGmailOwnClient(true)}>{t("Use my own Google OAuth desktop client", "使用我自己的 Google OAuth Desktop Client")}</button></div> : <label class="plugin-token-field"><span>OAuth desktop client JSON</span><textarea value={gmailOAuthClient} autocomplete="off" spellcheck={false} placeholder={'{"installed":{"client_id":"…apps.googleusercontent.com","client_secret":"…"}}'} onInput={(event) => { setGmailOAuthClient(event.currentTarget.value); if (connection.gmail?.status === "error") setConnection((current) => ({ ...current, gmail: { connected: false, status: "disconnected" } })); }} /><small>{connectionState?.connected ? t("Paste a new desktop client JSON only to replace the current Google authorization.", "仅在需要更换当前 Google 授权时粘贴新的 Desktop Client JSON。") : hostAuthorization ? t("Optional. Paste your own desktop client JSON to authorize with it instead of Shun's Google client; leave it empty to use Shun's.", "可选。粘贴你自己的 Desktop Client JSON 以改用你的 Client 授权；留空则使用 Shun 的 Google Client。") : t("Enable the Gmail API in Google Cloud, create an OAuth client with application type Desktop app, paste its downloaded JSON here, then authorize in your browser.", "在 Google Cloud 中启用 Gmail API，创建应用类型为 Desktop app 的 OAuth Client，粘贴下载的 JSON，然后在浏览器中授权。")}</small>{hostAuthorization && <button type="button" onClick={() => setGmailOwnClient(false)}>{t("Use Shun's Google client instead", "改用 Shun 的 Google Client")}</button>}</label>)}
              {authorizationExpanded && selected.id === "render" && <label class="plugin-token-field"><span>API Key</span><input type="password" value={renderApiKey} autocomplete="off" placeholder="rnd_…" onInput={(event) => { setRenderApiKey(event.currentTarget.value); if (connection.render?.status === "error") setConnection((current) => ({ ...current, render: { connected: false, status: "disconnected" } })); }} /><small>{connectionState?.connected ? t("Enter a new API key only to replace the current connection.", "仅在需要更换当前连接时输入新的 API Key。") : t("Create an API key in Render Account Settings, paste it here, then select Connect.", "在 Render Account Settings 中创建 API Key，粘贴到这里后点击“连接”。")}</small></label>}
              {authorizationExpanded && selected.id === "cloudflare" && <label class="plugin-token-field"><span>API Token</span><input type="password" value={cloudflareApiToken} autocomplete="off" placeholder="cfut_…" onInput={(event) => { setCloudflareApiToken(event.currentTarget.value); if (connection.cloudflare?.status === "error") setConnection((current) => ({ ...current, cloudflare: { connected: false, status: "disconnected" } })); }} /><small>{connectionState?.connected ? t("Enter a new API token only to replace the current connection.", "仅在需要更换当前连接时输入新的 API Token。") : t("Create a scoped token with only the account, zone, DNS, Workers, Pages, and cache permissions you need, paste it here, then select Connect.", "创建仅包含所需账户、Zone、DNS、Workers、Pages 和缓存权限的范围化 Token，粘贴到这里后点击“连接”。")}</small></label>}
              {connectionState?.message && (connectionState.status === "error" || connectionState.status === "unavailable") && <div class="plugin-auth-message"><X />{connectionState.message}</div>}
            </div>
            {enabled && !!selectedViews.length && <footer class="plugin-dialog-footer"><div class="plugin-dialog-footer-actions">
              {selectedViews.map((view) => <button class="plugin-primary" onClick={() => openView(view)}><PanelRightOpen />{view.title}</button>)}
            </div></footer>}
            {!localPlugin && (!connectionState?.connected || !credentialPlugin || authorizationExpanded) && <footer>{selected.connector.setupUrl && <a href={selected.connector.setupUrl} target="_blank" rel="noreferrer">{t("Setup guide", "配置指南")}<ExternalLink /></a>}{(!connectionState?.connected || credentialPlugin || selected.id === "browser-use") && <button class="plugin-primary" disabled={connecting === selected.id || !connectionState || (selected.id === "figma" && !figmaToken.trim()) || (selected.id === "gmail" && !gmailOAuthClient.trim() && !hostAuthorization) || (selected.id === "render" && !renderApiKey.trim()) || (selected.id === "cloudflare" && !cloudflareApiToken.trim())} onClick={() => void connect(selected)}>{connecting === selected.id ? <><LoaderCircle class="loading-spinner" />{selected.id === "browser-use" ? t("Opening Chrome…", "正在打开 Chrome…") : selected.id === "gmail" ? t("Waiting for Google…", "正在等待 Google 授权…") : credentialPlugin ? t("Testing connection…", "正在测试连接…") : t("Authorizing…", "授权中…")}</> : <>{selected.id === "browser-use" ? <Cable /> : <KeyRound />}{selected.id === "browser-use" ? connectionState?.connected ? t("Update extension", "更新扩展") : t("Set up Chrome", "设置 Chrome") : connectionState?.connected ? t("Update authorization", "更新授权") : t("Authorize", "授权")}</>}</button>}</footer>}
          </>}
        </section>
      </div>;
    })()}
    {packageRemoval && <div class="skill-discard-backdrop"><section class="skill-discard-dialog" role="alertdialog" aria-modal="true" aria-labelledby="plugin-remove-title" aria-describedby="plugin-remove-description"><h3 id="plugin-remove-title">{t(`Remove ${packageRemoval.name} from Shun?`, `从 Shun 移除 ${packageRemoval.name}？`)}</h3><p id="plugin-remove-description">{t("Its registered package copy and development-source link will be removed. The original workspace files will stay on disk.", "将删除它在 Shun 中注册的 Package 副本和开发源关联；原始 Workspace 文件仍保留在磁盘上。")}</p><footer><button disabled={connecting === packageRemoval.id} onClick={() => setPackageRemoval(null)}>{t("Cancel", "取消")}</button><button class="danger" disabled={connecting === packageRemoval.id} onClick={() => void removePluginPackage()}>{connecting === packageRemoval.id ? t("Removing…", "正在移除…") : t("Remove", "移除")}</button></footer></section></div>}
  </>;
}

function PluginLogo({ plugin, large = false }: { plugin: PluginState; large?: boolean }) {
  return <span class={`plugin-logo ${plugin.icon} ${large ? "large" : ""}`} aria-hidden="true">
    <PluginLogoGlyph icon={plugin.icon} iconUrl={plugin.iconUrl} />
  </span>;
}

function PluginLogoGlyph({ icon, iconUrl }: { icon: PluginState["icon"]; iconUrl?: string }) {
  if (iconUrl) return <img class="plugin-custom-icon" src={iconUrl} alt="" />;
  if (icon === "github") return <GithubLogo />;
  if (icon === "figma") return <span class="figma-glyph"><i /><i /><i /><i /><i /></span>;
  if (icon === "gmail") return <GmailLogo />;
  if (icon === "chrome") return <span class="chrome-glyph"><i /></span>;
  if (icon === "ios") return <IosSimulatorLogo />;
  if (icon === "desktop") return <DesktopLogo />;
  if (icon === "godot") return <GodotLogo />;
  if (icon === "render") return <RenderLogo />;
  if (icon === "cloudflare") return <CloudflareLogo />;
  if (icon === "git") return <GitBranch />;
  return <Puzzle />;
}

function GithubLogo() {
  return <svg class="github-glyph" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .7a11.5 11.5 0 0 0-3.64 22.4c.58.1.79-.25.79-.56v-2.23c-3.22.7-3.9-1.37-3.9-1.37-.52-1.34-1.29-1.69-1.29-1.69-1.05-.72.08-.7.08-.7 1.17.08 1.78 1.2 1.78 1.2 1.04 1.77 2.72 1.26 3.38.96.1-.75.4-1.26.74-1.55-2.57-.29-5.27-1.29-5.27-5.69 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.47.11-3.05 0 0 .97-.31 3.16 1.18A11 11 0 0 1 12 6.13c.98 0 1.95.13 2.86.39 2.2-1.49 3.16-1.18 3.16-1.18.63 1.58.23 2.76.11 3.05.74.81 1.19 1.83 1.19 3.09 0 4.42-2.71 5.39-5.29 5.68.42.36.79 1.06.79 2.14v3.24c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .7Z" /></svg>;
}

function GmailLogo() {
  return <svg class="gmail-glyph" viewBox="0 0 512 512" aria-hidden="true">
    <path fill="#4285f4" d="M34.9 448h81.5V250.2L0 163v250.2C0 432.5 15.7 448 34.9 448Z" />
    <path fill="#34a853" d="M395.6 448h81.5c19.3 0 34.9-15.7 34.9-34.9V163l-116.4 87.3Z" />
    <path fill="#fbbc04" d="M395.6 99v151.3L512 163v-46.5c0-43.2-49.3-67.8-83.8-41.9Z" />
    <path fill="#ea4335" d="M116.4 250.2V99L256 203.7 395.6 99v151.3L256 355Z" />
    <path fill="#c5221f" d="M0 116.4V163l116.4 87.3V99L83.8 74.5C49.2 48.6 0 73.2 0 116.4Z" />
  </svg>;
}

function IosSimulatorLogo() {
  return <svg class="ios-simulator-glyph" viewBox="0 0 32 32" aria-hidden="true">
    <defs><linearGradient id="simulator-icon-gradient" x1="5" y1="3" x2="27" y2="29" gradientUnits="userSpaceOnUse"><stop stop-color="#66c7ff" /><stop offset=".48" stop-color="#147ce5" /><stop offset="1" stop-color="#3157c8" /></linearGradient></defs>
    <rect x="2" y="2" width="28" height="28" rx="7" fill="url(#simulator-icon-gradient)" />
    <path d="M8 2v28M16 2v28M24 2v28M2 9h28M2 16h28M2 23h28" stroke="#d9f3ff" stroke-width=".55" opacity=".3" />
    <rect x="7.2" y="7.2" width="13.8" height="18.6" rx="3" fill="#0871d0" stroke="#fff" stroke-width="1.45" />
    <rect x="9.1" y="9.6" width="10" height="12.8" rx="1" fill="#88d8ff" fill-opacity=".48" />
    <path d="M12.4 23.8h3.4" stroke="#fff" stroke-width="1.15" stroke-linecap="round" />
    <rect x="18.1" y="5.1" width="7.2" height="15.2" rx="2" fill="#175faf" stroke="#fff" stroke-width="1.25" />
    <rect x="19.5" y="7.2" width="4.4" height="9.7" rx=".6" fill="#8de0ff" fill-opacity=".55" />
    <circle cx="21.7" cy="18.5" r=".65" fill="#fff" />
  </svg>;
}

function DesktopLogo() {
  return <svg class="desktop-glyph" viewBox="0 0 24 24" aria-hidden="true">
    <rect x="1.5" y="3.5" width="21" height="14" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.6" />
    <path d="M9 20.5h6M12 17.5v3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
    <path d="M8.2 9.1l6.8 2.6-2.9 1.2-1.2 2.9-2.7-6.7Z" fill="currentColor" />
  </svg>;
}

function GodotLogo() {
  return <svg class="godot-glyph" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M9.56.683c-1.096.244-2.181.583-3.198 1.095.023.898.081 1.758.199 2.632-.395.253-.81.47-1.178.766-.375.288-.758.564-1.097.901-.678-.448-1.396-.869-2.135-1.241C1.353 5.693.608 6.619 0 7.655c.458.741.936 1.435 1.452 2.094h.014v6.357l3.931.379c.204.02.364.184.378.389l.12 1.72 3.399.242.234-1.587a.42.42 0 0 1 .415-.358h4.111a.42.42 0 0 1 .415.358l.234 1.587 3.399-.242.12-1.72a.42.42 0 0 1 .378-.389l3.93-.379V9.75h.014c.516-.659.994-1.353 1.452-2.094-.608-1.036-1.354-1.961-2.151-2.819-.739.372-1.457.793-2.135 1.241-.339-.337-.721-.613-1.096-.901-.369-.296-.784-.513-1.178-.766.117-.874.175-1.734.199-2.632-1.017-.512-2.101-.851-3.198-1.095-.438.736-.838 1.533-1.187 2.312-.414-.069-.829-.094-1.246-.099h-.016c-.417.005-.832.03-1.246.099-.349-.779-.749-1.576-1.188-2.312Zm-3.083 9.306a2.348 2.348 0 1 1 0 4.696 2.348 2.348 0 0 1 0-4.696Zm11.049 0a2.348 2.348 0 1 1 0 4.696 2.348 2.348 0 0 1 0-4.696Zm-10.824.93a1.559 1.559 0 1 0 0 3.117 1.559 1.559 0 0 0 0-3.117Zm10.598 0a1.559 1.559 0 1 0 0 3.117 1.559 1.559 0 0 0 0-3.117Zm-5.299.453c.417 0 .757.308.757.687v2.162c0 .379-.339.687-.757.687s-.756-.308-.756-.687v-2.162c0-.379.339-.687.756-.687ZM1.46 16.946c.002.377.006.789.006.871 0 3.701 4.694 5.48 10.527 5.501h.014c5.832-.02 10.526-1.799 10.526-5.5 0-.084.005-.495.007-.872l-3.502.338-.121 1.729a.421.421 0 0 1-.389.39l-4.181.296a.42.42 0 0 1-.415-.358l-.238-1.614h-3.386l-.238 1.614a.419.419 0 0 1-.445.357l-4.151-.296a.421.421 0 0 1-.389-.389l-.12-1.729-3.505-.338Z" /></svg>;
}

function RenderLogo() {
  return <svg class="render-glyph" viewBox="206 194 400 400" fill="currentColor" aria-hidden="true">
    <path d="M605.28 288.733C605.221 287.368 605.102 286.033 604.984 284.668C604.954 284.342 604.954 283.986 604.894 283.659C604.805 282.829 604.687 282.027 604.568 281.197C604.449 280.336 604.36 279.506 604.241 278.675C604.152 278.082 604.034 277.488 603.915 276.924C603.737 275.886 603.559 274.818 603.351 273.78C603.173 272.949 602.965 272.148 602.787 271.317C602.609 270.516 602.431 269.745 602.253 268.944C602.045 268.113 601.778 267.312 601.54 266.481C601.333 265.71 601.125 264.968 600.887 264.197C600.62 263.366 600.323 262.535 600.027 261.704C599.789 260.992 599.552 260.28 599.314 259.568C598.928 258.53 598.513 257.521 598.127 256.512C597.919 256.008 597.741 255.533 597.533 255.029C597.058 253.931 596.584 252.863 596.079 251.795C595.901 251.409 595.723 250.994 595.545 250.608C595.07 249.599 594.535 248.62 594.031 247.641C593.793 247.196 593.586 246.751 593.348 246.306C592.755 245.208 592.102 244.111 591.478 243.043C591.3 242.746 591.152 242.449 590.974 242.153C590.291 241.025 589.579 239.927 588.837 238.83C588.688 238.592 588.54 238.355 588.391 238.118C587.501 236.812 586.581 235.507 585.631 234.231C584.741 233.044 583.82 231.857 582.871 230.7C582.811 230.611 582.752 230.522 582.663 230.433C564.319 208.211 536.626 194.089 505.609 194.059V194L505.52 194.059H505.549C496.942 194.059 488.571 195.157 480.587 197.204C475.808 198.421 471.148 200.023 466.666 201.892C465.182 202.515 463.698 203.197 462.243 203.88C432.769 218.061 411.398 246.306 406.679 279.891H406.62C404.542 294.281 400.119 307.899 393.827 320.419H394.035C372.129 363.854 327.132 393.671 275.129 393.671C251.918 393.671 230.131 387.738 211.135 377.324C208.909 376.107 206.208 377.71 206.208 380.231V393.671H206V593.254H405.7V493.448H405.907V443.545C405.907 415.982 428.258 393.642 455.832 393.642H505.757C514.305 393.642 522.587 392.544 530.512 390.497C535.291 389.251 539.951 387.678 544.433 385.809C545.917 385.186 547.401 384.504 548.855 383.821C579.398 369.106 601.303 339.288 604.894 304.071C605.221 300.719 605.399 297.307 605.399 293.865C605.399 292.145 605.369 290.424 605.28 288.733Z" />
  </svg>;
}

function CloudflareLogo() {
  return <svg class="cloudflare-glyph" viewBox="0 0 209.51 94.74" aria-hidden="true">
    <path fill="#f4801f" d="M143.05 93.42l1.07-3.71c1.27-4.41.8-8.48-1.34-11.48-2-2.76-5.26-4.38-9.25-4.57L58 72.7a1.47 1.47 0 0 1-1.35-2 2 2 0 0 1 1.75-1.34l76.26-1c9-.41 18.84-7.75 22.27-16.71l4.34-11.36a2.68 2.68 0 0 0 .18-1 3.31 3.31 0 0 0-.06-.54 49.67 49.67 0 0 0-95.49-5.14 22.35 22.35 0 0 0-35 23.42A31.73 31.73 0 0 0 .34 93.45a1.47 1.47 0 0 0 1.45 1.27l139.49 0a1.83 1.83 0 0 0 1.77-1.3Z" />
    <path fill="#f9ab41" d="M168.22 41.15q-1 0-2.1.06a.88.88 0 0 0-.32.07 1.17 1.17 0 0 0-.76.8l-3 10.26c-1.28 4.41-.81 8.48 1.34 11.48a11.65 11.65 0 0 0 9.24 4.57l16.11 1a1.44 1.44 0 0 1 1.14.62 1.5 1.5 0 0 1 .17 1.37 2 2 0 0 1-1.75 1.34l-16.73 1c-9.09.42-18.88 7.75-22.31 16.7l-1.21 3.16a.9.9 0 0 0 .79 1.22h57.63a1.55 1.55 0 0 0 1.54-1.17 41.34 41.34 0 0 0-39.76-52.48Z" />
  </svg>;
}

function relative(time: number, language: UiLanguage = "en") {
  const seconds = Math.max(0, (Date.now() - time) / 1000);
  return seconds < 60
    ? language === "zh" ? "现在" : "Now"
    : seconds < 3600
      ? `${Math.floor(seconds / 60)}m`
      : seconds < 86400
        ? `${Math.floor(seconds / 3600)}h`
        : `${Math.floor(seconds / 86400)}d`;
}
function taskGroups(tasks: Task[], runningTasks: Record<string, string>) {
  const groups = new Map<string, Task[]>();
  for (const task of tasks.filter(item => !item.purpose))
    groups.set(task.workspace, [...(groups.get(task.workspace) || []), task]);
  const ranked = [...groups]
      .filter(([workspace]) => workspace)
      .sort(
        (a, b) =>
          Math.max(...b[1].map((task) => sidebarTaskRecency(task, runningTasks))) -
          Math.max(...a[1].map((task) => sidebarTaskRecency(task, runningTasks))),
      )
      .map(([workspace, tasks]) => ({ workspace, tasks })),
    loose = groups.get("");
  return loose ? [...ranked, { workspace: "", tasks: loose }] : ranked;
}
/** Recents are the long tail of standalone work and page by 50; a project stays a short, scannable list. */
const recentsTaskPageSize = 50,
  workspaceTaskPageSize = 5;
function sidebarTaskPageSize(workspace: string) { return workspace ? workspaceTaskPageSize : recentsTaskPageSize; }
function sidebarTaskGroupKey(workspace: string, archived: boolean) { return `${archived ? 'archived' : 'active'}:${workspace || 'recents'}`; }
function turnTools(turn: Turn) {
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
/** A conversation's activity log, read from the store when a reader needs it. */
async function withTimeline(task: Task): Promise<Task> {
  const timelines = await window.shun.taskTimeline(task.id);
  if (!Object.keys(timelines).length) return task;
  return { ...task, turns: task.turns.map((turn) => timelines[turn.id] ? { ...turn, timeline: timelines[turn.id] } : turn) };
}

/**
 * One task as the store holds it: its tools live in the timeline it is read from, so the
 * separate copy of them is not kept a second time.
 *
 * The reading is remembered against the task it was taken from, which is what lets a save
 * tell a task that changed from one that did not: the same object comes back for an
 * unchanged task, and a changed one is a new object with a new reading.
 */
function storedTask(task: Task): Task {
  const remembered = storedTasks.get(task)
  if (remembered) return remembered
  const turns = task.conversationSource === 'service' ? [] : task.turns.map((turn) =>
    turn.timeline?.some((entry) => entry.type === "tool")
      ? { ...turn, tools: undefined }
      : turn,
  )
  const stored = turns.every((turn, index) => turn === task.turns[index]) ? task : { ...task, turns }
  storedTasks.set(task, stored)
  return stored
}
const storedTasks = new WeakMap<Task, Task>()
function stateForStorage(
  settings: Settings,
  tasks: Task[],
  currentId: string,
): SavedState {
  const persistedTasks = keepCurrentDraft(tasks, currentId, hasTaskContent).map(storedTask);
  return {
    settings: { ...settings, autoCompact: true },
    currentId: persistedTasks.some((task) => task.id === currentId)
      ? currentId
      : persistedTasks[0]?.id || "",
    tasks: persistedTasks,
  };
}
function changedFiles(turns: Turn[]) {
  const files = new Set<string>();
  for (const turn of turns)
    for (const tool of turnTools(turn))
      if (tool.state === "done" && ["write", "edit"].includes(tool.name))
        try {
          const path = JSON.parse(tool.input).path;
          if (path) files.add(path);
        } catch {}
  return [...files];
}
function changedDiffs(turns: Turn[]) {
  return turns.flatMap((turn) =>
    turnTools(turn)
      .filter(
        (tool) =>
          tool.state === "done" &&
          ["write", "edit"].includes(tool.name) &&
          tool.diff,
      )
      .map((tool) => tool.diff!),
  );
}
function webHistory(turns: Turn[]) {
  const discovered = new Set<string>(),
    opened = new Set<string>(),
    sources = new Map<string, NonNullable<ToolEvent["source"]>>();
  for (const turn of turns)
    for (const tool of turnTools(turn))
      if (tool.state === "done") {
        const input = parseJson(tool.input),
          output = parseJson(tool.output);
        if (tool.name === "web_search")
          for (const result of output.results || [])
            if (result.url) discovered.add(String(result.url));
        if (tool.name === "web_read" && (tool.source || (output.ok === true && String(output.content || "").trim()))) {
          const source = tool.source || {
            requestedUrl: webReadUrl(input),
            finalUrl: String(output.final_url || webReadUrl(input)),
            title: String(output.title || output.final_url || webReadUrl(input)),
            contentType: String(output.content_type || ""),
            fetchMethod: String(output.fetch_method || ""),
            ...(Number(output.pages) ? { pages: Number(output.pages) } : {}),
          };
          if (isSoftNotFoundSource(source)) continue;
          if (source.finalUrl) sources.set(source.finalUrl, source);
          for (const url of [source.requestedUrl, source.finalUrl])
            if (url) discovered.add(String(url));
          // Redirect aliases are discovery paths to one parsed document, not
          // separate opened sources. Persist only the canonical final receipt.
          if (source.finalUrl) opened.add(String(source.finalUrl));
        }
      }
  return { discoveredUrls: [...discovered], openedUrls: [...opened], sources: [...sources.values()] };
}
function resumeHistory(
  turns: Turn[],
): NonNullable<import("../../shared").AgentRequest["resume"]> {
  const progress = [...turns].reverse().find((turn) => turn.progress)?.progress;
  const stage =
    progress?.stage === "implementation" || progress?.stage === "verification"
      ? progress.stage
      : "inspection";
  const changedFiles = new Set<string>(),
    scratchArtifacts = new Set<string>(),
    inspected = new Map<
      string,
      { path: string; output: string; offset: number; limit: number }
    >(),
    recentToolResults = new Map<
      string,
      { name: string; input: string; output: string; state: "done" | "error" }
    >();
  for (const turn of turns)
    for (const tool of turnTools(turn))
      if (tool.state === "done" || tool.state === "error") {
        const input = parseJson(tool.input),
          path = String(input.path || "");
        if (
          tool.state === "done" &&
          path &&
          (tool.name === "write" || tool.name === "edit" || tool.name === "edit_lines" || tool.name === "replace_all")
        ) {
          if (
            tool.name === "write" &&
            isAgentScratchPath(path) &&
            /@@ -0,0 \+\d+/.test(tool.diff || "")
          )
            scratchArtifacts.add(path);
          else changedFiles.add(path);
          for (const [key, item] of inspected)
            if (item.path === path) inspected.delete(key);
        }
        if (
          tool.state === "done" &&
          path &&
          tool.name === "read" &&
          tool.output
        ) {
          const offset = Math.max(1, Math.floor(Number(input.offset) || 1)),
            limit = Math.min(
              Math.max(1, Math.floor(Number(input.limit) || 300)),
              800,
            ),
            key = `${path}\0${offset}\0${limit}`;
          // Successful reads survive retry. A later write/edit to the same path
          // invalidates them above, so unchanged ranges can be reused safely.
          inspected.delete(key);
          const output = tool.output
            .replace(/^(?:Cached inspection \(unchanged\):\s*)+/i, "")
            .replace(
              /\nUse a different line range only if a specific omitted detail is required\.\s*$/i,
              "",
            );
          const firstLine = Number(output.match(/^(\d+):/m)?.[1] || offset);
          // Ignore legacy cache entries whose displayed line numbers contradict
          // their requested range. Earlier builds could attach a whole-file cache
          // to an arbitrary offset; carrying it forward hides the required source.
          if (offset > 1 && firstLine < offset) continue;
          inspected.set(key, {
            path,
            offset,
            limit,
            output: output.slice(0, 20_000),
          });
        }
        if (tool.output && (tool.state === "error" || isShellTool(tool))) {
          const key = `${tool.name}\0${tool.input}`,
            existing = recentToolResults.get(key);
          if (
            tool.state === "error" &&
            existing?.state === "done" &&
            /already succeeded|blocked exact retry/i.test(tool.output)
          )
            continue;
          recentToolResults.delete(key);
          recentToolResults.set(key, {
            name: tool.name,
            input: tool.input,
            output: compactResumeToolOutput(tool.output),
            state: tool.state,
          });
        }
      }
  const providerFailure = latestProviderFailure(turns);
  if (providerFailure)
    recentToolResults.set("provider\0latest", {
      name: "provider",
      input: "{}",
      output: providerFailure.slice(-1_500),
      state: "error",
    });
  const snapshots = [...inspected.values()],
    prioritized = snapshots.filter((item) => changedFiles.has(item.path)),
    recent = [...snapshots]
      .reverse()
      .filter((item) => !changedFiles.has(item.path));
  return {
    stage,
    changedFiles: [...changedFiles],
    scratchArtifacts: [...scratchArtifacts],
    inspected: [...prioritized, ...recent].slice(0, 12),
    recentToolResults: [...recentToolResults.values()].slice(-48),
  };
}
function isAgentScratchPath(path: string) {
  return /(?:^|\/)(?:\.claude\/scratchpad|\.codex(?:\/|$)|\.shun\/scratch)(?:\/|$)/i.test(
    path.replace(/\\/g, "/"),
  );
}
function parseJson(value?: string) {
  try {
    return JSON.parse(value || "{}");
  } catch {
    return {};
  }
}
function isDiffProtocol(line: string) {
  return (
    line.startsWith("diff --git ") ||
    line.startsWith("Index: ") ||
    line.startsWith("index ") ||
    line.startsWith("--- ") ||
    line.startsWith("+++ ") ||
    line.startsWith("@@") ||
    /^(?:new|deleted) file mode /.test(line) ||
    /^(?:old|new) mode /.test(line) ||
    /^(?:similarity|dissimilarity) index /.test(line) ||
    /^(?:rename|copy) (?:from|to) /.test(line) ||
    /^Binary files .+ differ$/.test(line) ||
    /^={8,}\s*$/.test(line)
  );
}
function splitDiff(text: string) {
  const chunks: string[][] = [];
  let lines: string[] = [],
    hasNew = false;
  for (const line of text.split("\n")) {
    const boundary =
      line.startsWith("diff --git ") ||
      line.startsWith("Index: ") ||
      (line.startsWith("--- ") && hasNew);
    if (boundary && lines.length) {
      chunks.push(lines);
      lines = [];
      hasNew = false;
    }
    lines.push(line);
    if (line.startsWith("+++ ")) hasNew = true;
  }
  if (lines.length) chunks.push(lines);
  return chunks
    .filter((lines) =>
      lines.some((line) => line.startsWith("+") || line.startsWith("-")),
    )
    .map((lines, i) => {
      let path = "";
      for (const line of lines) {
        if (line.startsWith("Index: ")) path = line.slice(7).trim();
        else if (line.startsWith("diff --git "))
          path = line.match(/ b\/(.+)$/)?.[1] || path;
        else if (line.startsWith("+++ ") && !line.startsWith("+++ /dev/null"))
          path = line.slice(4).trim().split(/\s/)[0].replace(/^b\//, "");
        else if (
          line.startsWith("--- ") &&
          !line.startsWith("--- /dev/null") &&
          !path
        )
          path = line.slice(4).trim().split(/\s/)[0].replace(/^a\//, "");
      }
      const additions = lines.filter(
          (line) => line.startsWith("+") && !line.startsWith("+++"),
        ).length,
        deletions = lines.filter(
          (line) => line.startsWith("-") && !line.startsWith("---"),
        ).length,
        display = lines.filter((line) => !isDiffProtocol(line));
      while (display[0] === "") display.shift();
      while (display.at(-1) === "") display.pop();
      return {
        path: path || `Change ${i + 1}`,
        additions,
        deletions,
        text: display.join("\n"),
      };
    });
}
function applyPending(tasks: Task[], pending: Map<string, string>) {
  if (!pending.size) return tasks;
  return tasks.map((task) => {
    let changed = false;
    const turns = task.conversationSource === 'service' ? [] : task.turns.map((turn) => {
      const text = pending.get(turn.id);
      if (!text) return turn;
      changed = true;
      return applyEvent(turn, { id: turn.id, type: "delta", text });
    });
    return changed ? { ...task, turns, updatedAt: Date.now() } : task;
  });
}
function applyBufferedEvents(tasks: Task[], events: AgentEvent[]) {
  if (!events.length) return tasks;
  const byRun = new Map<string, AgentEvent[]>();
  for (const event of events) byRun.set(event.id, [...(byRun.get(event.id) || []), event]);
  return tasks.map((task) => {
    let changed = false;
    const turns = task.conversationSource === 'service' ? [] : task.turns.map((turn) => {
      const updates = byRun.get(turn.id);
      if (!updates?.length) return turn;
      changed = true;
      return updates.reduce(applyEvent, turn);
    });
    return changed ? { ...task, turns, updatedAt: Date.now() } : task;
  });
}
function applyEvent(turn: Turn, event: AgentEvent): Turn {
  const now = Date.now();
  if (event.type === "delta") {
    const current = settleTurnCompaction(turn),
      text = event.text || "";
    return {
      ...current,
      content: current.content + text,
      timeline: appendText(current.timeline, text),
      lastActivityAt: now,
    };
  }
  if (event.type === "phase")
    return { ...settleTurnCompaction(turn), phase: event.text || "Thinking", lastActivityAt: now };
  if (event.type === "progress" && event.progress)
    return {
      ...settleTurnCompaction(turn),
      progress: event.progress,
      phase:
        event.progress.state === "complete"
          ? ""
          : sentence(event.progress.stage),
      lastActivityAt: now,
    };
  if (event.type === "reasoning")
    return { ...settleTurnCompaction(turn), phase: "Thinking", lastActivityAt: now };
  if (event.type === "context" && event.context)
    return {
      ...turn,
      contextUsage: event.context,
      timeline: upsertContext(turn.timeline, event.context),
      lastActivityAt: now,
    };
  if (event.type === "tool" && event.tool)
    return {
      ...settleTurnCompaction(turn),
      tools: [
        ...turnTools(turn).filter((x) => x.id !== event.tool!.id),
        event.tool,
      ],
      timeline: upsertTool(turn.timeline, event.tool),
      lastActivityAt: now,
      lastProgressAt: now,
    };
  if (event.type === "cancelled")
    return {
      ...turn,
      phase: "",
      progress: undefined,
      lastActivityAt: now,
      completedAt: now,
    };
  if (event.type === "error") {
    const text = `Error: ${event.text || "The run failed."}`;
    return {
      ...turn,
      content: turn.content ? `${turn.content}\n\n${text}` : text,
      timeline: appendText(turn.timeline, text),
      phase: "",
      error: true,
      lastActivityAt: now,
      completedAt: now,
    };
  }
  return { ...turn, phase: "", lastActivityAt: now, completedAt: now };
}
function appendText(timeline: Turn["timeline"] = [], text: string) {
  if (!text) return timeline;
  const next = [...timeline],
    last = next.at(-1);
  if (last?.type === "text")
    next[next.length - 1] = { type: "text", text: last.text + text };
  else next.push({ type: "text", text });
  return next;
}
function upsertTool(timeline: Turn["timeline"] = [], tool: ToolEvent) {
  const index = timeline.findIndex(
    (x) => x.type === "tool" && x.tool.id === tool.id,
  );
  if (index < 0) return [...timeline, { type: "tool" as const, tool }];
  const next = [...timeline];
  next[index] = { type: "tool", tool };
  return next;
}
function ContextNotice({
  value,
  language,
}: {
  value: NonNullable<Turn["contextUsage"]>;
  language: UiLanguage;
}) {
  if (value.state === 'ready') return null;
  return (
    <div class={`context-notice ${value.state}`}>
      <span>
        {language === "zh"
          ? value.state === "compacting"
            ? "正在压缩上下文…"
            : "上下文已压缩"
          : value.state === "compacting"
            ? "Compacting context…"
            : "Context compacted"}
      </span>
    </div>
  );
}
function ContextMeter({
  value,
  modelWindow,
  maxOutputTokens,
  language,
}: {
  value?: NonNullable<Turn["contextUsage"]>;
  modelWindow: number;
  maxOutputTokens: number;
  language: UiLanguage;
}) {
  const zh = language === "zh",
    configuredOutput = Math.min(
      Math.max(1, maxOutputTokens),
      modelWindow / 2,
    ),
    initialBudgetTokens = Math.max(
      2_000,
      modelWindow - configuredOutput - 4_096,
    ),
    [open, setOpen] = useState(false),
    root = useRef<HTMLDivElement>(null),
    used = value ? contextTokens(value) : 0,
    budget = value?.budgetTokens ||
      (value ? Math.ceil(value.budgetCharacters / 2.5) : initialBudgetTokens),
    percent = Math.min(100, Math.round((used / Math.max(1, budget)) * 100)),
    previousPercent = useRef(percent),
    previousAngle = previousPercent.current * 3.6,
    remaining = Math.max(0, budget - used),
    breakdown = value?.breakdown,
    // The MCP bridge row only appears when this session has a bridge: without
    // configured MCP servers a permanent 0 reports nothing about the context.
    breakdownRows = [
      [zh ? "系统提示词" : "System prompt", breakdown?.systemTokens, "system"],
      [zh ? "工具" : "Tools", breakdown?.toolTokens, "tools"],
      ...(breakdown && breakdown.mcpTokens > 0
        ? ([[zh ? "MCP 桥接" : "MCP bridge", breakdown.mcpTokens, "mcp"]] as const)
        : []),
      [zh ? "对话" : "Conversation", breakdown?.conversationTokens, "conversation"],
    ] as const;
  useEffect(() => {
    previousPercent.current = percent;
  }, [percent]);
  useEffect(() => {
    if (!open) return;
    const pointer = (event: PointerEvent) => {
        if (!root.current?.contains(event.target as Node)) setOpen(false);
      },
      key = (event: KeyboardEvent) => {
        if (event.key === "Escape") setOpen(false);
      };
    addEventListener("pointerdown", pointer);
    addEventListener("keydown", key);
    return () => {
      removeEventListener("pointerdown", pointer);
      removeEventListener("keydown", key);
    };
  }, [open]);
  return (
    <div class="context-meter-wrap" ref={root}>
      <button
        type="button"
        class="context-meter"
        aria-label={zh ? "查看上下文用量" : "Show context usage"}
        aria-expanded={open}
        onClick={() => setOpen((x) => !x)}
      >
        <span
          key={`context-ring-${used}-${budget}`}
          class="context-ring"
          style={{
            "--usage-from": `${previousAngle}deg`,
            "--usage-target": `${percent * 3.6}deg`,
          }}
        />
        <small key={`context-value-${used}-${budget}`}>
          {compactCount(used)} / {compactCount(budget)}
        </small>
      </button>
      {open && (
        <div class="context-popover" role="dialog" aria-label={zh ? "上下文用量" : "Context usage"}>
          <header>
            <span>{zh ? "上下文" : "Context"}</span>
            <em>{value?.exactTokens ? (zh ? "总量准确" : "Total exact") : (zh ? "估算" : "Estimated")}</em>
          </header>
          <strong>
            {compactCount(used)} <small>/ {compactCount(budget)} tokens</small>
          </strong>
          <div class="context-progress">
            <i style={{ width: `${percent}%` }} />
          </div>
          <dl>
            <div>
              <dt>{zh ? "已使用" : "Used"}</dt>
              <dd>
                {compactCount(used)} tokens
              </dd>
            </div>
            <div>
              <dt>{zh ? "可用" : "Available"}</dt>
              <dd>{compactCount(remaining)} {zh ? "tokens 可用" : "tokens left"}</dd>
            </div>
            <div>
              <dt>{zh ? "输出上限" : "Output limit"}</dt>
              <dd>{compactCount(maxOutputTokens)} tokens</dd>
            </div>
            <div>
              <dt>{zh ? "模型窗口" : "Model window"}</dt>
              <dd>{compactCount(modelWindow)} tokens</dd>
            </div>
          </dl>
          <section class="context-breakdown" aria-label={zh ? "上下文构成估算" : "Estimated context breakdown"}>
            <div class="context-breakdown-heading">
              <span>{zh ? "构成" : "Breakdown"}</span>
              <small title={breakdown
                ? (zh ? "根据当前系统提示词和工具定义估算" : "Estimated from the active system prompt and tool schemas")
                : (zh ? "旧任务将在下一次模型请求后更新" : "Legacy usage updates after the next model request")}
              >{breakdown ? (zh ? "估算" : "Estimated") : (zh ? "待更新" : "Pending")}</small>
            </div>
            <ul>
              {breakdownRows.map(([label, tokens, kind]) => (
                <li class={`context-breakdown-${kind}`} key={kind}>
                  <span><i />{label}</span>
                  <strong class={tokens == null ? "missing" : undefined}>{tokens == null ? "—" : compactCount(tokens)}</strong>
                </li>
              ))}
            </ul>
          </section>
        </div>
      )}
    </div>
  );
}
function compactCount(value: number) {
  return value >= 1_000_000
    ? `${(value / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`
    : value >= 1000
    ? `${(value / 1000).toFixed(1).replace(/\.0$/, "")}K`
    : String(value);
}
function thinkingLabel(phase: string, language: UiLanguage) {
  return /^(?:Thinking|Working)$/.test(phase)
    ? language === "zh"
      ? "思考中"
      : "Thinking"
    : phase.replace(/\.*$/, "");
}
function useElapsedClock(active: boolean) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}
function formatElapsed(milliseconds: number) {
  const seconds = Math.max(0, Math.floor(milliseconds / 1000)),
    minutes = Math.floor(seconds / 60);
  return minutes ? `${minutes}m ${seconds % 60}s` : `${seconds}s`;
}
function sentence(value: string) {
  return value ? value[0].toUpperCase() + value.slice(1) : value;
}

/**
 * Every fan-out shown in one card, merged: a turn can open more than one, and what the person
 * is watching is the work, not which tool call opened it. The clock runs from the earliest
 * start, and the card is still running while any line is.
 */
function mergeFanouts(fanouts: FanoutProgress[]) {
  if (!fanouts.length) return undefined;
  if (fanouts.length === 1) return fanouts[0];
  const lines = fanouts.flatMap((fanout) => fanout.lines),
    finished = fanouts.map((fanout) => fanout.finishedAt || 0);
  return {
    ...(fanouts.every((fanout) => fanout.unit === fanouts[0].unit) ? { unit: fanouts[0].unit } : {}),
    startedAt: Math.min(...fanouts.map((fanout) => fanout.startedAt)),
    ...(fanouts.some((fanout) => fanout.running) ? {} : { finishedAt: Math.max(...finished) }),
    done: lines.filter((line) => line.state === "done").length,
    failed: lines.filter((line) => line.state === "failed").length,
    running: fanouts.some((fanout) => fanout.running),
    lines,
  };
}

/**
 * A fan-out report read against a row that has stopped: a transcript restored after a restart
 * must not keep a clock ticking on work that is no longer happening.
 */
function fanoutForDisplay(fanout: FanoutProgress | undefined, running: boolean) {
  if (!fanout || running || !fanout.running) return fanout;
  return { ...fanout, running: false, finishedAt: fanout.finishedAt || Date.now() };
}

/**
 * What the person watching a fan-out needs in one line: how much of it is done, and a clock
 * that keeps moving. A percentage nobody can see the motion in is not progress.
 */
function fanoutSummary(fanout: FanoutProgress, language: UiLanguage, now: number) {
  const total = fanout.lines.length,
    elapsed = Math.max(0, (fanout.finishedAt || (fanout.running ? now : fanout.startedAt)) - fanout.startedAt),
    zh = language === "zh";
  if (fanout.unit) {
    const unit = fanout.unit === "queries" ? (zh ? "项查询" : "queries") : (zh ? "个页面" : "pages");
    const state = fanout.running ? (total > 1 ? (zh ? "同时处理中" : "in parallel") : (zh ? "处理中" : "running")) : (zh ? "已完成" : "completed");
    return `${fanout.done}/${total} ${unit} ${state}${fanout.failed ? ` · ${fanout.failed} ${zh ? "失败" : "failed"}` : ""} · ${formatElapsed(elapsed)}`;
  }
  const progress = fanout.running
    ? zh
      ? `${fanout.done}/${total} 条线已完成`
      : `${fanout.done}/${total} lines done`
    : zh
      ? `${fanout.done}/${total} 条线有结果`
      : `${fanout.done}/${total} lines found something`;
  const missing = fanout.failed
    ? zh
      ? ` · ${fanout.failed} 条无结果`
      : ` · ${fanout.failed} without a finding`
    : "";
  return `${progress}${missing} · ${formatElapsed(elapsed)}`;
}

/** The clock on a running fan-out, which is what tells a person it is still moving. */
const FanoutSummary = memo(function FanoutSummary({ fanout, language }: { fanout: FanoutProgress; language: UiLanguage }) {
  const now = useElapsedClock(Boolean(fanout.running));
  return <>{fanoutSummary(fanout, language, now)}</>;
});

/**
 * What one explorer brought back, drawn as the result it is: the markdown it landed is
 * rendered rather than printed as its own markup, and the block is inset behind the
 * fan-out's own rule so a finding never reads as the conversation's own voice. A long
 * landing folds, because five of them unfolded would bury the card that opened them.
 */
const FanoutFinding = memo(function FanoutFinding({ text, language }: { text: string; language: UiLanguage }) {
  const html = useMemo(() => renderMarkdownFragment(text), [text]);
  const foldable = text.length > 600;
  const [open, setOpen] = useState(!foldable);
  return <div class={`fanout-finding${foldable && !open ? " folded" : ""}`}>
    <div class="fanout-finding-body" dangerouslySetInnerHTML={{ __html: html }} />
    {foldable && <button
      class="fanout-finding-more"
      aria-expanded={open}
      onClick={() => setOpen((value) => !value)}
    >{open
        ? language === "zh" ? "收起" : "Show less"
        : language === "zh" ? "展开结果" : "Show the whole finding"}</button>}
  </div>;
});

/**
 * The lines a fan-out opened, in the person's own words: what is being researched, what is
 * working right now, and what each line brought back. The list exists from the first moment
 * rather than appearing once the work is over.
 */
const FanoutLines = memo(function FanoutLines({ fanout, language }: { fanout: FanoutProgress; language: UiLanguage }) {
  const total = fanout.lines.length,
    share = total ? Math.round(((fanout.done + fanout.failed) / total) * 100) : 0;
  return (
    <div class="fanout-panel">
      {fanout.running && (
        <div class="fanout-bar" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={fanout.done + fanout.failed}>
          <i style={{ width: `${share}%` }} />
        </div>
      )}
      <ul class="fanout-lines">
        {fanout.lines.map((line, index) => (
          <li key={`${index}-${line.question}`} class={`fanout-line state-${line.state}`}>
            <span class="fanout-dot" aria-hidden="true" />
            <div class="fanout-line-text">
              <p>{line.question}</p>
              {line.finding ? <FanoutFinding text={line.finding} language={language} /> : null}
            </div>
            <em>
              {line.state === "done"
                ? line.seconds ? formatElapsed(line.seconds * 1000) : ""
                : line.state === "failed"
                  ? language === "zh" ? "无结果" : "No finding"
                  : line.state === "running"
                    ? language === "zh" ? "查询中" : "Researching"
                    : language === "zh" ? "等待" : "Waiting"}
            </em>
          </li>
        ))}
      </ul>
    </div>
  );
});
