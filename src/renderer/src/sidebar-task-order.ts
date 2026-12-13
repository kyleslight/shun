import type { Task } from '../../shared';

export type RunningTasks = Record<string, string>;

export function sidebarTaskRecency(task: Task, runningTasks: RunningTasks) {
  const runId = runningTasks[task.id];
  if (!runId) return task.updatedAt;
  return task.turns.find((turn) => turn.id === runId)?.startedAt ?? task.updatedAt;
}

export function sortTasksForSidebar(tasks: Task[], runningTasks: RunningTasks) {
  return [...tasks].sort((left, right) =>
    sidebarTaskRecency(right, runningTasks) - sidebarTaskRecency(left, runningTasks)
      || right.createdAt - left.createdAt
      || left.id.localeCompare(right.id));
}

export function taskGroups(tasks: Task[], runningTasks: Record<string, string>) {
  const groups = new Map<string, Task[]>();
  for (const task of tasks) {
    if (task.purpose) continue;
    const group = groups.get(task.workspace);
    if (group) group.push(task);
    else groups.set(task.workspace, [task]);
  }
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
export function sidebarTaskPageSize(workspace: string) { return workspace ? workspaceTaskPageSize : recentsTaskPageSize; }
