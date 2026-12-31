import { ApiError, type TaskAction, type TaskCommand, type TaskItem, type TaskWorkspace } from './api'
export type CompletionFilter = 'open' | 'done' | 'all'
export type TaskSort = 'manual' | 'priority'
export function filterTasks(tasks: TaskItem[], group: string, filter: CompletionFilter, sort: TaskSort) {
  return tasks.filter(t => (group === 'all' || (group === 'none' ? t.group_id === null : t.group_id === group))
    && (filter === 'all' || (filter === 'done' ? t.completed : !t.completed)))
    .sort((a, b) => (sort === 'priority' ? b.priority - a.priority : 0) || a.position - b.position || a.id.localeCompare(b.id))
}
export function movedIds(all: { id: string }[], visible: { id: string }[], id: string, direction: -1 | 1) {
  const at = visible.findIndex(t => t.id === id)
  const other = visible[at + direction]
  if (at < 0 || !other) return null
  const ids = all.map(t => t.id)
  const left = ids.indexOf(id); const right = ids.indexOf(other.id)
  if (left < 0 || right < 0) return null
  const old = ids[left]; ids[left] = ids[right]; ids[right] = old
  return ids
}
// An uncertain response must retry the exact request, even after a GET refresh.
export class TaskCommands {
  pending: TaskCommand | null = null
  constructor(readonly send: (command: TaskCommand) => Promise<TaskWorkspace>) {}
  async start(action: TaskAction, version: number) {
    if (this.pending) throw new Error('먼저 결과를 확인하지 못한 요청을 재확인해 주세요.')
    this.pending = { request_key: crypto.randomUUID(), version, action }
    return this.retry()
  }
  async retry() {
    if (!this.pending) throw new Error('재확인할 요청이 없습니다.')
    try {
      const workspace = await this.send(this.pending)
      this.pending = null
      return workspace
    } catch (error) {
      if (error instanceof ApiError && error.status >= 400 && error.status < 500) this.pending = null
      throw error
    }
  }
}

export function safeTaskUrl(value: string | null | undefined): string | undefined {
  if (!value?.startsWith('https://') || /[\s\\]/u.test(value)) return
  const authority = value.slice('https://'.length).split(/[/?#]/u, 1)[0]
  if (!authority || authority.includes('@')) return
  try {
    if (new URL(value).hostname) return value
  } catch {
    return
  }
}
