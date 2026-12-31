import { expect, test, vi } from 'vitest'
import { ApiError, type TaskItem, type TaskWorkspace } from './api'
import { filterTasks, movedIds, safeTaskUrl, TaskCommands } from './taskWorkspace'
const item = (id: string, position: number, priority = 0, group_id: string | null = null, completed = false): TaskItem => ({ id, position, priority, group_id, completed, title: id, notes: '', created_at: '', updated_at: '', due_date: null, action_url: null, action_label: null, source_url: null })
const empty: TaskWorkspace = { version: 1, tasks: [], groups: [] }
test('filters by group/completion and priority sorting preserves saved manual positions', () => {
  const tasks = [item('one', 0, 1, 'group'), item('two', 1, 3), item('done', 2, 3, 'group', true)]
  expect(filterTasks(tasks, 'all', 'open', 'priority').map(t => t.id)).toEqual(['two', 'one'])
  expect(filterTasks(tasks, 'group', 'done', 'manual').map(t => t.id)).toEqual(['done'])
  expect(filterTasks(tasks, 'none', 'all', 'manual').map(t => t.id)).toEqual(['two'])
  expect(tasks.map(t => t.id)).toEqual(['one', 'two', 'done'])
})
test('moves filtered tasks while retaining all hidden tasks in the order request', () => {
  const tasks = [item('one', 0), item('hidden', 1), item('two', 2)]
  expect(movedIds(tasks, [tasks[0], tasks[2]], 'two', -1)).toEqual(['two', 'hidden', 'one'])
  expect(movedIds(tasks, tasks, 'one', -1)).toBeNull()
  expect(movedIds(tasks, tasks, 'absent', 1)).toBeNull()
})
test('uncertain command retries the same key, version and body and blocks unrelated changes', async () => {
  const send = vi.fn().mockRejectedValueOnce(new TypeError('lost response')).mockResolvedValueOnce({ ...empty, version: 2 })
  const session = new TaskCommands(send)
  await expect(session.start({ type: 'create_group', name: '업무' }, 1)).rejects.toThrow('lost response')
  const pending = session.pending
  await expect(session.start({ type: 'create_group', name: '다른 그룹' }, 2)).rejects.toThrow('재확인')
  expect(await session.retry()).toMatchObject({ version: 2 })
  expect(send.mock.calls[0][0]).toBe(pending)
  expect(send.mock.calls[1][0]).toBe(pending)
  expect(session.pending).toBeNull()
})
test('server failures stay retryable; a rejected stale version releases the pending command', async () => {
  const send = vi.fn().mockRejectedValueOnce(new ApiError(503, 'temporary')).mockRejectedValueOnce(new ApiError(409, 'changed')).mockResolvedValueOnce(empty)
  const session = new TaskCommands(send)
  await expect(session.start({ type: 'delete_task', id: 'id' }, 2)).rejects.toMatchObject({ status: 503 })
  expect(session.pending).not.toBeNull()
  await expect(session.retry()).rejects.toMatchObject({ status: 409 })
  expect(session.pending).toBeNull()
  await session.start({ type: 'complete_task', id: 'id', completed: true }, 3)
  expect(send).toHaveBeenCalledTimes(3)
})

test('renders task links only for unambiguous HTTPS URLs', () => {
  const official = 'https://zenless.hoyoverse.com/redemption?code=WITHCECILIA'
  expect(safeTaskUrl(official)).toBe(official)
  for (const unsafe of ['javascript:alert(1)', 'data:text/html,example', '//example.com', 'http://example.com', 'https:///example.com', 'https://official.example@other.example', 'https://example.com/ path']) {
    expect(safeTaskUrl(unsafe)).toBeUndefined()
  }
})
