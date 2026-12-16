import { afterEach, expect, test, vi } from 'vitest'
import { api, ApiError, type FolderSnapshot } from './api'
import { FolderCommands, folderLabel, folderTrail, nearestFolder } from './fileFolders'

const items = [
  {id:'a',parent_id:null,name:'문서'},
  {id:'b',parent_id:'a',name:'작업'},
  {id:'c',parent_id:'b',name:'초안'},
]
afterEach(() => vi.unstubAllGlobals())
test('paths and removed-folder fallback preserve the nearest surviving ancestor', () => {
  expect(folderLabel(items,'c')).toBe('파일 보관함 / 문서 / 작업 / 초안')
  expect(nearestFolder(items,items.slice(0,1),'c')).toBe('a')
  expect(nearestFolder(items,[],'c')).toBeNull()
  expect(nearestFolder(items,items,'c')).toBe('c')
  expect(folderTrail([{id:'x',parent_id:'x',name:'loop'}],'x')).toHaveLength(1)
})
test('uncertain responses retry the exact command; a definitive conflict allows a new edit', async () => {
  const snapshot: FolderSnapshot = {version:2,items}
  const send = vi.fn().mockRejectedValueOnce(new TypeError('disconnected')).mockResolvedValueOnce(snapshot)
  const commands = new FolderCommands(send)
  await expect(commands.start({type:'create',name:'새 폴더',parent_id:null},1)).rejects.toThrow('disconnected')
  const pending = commands.pending
  await expect(commands.start({type:'delete',id:'a'},1)).rejects.toThrow('이전 요청')
  await expect(commands.retry()).resolves.toBe(snapshot)
  expect(send.mock.calls[0][0]).toBe(pending)
  expect(send.mock.calls[1][0]).toBe(pending)
  expect(commands.pending).toBeNull()
  send.mockRejectedValueOnce(new ApiError(409,'목록이 변경됐습니다.'))
  await expect(commands.start({type:'delete',id:'a'},1)).rejects.toThrow('변경')
  expect(commands.pending).toBeNull()
})
test('file pages bind scope, sort and opaque cursor while the legacy call retains all files', async () => {
  const fetch = vi.fn().mockImplementation(() => Promise.resolve(Response.json({items:[],next_cursor:null})))
  vi.stubGlobal('fetch',fetch)
  await api.files(); expect(fetch.mock.calls[0][0]).toBe('/api/files')
  await api.files(null,null,'size_desc'); expect(fetch.mock.calls[1][0]).toBe('/api/files?folder=root&sort=size_desc')
  await api.files('opaque+/=', 'a','name_asc')
  const params = new URL(fetch.mock.calls[2][0],'https://example.test').searchParams
  expect(Object.fromEntries(params)).toEqual({cursor:'opaque+/=',folder:'a',sort:'name_asc'})
})
