import { afterEach, expect, test, vi } from 'vitest'
import { api, ApiError, type CloudFile } from './api'
import { refreshFileRows } from './fileDeletion'
const file: CloudFile = { id: 'owned', upload_id: 'upload', original_name: 'test', size_bytes: 12, status: 'deleting', delete_error: false, folder_id: null, created_at: '2026-12-15T00:00:00Z' }
afterEach(() => vi.unstubAllGlobals())
test('deletion request is idempotent and uses the authenticated same origin', async () => {
  const fetch = vi.fn().mockResolvedValueOnce(Response.json({status:'deleting'}, { status: 202 }))
    .mockResolvedValueOnce(new Response(null, {status:204}))
  vi.stubGlobal('fetch',fetch)
  expect(await api.deleteFile('owned')).toEqual({status:'deleting'})
  expect(await api.deleteFile('owned')).toBeUndefined()
  expect(fetch.mock.calls[0]).toEqual(['/api/files/owned',expect.objectContaining({method:'DELETE',credentials:'same-origin'})])
})
test('keeps deletion failure visible and removes a row only after server tombstoning', async () => {
  expect(await refreshFileRows([file],async()=>({...file,delete_error:true}))).toEqual([{...file,delete_error:true}])
  expect(await refreshFileRows([file],async()=>{throw new ApiError(404,'removed')})).toEqual([])
  for (const status of [401,403,503]) {
    await expect(refreshFileRows([file],async()=>{throw new ApiError(status,'failed')})).rejects.toMatchObject({status})
  }
  await expect(refreshFileRows([file],async()=>{throw new TypeError('network')})).rejects.toThrow('network')
})
