import { ApiError, type FileFolder, type FileSort, type FolderAction, type FolderCommand, type FolderSnapshot } from './api'
export const fileSorts: { value: FileSort; label: string }[] = [
  {value:'newest',label:'최신순'}, {value:'oldest',label:'오래된순'},
  {value:'name_asc',label:'이름 오름차순'}, {value:'name_desc',label:'이름 내림차순'},
  {value:'size_desc',label:'큰 파일순'}, {value:'size_asc',label:'작은 파일순'},
]
export function folderTrail(items: FileFolder[], id: string | null) {
  const trail: FileFolder[] = []; const seen = new Set<string>()
  while (id && !seen.has(id) && trail.length < 16) {
    seen.add(id); const folder = items.find(f => f.id === id)
    if (!folder) break
    trail.unshift(folder); id = folder.parent_id
  }
  return trail
}
export function folderLabel(items: FileFolder[], id: string | null) {
  return ['파일 보관함', ...folderTrail(items,id).map(f=>f.name)].join(' / ')
}
export function nearestFolder(old: FileFolder[], fresh: FileFolder[], id: string | null): string | null {
  if (!id || fresh.some(f=>f.id===id)) return id
  return folderTrail(old,id).reverse().find(f=>fresh.some(n=>n.id===f.id))?.id ?? null
}
export class FolderCommands {
  pending: FolderCommand | null = null
  constructor(readonly send: (command: FolderCommand) => Promise<FolderSnapshot>) {}
  async start(action: FolderAction, version: number) {
    if (this.pending) throw new Error('먼저 이전 요청 결과를 재확인해 주세요.')
    this.pending = {request_key:crypto.randomUUID(),version,action}
    return this.retry()
  }
  async retry() {
    if (!this.pending) throw new Error('재확인할 요청이 없습니다.')
    try { const result = await this.send(this.pending); this.pending = null; return result }
    catch (error) {
      if (error instanceof ApiError && error.status>=400 && error.status<500) this.pending=null
      throw error
    }
  }
}
