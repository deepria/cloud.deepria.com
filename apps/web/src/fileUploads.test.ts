import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { cancelUpload, CHUNK_BYTES, fingerprint, forgetUpload, savedUploads, saveUpload, sendUpload, type SavedUpload } from './fileUploads'

const key = '11111111-1111-4111-8111-111111111111'
const fileId = '22222222-2222-4222-8222-222222222222'
const uploadId = '33333333-3333-4333-8333-333333333333'
const file = new File(['hello'], 'hello.txt')
const record = (): SavedUpload => ({ key, name: file.name, size: file.size, fingerprint: 'a'.repeat(64) })
beforeEach(() => {
  const values = new Map<string, string>()
  vi.stubGlobal('localStorage', { getItem: (k: string) => values.get(k) ?? null, setItem: (k: string, v: string) => values.set(k, v) })
})
afterEach(() => vi.unstubAllGlobals())
const reservation = () => Response.json({ file_id: fileId, upload_id: uploadId, status: 'uploading' })
const head = (offset: number, length = 5) => new Response(null, { headers: { 'Upload-Offset': String(offset), 'Upload-Length': String(length) } })

test('full-content fingerprints detect changed middle bytes and honor cancellation', async () => {
  const a = new Uint8Array(CHUNK_BYTES + 3)
  const b = a.slice(); b[CHUNK_BYTES / 2] = 1
  const signal = new AbortController().signal
  const result = await fingerprint(new File([a], 'a'), signal, () => {})
  expect(await fingerprint(new File([a], 'a'), signal, () => {})).toBe(result)
  expect(await fingerprint(new File([b], 'a'), signal, () => {})).not.toBe(result)
  const abort = new AbortController(); abort.abort()
  await expect(fingerprint(file, abort.signal, () => {})).rejects.toThrow()
})

test('resume records are isolated by owner and do not store file content', () => {
  saveUpload('a', record())
  expect(savedUploads('a')).toEqual([record()]); expect(savedUploads('b')).toEqual([])
  forgetUpload('b', key); expect(savedUploads('a')).toHaveLength(1)
  forgetUpload('a', key); expect(savedUploads('a')).toEqual([])
})

test('failed reservation response preserves the same key for a safe retry', async () => {
  const mock = vi.fn().mockRejectedValueOnce(new TypeError('connection lost'))
    .mockResolvedValueOnce(reservation()).mockResolvedValueOnce(new Response(null, { status: 201 }))
    .mockResolvedValueOnce(head(5))
  vi.stubGlobal('fetch', mock)
  const r = record()
  await expect(sendUpload('a', file, r, new AbortController().signal, () => {})).rejects.toThrow('connection lost')
  expect(savedUploads('a')[0].key).toBe(key)
  await sendUpload('a', file, r, new AbortController().signal, () => {})
  expect(mock.mock.calls[0][1].body).toBe(mock.mock.calls[1][1].body)
})

test('starts using the existing gateway and sends only the remaining bytes after HEAD', async () => {
  const mock = vi.fn().mockResolvedValueOnce(reservation())
    .mockResolvedValueOnce(new Response(null, { status: 201 })).mockResolvedValueOnce(head(2))
    .mockResolvedValueOnce(head(5))
  vi.stubGlobal('fetch', mock)
  const progress = vi.fn()
  await expect(sendUpload('a', file, record(), new AbortController().signal, progress)).resolves.toBe(fileId)
  const options = mock.mock.calls[3][1]
  expect(options.method).toBe('PATCH'); expect(options.headers['Upload-Offset']).toBe('2')
  expect(options.credentials).toBe('same-origin'); expect(options.body.size).toBe(3)
  expect(await options.body.text()).toBe('llo')
  expect(progress.mock.calls.map(c => c[0])).toEqual([2, 5])
  expect(savedUploads('a')[0].uploadId).toBe(uploadId)
})

test('interrupted PATCH recovers using server offset, not the last local acknowledgement', async () => {
  const mock = vi.fn().mockResolvedValueOnce(reservation())
    .mockResolvedValueOnce(new Response(null, { status: 201 })).mockResolvedValueOnce(head(0))
    .mockRejectedValueOnce(new TypeError('disconnected'))
    .mockResolvedValueOnce(reservation()).mockResolvedValueOnce(new Response(null, { status: 201 }))
    .mockResolvedValueOnce(head(3)).mockResolvedValueOnce(head(5))
  vi.stubGlobal('fetch', mock)
  const r = record()
  await expect(sendUpload('a', file, r, new AbortController().signal, () => {})).rejects.toThrow('disconnected')
  await sendUpload('a', file, r, new AbortController().signal, () => {})
  expect(mock.mock.calls[7][1].headers['Upload-Offset']).toBe('3')
  expect(await mock.mock.calls[7][1].body.text()).toBe('lo')
})

test('rejects invalid offsets, HTML errors and denied sessions without sending file data', async () => {
  vi.stubGlobal('fetch', vi.fn().mockResolvedValueOnce(reservation())
    .mockResolvedValueOnce(new Response(null, { status: 201 })).mockResolvedValueOnce(head(6)))
  await expect(sendUpload('a', file, record(), new AbortController().signal, () => {})).rejects.toThrow('위치')
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('<html>denied</html>', { status: 403 })))
  await expect(cancelUpload(uploadId, new AbortController().signal)).rejects.toMatchObject({ status: 403 })
})

test('fails before reserving when browser storage is unavailable', async () => {
  vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => { throw new Error('blocked') } })
  const mock = vi.fn(); vi.stubGlobal('fetch', mock)
  await expect(sendUpload('a', file, record(), new AbortController().signal, () => {})).rejects.toThrow('재개 정보')
  expect(mock).not.toHaveBeenCalled()
})

test('reservation keeps the chosen folder and accepts the server location after folder removal', async () => {
  const r = {...record(),folderId:'44444444-4444-4444-8444-444444444444'}
  const mock = vi.fn().mockResolvedValueOnce(Response.json({file_id:fileId,upload_id:uploadId,status:'uploading',folder_id:null}))
    .mockResolvedValueOnce(new Response(null,{status:201})).mockResolvedValueOnce(head(5))
  vi.stubGlobal('fetch',mock)
  await sendUpload('a',file,r,new AbortController().signal,()=>{})
  expect(JSON.parse(mock.mock.calls[0][1].body).folder_id).toBe('44444444-4444-4444-8444-444444444444')
  expect(savedUploads('a')[0].folderId).toBeNull()
})
