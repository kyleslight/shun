import { resolve } from 'node:path'
import type { AttachmentStore } from '../main/attachments.ts'
import { readAttachmentForModel } from '../main/attachment-model-read.ts'
import { defineTool, type ToolDefinition } from '@earendil-works/pi-coding-agent'
import { Type } from 'typebox'
import { createShellTool } from '../main/shell-tool.ts'
import { createWorkspaceReadTool } from '../main/workspace-read.ts'
import { createWorkspaceEditTool } from '../main/workspace-edit.ts'
import type { BackgroundTaskManager } from '../main/background-tasks.ts'
import type { HostTask } from './protocol.ts'

export function hostTools(task: HostTask, runId: string, background: BackgroundTaskManager): ToolDefinition[] {
  const tools: ToolDefinition[] = [createWorkspaceReadTool(task.workspace)]
  const result = (value: unknown) => ({ content: [{ type: 'text' as const, text: JSON.stringify(value) }], details: undefined })
  tools.push(createWorkspaceEditTool(task.workspace), createShellTool(task.workspace),
    defineTool({ name: 'background_start', label: 'Start background process', description: 'Start a task-owned server, watcher, or other long-running program.',
      parameters: Type.Object({ command: Type.String(), label: Type.Optional(Type.String()) }),
      execute: async (_id, args) => result(await background.start({ sessionId: task.id, createdByRunId: runId, workspace: task.workspace, cwd: task.workspace, ...args })),
    }),
    defineTool({ name: 'background_list', label: 'List background processes', description: 'List this task’s background processes.', parameters: Type.Object({}),
      execute: async () => result(background.list(task.id)),
    }),
    defineTool({ name: 'background_read', label: 'Read background output', description: 'Read bounded output from a task-owned background process.',
      parameters: Type.Object({ id: Type.String(), afterSeq: Type.Optional(Type.Integer({ minimum: 0 })) }),
      execute: async (_id, args) => result(await background.observe(task.id, args.id, { afterSeq: args.afterSeq, maxChars: 16000 })),
    }),
    defineTool({ name: 'background_stop', label: 'Stop background process', description: 'Stop a task-owned background process and its process group.',
      parameters: Type.Object({ id: Type.String() }), execute: async (_id, args) => result(await background.stop(task.id, args.id)),
    }),
  )
  return tools
}

export function hostAttachmentTools(store: AttachmentStore, taskId: string, cwd: string): ToolDefinition[] {
  const result = (value: unknown) => ({ content: [{ type: 'text' as const, text: JSON.stringify(value) }], details: undefined })
  return [
    defineTool({
      name: 'attachment_list', label: 'List attachments', description: 'List attachments in this task with their stable IDs.',
      parameters: Type.Object({}), execute: async () => result(await store.list(taskId)),
    }),
    defineTool({
      name: 'attachment_read', label: 'Read attachment', description: 'Read a task attachment by ID. Use semantic reading for documents, or visual or OCR mode for one PDF page.',
      parameters: Type.Object({
        attachment_id: Type.String(),
        mode: Type.Optional(Type.Union([Type.Literal('semantic'), Type.Literal('ocr'), Type.Literal('visual')])),
        page: Type.Optional(Type.Integer({ minimum: 1 })),
        region: Type.Optional(Type.Array(Type.Number({ minimum: 0, maximum: 1 }), { minItems: 4, maxItems: 4 })),
        query: Type.Optional(Type.String()), sheet: Type.Optional(Type.String()),
        start_page: Type.Optional(Type.Integer({ minimum: 1 })), end_page: Type.Optional(Type.Integer({ minimum: 1 })),
        max_chars: Type.Optional(Type.Integer({ minimum: 1000, maximum: 20000 })), offset_chars: Type.Optional(Type.Integer({ minimum: 0 })),
      }),
      execute: async (_, args) => readAttachmentForModel(store, taskId, args.attachment_id, {
        ...args, startPage: args.start_page, endPage: args.end_page, maxChars: args.max_chars, offsetChars: args.offset_chars,
      }),
    }),
    defineTool({
      name: 'attachment_save', label: 'Save attachment', description: 'Save an original task attachment by ID to a new file.',
      parameters: Type.Object({ attachment_id: Type.String(), path: Type.String({ minLength: 1 }) }),
      execute: async (_, args) => result(await store.save(taskId, args.attachment_id, resolve(cwd, args.path))),
    }),
  ]
}
