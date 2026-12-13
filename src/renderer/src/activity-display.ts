import type { ToolEvent,Turn } from '../../shared.ts'
import {productToolPresentation,isShellTool,shellCommand,webSearchQuery,webReadUrl} from '../../tool-presentation.ts'
import {compactActivityTarget,compactShellActivity,latestActivityDetail,summarizedFailureCount,verificationActivityResult} from './task-runtime.ts'
type UiLanguage='en'|'zh'
export { settledToolForDisplay, groupedTimeline, noTimeline, toolGroupKind, isRefreshableEditFailure, recoveredEditGroup, isRecoveredBrowserConnectionFailure, attachmentToolName, displayToolTarget, actionGroupCopy }
function settledToolForDisplay(tool: ToolEvent, live: boolean): ToolEvent {
  return live || tool.state !== "running"
    ? tool
    : { ...tool, state: "done" };
}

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
