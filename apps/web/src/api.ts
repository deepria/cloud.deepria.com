export class ApiError extends Error {
  constructor(readonly status: number, message: string, readonly code?: string) {
    super(message)
  }
}

export type User = { id: string; display_name: string; is_admin: boolean }
export type ManagedUser = User & {
  active: boolean
  storage_limit_bytes: number | null
  storage_limit_version: number
  used_bytes: number
  reserved_bytes: number
  file_count: number
}
export type StorageLimitChange = {
  id: string
  actor_name: string
  user_name: string
  previous_limit_bytes: number | null
  new_limit_bytes: number | null
  user_version: number
  changed_at: string
}
export type CloudFile = { id: string; upload_id: string; original_name: string; size_bytes: number; status: string; delete_error: boolean; folder_id: string | null; created_at: string }
export type FilePage = { items: CloudFile[]; next_cursor: string | null }
export type StorageUsage = { storage_limit_bytes: number | null; used_bytes: number; reserved_bytes: number; file_count: number }
export type UploadReservation = { folder_id: string | null; file_id: string; upload_id: string; original_name: string; size_bytes: number; status: string }
export type TaskItem = { id: string; group_id: string | null; title: string; notes: string; priority: number; completed: boolean; position: number; created_at: string; updated_at: string; due_date: string | null; action_url: string | null; action_label: string | null; source_url: string | null }
export type TaskGroup = { id: string; name: string; position: number }
export type TaskWorkspace = { version: number; tasks: TaskItem[]; groups: TaskGroup[] }
export type TaskContent = { title: string; notes: string; group_id: string | null; priority: number; due_date?: string | null; action_url?: string | null; action_label?: string | null }
export type TaskAction =
  | ({ type: 'create_task' } & TaskContent)
  | ({ type: 'edit_task'; id: string; completed: boolean } & TaskContent)
  | { type: 'complete_task'; id: string; completed: boolean }
  | { type: 'delete_task'; id: string }
  | { type: 'create_group'; name: string }
  | { type: 'rename_group'; id: string; name: string }
  | { type: 'delete_group'; id: string }
  | { type: 'order_tasks' | 'order_groups'; ids: string[] }
export type TaskCommand = { request_key: string; version: number; action: TaskAction }
export type FileSort = 'newest' | 'oldest' | 'name_asc' | 'name_desc' | 'size_asc' | 'size_desc'
export type FileFolder = { id: string; parent_id: string | null; name: string }
export type FolderSnapshot = { version: number; items: FileFolder[] }
export type FolderAction =
  | { type: 'create'; name: string; parent_id: string | null }
  | { type: 'rename'; id: string; name: string }
  | { type: 'delete'; id: string }
  | { type: 'move_file'; id: string; folder_id: string | null; from_folder_id: string | null }
export type FolderCommand = { request_key: string; version: number; action: FolderAction }
export type PreferenceKey = 'memo-snippets' | 'task-collapsed-groups' | 'task-tab-groups'
export type Preference<T> = { version: number; value: T | null }
export type MemoSummary = { id: string; title: string; version: number; updated_at: string }
export type Memo = MemoSummary & { body: string; created_at: string }
export type MemoPage = { items: MemoSummary[]; next_cursor: string | null }
export type MemoContent = { title: string; body: string }

async function request<T>(path: string, method = 'GET', body?: object, signal = AbortSignal.timeout(8000)): Promise<T> {
  if (typeof navigator !== 'undefined' && navigator.onLine === false) throw new ApiError(0, '오프라인입니다. 입력을 유지했습니다. 연결 후 다시 시도해주세요.')
  const response = await fetch(path, {
    method,
    credentials: 'same-origin',
    headers: {
      Accept: 'application/json',
      ...(body ? { 'Content-Type': 'application/json' } : {}),
    },
    body: body && JSON.stringify(body),
    cache: 'no-store',
    signal,
  })

  if (response.status === 204) return undefined as T
  const json = response.headers.get('content-type')?.startsWith('application/json')
    ? await response.json()
    : null
  if (!response.ok) throw new ApiError(response.status, json?.error?.message ?? '요청에 실패했습니다.', json?.error?.code)
  if (json === null) throw new Error('서비스 응답을 확인할 수 없습니다.')
  return json as T
}

export const api = {
  preference: <T>(key: PreferenceKey, signal?: AbortSignal) =>
    request<Preference<T>>(`/api/preferences/${key}`, 'GET', undefined, signal),
  savePreference: <T>(key: PreferenceKey, version: number, value: T, signal?: AbortSignal) =>
    request<Preference<T>>(`/api/preferences/${key}`, 'PUT', { version, value }, signal),
  tasks: () => request<TaskWorkspace>('/api/tasks'),
  taskAction: (command: TaskCommand) => request<TaskWorkspace>('/api/tasks/actions', 'POST', command),
  folders: () => request<FolderSnapshot>('/api/folders'),
  folderAction: (command: FolderCommand) => request<FolderSnapshot>('/api/folders/actions', 'POST', command),
  files: (cursor: string | null = null, folder?: string | null, sort: FileSort = 'newest') => {
    const params = new URLSearchParams()
    if (cursor) params.set('cursor', cursor)
    if (folder !== undefined) params.set('folder', folder ?? 'root')
    if (sort !== 'newest') params.set('sort', sort)
    return request<FilePage>('/api/files' + (params.size ? '?' + params : ''))
  },
  deleteFile: (id: string) => request<{ status: 'deleting' } | undefined>(`/api/files/${encodeURIComponent(id)}`, 'DELETE'),
  file: (id: string) => request<CloudFile>(`/api/files/${encodeURIComponent(id)}`),
  storageUsage: () => request<StorageUsage>('/api/files/usage'),
  reserveUpload: (file: File, key: string, folder: string | null = null) => request<UploadReservation>('/api/files/uploads', 'POST', { original_name: file.name, size_bytes: file.size, request_key: key, folder_id: folder }),
  adminUsers: () => request<{ items: ManagedUser[] }>('/api/admin/users'),
  storageLimitChanges: () => request<{ items: StorageLimitChange[] }>('/api/admin/storage-limit-changes'),
  setStorageLimit: (id: string, limit: number | null, version: number) => request<ManagedUser>(
    `/api/admin/users/${encodeURIComponent(id)}/storage-limit`, 'PATCH',
    { storage_limit_bytes: limit, version },
  ),
  me: () => request<User>('/api/me'),
  providers: () => request<string[]>('/api/auth/providers'),
  logout: () => request<void>('/api/auth/logout', 'POST'),
  list: (cursor: string | null = null) => request<MemoPage>(
    cursor ? `/api/memos?cursor=${encodeURIComponent(cursor)}` : '/api/memos',
  ),
  read: (id: string) => request<Memo>(`/api/memos/${encodeURIComponent(id)}`),
  create: (content: MemoContent, requestKey: string) => request<Memo>(
    '/api/memos', 'POST', { ...content, request_key: requestKey },
  ),
  update: (id: string, content: MemoContent, version: number) => request<Memo>(
    `/api/memos/${encodeURIComponent(id)}`, 'PATCH', { ...content, version },
  ),
  delete: (id: string, version: number) => request<void>(
    `/api/memos/${encodeURIComponent(id)}`, 'DELETE', { version },
  ),
}
